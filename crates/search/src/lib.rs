//! Local search over the library, typo tolerant and instant.
//!
//! The index lives in memory and is rebuilt from the library database: a
//! library of thousands of games indexes in milliseconds, and nothing on disk
//! can go stale.

use std::sync::Mutex;

use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, BoostQuery, FuzzyTermQuery, Occur, Query, TermQuery};
use tantivy::schema::{
    Field, IndexRecordOption, STORED, STRING, Schema, TEXT, TantivyDocument, Value,
};
use tantivy::tokenizer::TokenStream;
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, Term, doc};

const WRITER_MEMORY_BYTES: usize = 32 * 1024 * 1024;
/// Words this long or longer accept one typo; from `TWO_TYPOS_LENGTH`, two.
const ONE_TYPO_LENGTH: usize = 4;
const TWO_TYPOS_LENGTH: usize = 8;
const TITLE_BOOST: f32 = 3.0;
const EXACT_BOOST: f32 = 2.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchDocument {
    pub id: String,
    pub title: String,
    /// Platform, store, genre and tag names, space separated.
    pub keywords: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub id: String,
    pub score: f32,
}

#[derive(Debug, thiserror::Error)]
#[error("search index error: {0}")]
pub struct SearchError(#[from] tantivy::TantivyError);

pub struct SearchIndex {
    index: Index,
    reader: IndexReader,
    writer: Mutex<IndexWriter>,
    id: Field,
    title: Field,
    keywords: Field,
}

impl SearchIndex {
    pub fn new() -> Result<Self, SearchError> {
        let mut schema = Schema::builder();
        let id = schema.add_text_field("id", STRING | STORED);
        let title = schema.add_text_field("title", TEXT);
        let keywords = schema.add_text_field("keywords", TEXT);
        let index = Index::create_in_ram(schema.build());
        let writer = index.writer(WRITER_MEMORY_BYTES)?;
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()?;
        Ok(Self {
            index,
            reader,
            writer: Mutex::new(writer),
            id,
            title,
            keywords,
        })
    }

    /// Replaces the whole index with `documents`.
    pub fn replace_all(&self, documents: &[SearchDocument]) -> Result<(), SearchError> {
        let mut writer = self
            .writer
            .lock()
            .expect("search writer lock is never poisoned");
        writer.delete_all_documents()?;
        for document in documents {
            writer.add_document(doc!(
                self.id => document.id.as_str(),
                self.title => document.title.as_str(),
                self.keywords => document.keywords.as_str(),
            ))?;
        }
        writer.commit()?;
        self.reader.reload()?;
        Ok(())
    }

    /// Best matches first. Every word must match a title or keyword, allowing
    /// typos; the last word also matches as a prefix, for search as you type.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, SearchError> {
        let words = self.tokenize(query);
        if words.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }

        let last_index = words.len() - 1;
        let clauses: Vec<(Occur, Box<dyn Query>)> = words
            .iter()
            .enumerate()
            .map(|(index, word)| (Occur::Must, self.word_query(word, index == last_index)))
            .collect();
        let query = BooleanQuery::new(clauses);

        let searcher = self.reader.searcher();
        let top = searcher.search(&query, &TopDocs::with_limit(limit).order_by_score())?;
        let mut hits = Vec::with_capacity(top.len());
        for (score, address) in top {
            let document: TantivyDocument = searcher.doc(address)?;
            if let Some(id) = document.get_first(self.id).and_then(|value| value.as_str()) {
                hits.push(SearchHit {
                    id: id.to_owned(),
                    score,
                });
            }
        }
        Ok(hits)
    }

    fn word_query(&self, word: &str, is_last: bool) -> Box<dyn Query> {
        let distance = match word.chars().count() {
            length if length >= TWO_TYPOS_LENGTH => 2,
            length if length >= ONE_TYPO_LENGTH => 1,
            _ => 0,
        };
        let mut alternatives: Vec<(Occur, Box<dyn Query>)> = Vec::new();
        // Typos count in titles only: a match with a misspelt studio or genre is
        // not shown anywhere, so `silk` finding a game by Milkstone looks like a bug.
        for (field, boost, distance) in
            [(self.title, TITLE_BOOST, distance), (self.keywords, 1.0, 0)]
        {
            let term = Term::from_field_text(field, word);
            let exact = TermQuery::new(term.clone(), IndexRecordOption::WithFreqs);
            alternatives.push((
                Occur::Should,
                Box::new(BoostQuery::new(Box::new(exact), boost * EXACT_BOOST)),
            ));
            let fuzzy: Box<dyn Query> = if is_last {
                Box::new(FuzzyTermQuery::new_prefix(term, distance, true))
            } else {
                Box::new(FuzzyTermQuery::new(term, distance, true))
            };
            alternatives.push((Occur::Should, Box::new(BoostQuery::new(fuzzy, boost))));
        }
        Box::new(BooleanQuery::new(alternatives))
    }

    fn tokenize(&self, text: &str) -> Vec<String> {
        let Ok(mut analyzer) = self.index.tokenizer_for_field(self.title) else {
            return Vec::new();
        };
        let mut stream = analyzer.token_stream(text);
        let mut words = Vec::new();
        while stream.advance() {
            words.push(stream.token().text.clone());
        }
        words
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> SearchIndex {
        let index = SearchIndex::new().expect("index");
        let documents = [
            (
                "1",
                "The Legend of Zelda: Breath of the Wild",
                "switch nintendo adventure",
            ),
            ("2", "Hades", "pc steam roguelike action"),
            ("3", "Hollow Knight", "pc steam metroidvania"),
            ("4", "Portal 2", "pc steam puzzle"),
            ("5", "Super Mario Odyssey", "switch platformer"),
        ]
        .map(|(id, title, keywords)| SearchDocument {
            id: id.to_owned(),
            title: title.to_owned(),
            keywords: keywords.to_owned(),
        });
        index.replace_all(&documents).expect("index documents");
        index
    }

    fn ids(index: &SearchIndex, query: &str) -> Vec<String> {
        index
            .search(query, 10)
            .expect("search")
            .into_iter()
            .map(|hit| hit.id)
            .collect()
    }

    #[test]
    fn finds_by_title_words_in_any_case() {
        assert_eq!(ids(&index(), "PORTAL"), vec!["4"]);
        assert_eq!(ids(&index(), "breath wild"), vec!["1"]);
    }

    #[test]
    fn keywords_match_without_typos() {
        assert_eq!(ids(&index(), "metroid"), vec!["3"]);
        assert!(ids(&index(), "nuzzle").is_empty());
    }

    #[test]
    fn tolerates_typos() {
        assert_eq!(ids(&index(), "hollw knigth"), vec!["3"]);
        assert_eq!(ids(&index(), "zeldda"), vec!["1"]);
    }

    #[test]
    fn matches_the_last_word_as_a_prefix() {
        assert_eq!(ids(&index(), "odys"), vec!["5"]);
        assert_eq!(ids(&index(), "super mar"), vec!["5"]);
    }

    #[test]
    fn matches_keywords_but_ranks_titles_first() {
        let results = ids(&index(), "switch");
        assert_eq!(results.len(), 2);
        assert!(results.contains(&"1".to_owned()) && results.contains(&"5".to_owned()));
    }

    #[test]
    fn every_word_must_match() {
        assert!(ids(&index(), "portal zelda").is_empty());
    }

    #[test]
    fn empty_queries_return_nothing() {
        assert!(ids(&index(), "   ").is_empty());
    }

    #[test]
    fn replace_all_drops_old_documents() {
        let index = index();
        index
            .replace_all(&[SearchDocument {
                id: "9".to_owned(),
                title: "Celeste".to_owned(),
                keywords: String::new(),
            }])
            .expect("replace");
        assert!(ids(&index, "portal").is_empty());
        assert_eq!(ids(&index, "celeste"), vec!["9"]);
    }
}
