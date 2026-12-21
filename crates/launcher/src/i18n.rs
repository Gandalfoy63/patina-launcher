//! Strings the Rust side shows (tray menu, OS notifications), through Fluent.
//! The UI has its own catalogue in `apps/launcher/src/i18n`.

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use unic_langid::LanguageIdentifier;

use crate::settings::Language;

const ENGLISH: &str = include_str!("../locales/en.ftl");
const FRENCH: &str = include_str!("../locales/fr.ftl");

/// The message for `id` in `language`, falling back to English, then to the id.
pub fn translate(language: Language, id: &str) -> String {
    translate_with(language, id, &[])
}

/// Like `translate`, with named arguments such as `{ $title }`.
pub fn translate_with(language: Language, id: &str, arguments: &[(&str, &str)]) -> String {
    let (source, tag) = match language {
        Language::Fr => (FRENCH, "fr"),
        Language::En | Language::System => (ENGLISH, "en"),
    };
    lookup(source, tag, id, arguments)
        .or_else(|| lookup(ENGLISH, "en", id, arguments))
        .unwrap_or_else(|| id.to_owned())
}

fn lookup(source: &str, tag: &str, id: &str, arguments: &[(&str, &str)]) -> Option<String> {
    let resource = FluentResource::try_new(source.to_owned()).ok()?;
    let language: LanguageIdentifier = tag.parse().ok()?;
    let mut bundle = FluentBundle::new(vec![language]);
    bundle.set_use_isolating(false);
    bundle.add_resource(resource).ok()?;
    let pattern = bundle.get_message(id)?.value()?;
    let mut fluent_arguments = FluentArgs::new();
    for (name, value) in arguments {
        fluent_arguments.set(*name, *value);
    }
    let mut errors = Vec::new();
    Some(
        bundle
            .format_pattern(pattern, Some(&fluent_arguments), &mut errors)
            .into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_with_english_fallback() {
        assert_eq!(translate(Language::Fr, "tray-quit"), "Quitter Patina");
        assert_eq!(translate(Language::En, "tray-quit"), "Quit Patina");
        assert_eq!(translate(Language::Fr, "missing-id"), "missing-id");
    }

    #[test]
    fn fills_in_arguments() {
        assert_eq!(
            translate_with(
                Language::En,
                "notify-request-ready",
                &[("title", "Celeste")]
            ),
            "Celeste is ready to install."
        );
    }

    #[test]
    fn every_english_message_exists_in_french() {
        let ids = |source: &str| -> Vec<String> {
            source
                .lines()
                .filter_map(|line| line.split_once(" = ").map(|(id, _)| id.trim().to_owned()))
                .collect()
        };
        assert_eq!(ids(ENGLISH), ids(FRENCH));
    }
}
