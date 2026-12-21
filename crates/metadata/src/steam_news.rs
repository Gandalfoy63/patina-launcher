//! Steam news and patch notes for a game, and its official website, from
//! public endpoints that need no key.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{MetadataError, Result, check_status};

const NEWS_URL: &str = "https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/";
const DETAILS_URL: &str = "https://store.steampowered.com/api/appdetails";
pub const NEWS_COUNT: usize = 6;
const MAX_TITLE_CHARS: usize = 200;
const MAX_URL_CHARS: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewsItem {
    pub title: String,
    pub url: String,
    /// Where it comes from: "Community Announcements", "PC Gamer".
    pub source: String,
    /// Unix seconds.
    pub published_at: i64,
    /// Steam marks the developer's patch notes.
    pub is_patch_notes: bool,
}

pub fn is_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.len() <= 10 && app_id.bytes().all(|byte| byte.is_ascii_digit())
}

/// Only web links leave Patina, never `file:` or `javascript:`.
pub fn is_web_url(url: &str) -> bool {
    url.len() <= MAX_URL_CHARS
        && (url.starts_with("https://") || url.starts_with("http://"))
        && !url
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
}

#[derive(Deserialize)]
struct NewsEnvelope {
    appnews: NewsList,
}

#[derive(Deserialize)]
struct NewsList {
    #[serde(default)]
    newsitems: Vec<RawNews>,
}

#[derive(Deserialize)]
struct RawNews {
    title: String,
    url: String,
    #[serde(default)]
    feedlabel: String,
    date: i64,
    #[serde(default)]
    tags: Vec<String>,
}

pub fn parse_news(body: &str) -> Result<Vec<NewsItem>> {
    let envelope: NewsEnvelope =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    Ok(envelope
        .appnews
        .newsitems
        .into_iter()
        .filter(|item| is_web_url(&item.url) && !item.title.trim().is_empty())
        .map(|item| NewsItem {
            title: item.title.trim().chars().take(MAX_TITLE_CHARS).collect(),
            url: item.url,
            source: item.feedlabel,
            published_at: item.date,
            is_patch_notes: item.tags.iter().any(|tag| tag == "patchnotes"),
        })
        .collect())
}

#[derive(Deserialize)]
struct DetailsEnvelope {
    data: Option<BasicDetails>,
}

#[derive(Deserialize)]
struct BasicDetails {
    website: Option<String>,
}

/// The website a store page links to, when it is a web address.
pub fn parse_website(app_id: &str, body: &str) -> Result<Option<String>> {
    let mut envelopes: HashMap<String, DetailsEnvelope> =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    Ok(envelopes
        .remove(app_id)
        .and_then(|envelope| envelope.data)
        .and_then(|data| data.website)
        .map(|website| website.trim().to_owned())
        .filter(|website| is_web_url(website)))
}

pub async fn fetch_news(http: &reqwest::Client, app_id: &str) -> Result<String> {
    let response = http
        .get(NEWS_URL)
        .query(&[
            ("appid", app_id),
            ("count", &NEWS_COUNT.to_string()),
            ("maxlength", "1"),
            ("format", "json"),
        ])
        .send()
        .await?;
    Ok(check_status(response)?.text().await?)
}

pub async fn fetch_website(http: &reqwest::Client, app_id: &str) -> Result<String> {
    let response = http
        .get(DETAILS_URL)
        .query(&[("appids", app_id), ("filters", "basic")])
        .send()
        .await?;
    Ok(check_status(response)?.text().await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_news_and_keeps_only_web_links() {
        let body = r#"{"appnews":{"appid":620,"count":3,"newsitems":[
            {"gid":"1","title":"Portal 2 update","url":"https://steamstore-a.akamaihd.net/news/externalpost/steam_community_announcements/1","is_external_url":true,"author":"","contents":"","feedlabel":"Community Announcements","date":1796755024,"feedname":"steam_community_announcements","feed_type":1,"appid":620,"tags":["patchnotes"]},
            {"gid":"2","title":"A review","url":"https://www.pcgamer.com/x","feedlabel":"PC Gamer","date":1796749531},
            {"gid":"3","title":"Bad","url":"javascript:alert(1)","feedlabel":"x","date":1}
        ]}}"#;
        let items = parse_news(body).unwrap();
        assert_eq!(items.len(), 2);
        assert!(items[0].is_patch_notes);
        assert_eq!(items[0].source, "Community Announcements");
        assert!(!items[1].is_patch_notes);
    }

    #[test]
    fn reads_the_website() {
        let body = r#"{"620":{"success":true,"data":{"type":"game","name":"Portal 2","website":"http://www.thinkwithportals.com/"}}}"#;
        assert_eq!(
            parse_website("620", body).unwrap().as_deref(),
            Some("http://www.thinkwithportals.com/")
        );
        let none = r#"{"620":{"success":true,"data":{"website":null}}}"#;
        assert_eq!(parse_website("620", none).unwrap(), None);
        assert!(!is_app_id("62a"));
        assert!(is_app_id("620"));
    }
}
