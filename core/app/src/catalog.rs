// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The message catalogs and the making of text from them.

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

use crate::text::{Bytes, Message, Text, Value};

/// A language the app is translated into: its tag and its messages in
/// Fluent syntax. The catalogs are part of the program, so that the core
/// reads no file to show a text.
struct Translation {
    tag: &'static str,
    messages: &'static str,
}

/// Every translation. The first is the one the others fall back on. Adding
/// a language means adding its entry.
const TRANSLATIONS: &[Translation] = &[Translation {
    tag: "en",
    messages: include_str!("../../../locales/en/app.ftl"),
}];

fn bundle(translation: &Translation) -> FluentBundle<FluentResource> {
    let language: LanguageIdentifier = translation.tag.parse().unwrap_or_default();
    let mut bundle = FluentBundle::new_concurrent(vec![language]);
    // A catalog with a mistake in it still yields its sound messages. The
    // tests fail on any mistake, so none reaches a build that is released.
    let resource =
        FluentResource::try_new(translation.messages.to_owned()).unwrap_or_else(|(sound, _)| sound);
    bundle.add_resource_overriding(resource);
    bundle
}

/// The largest whole number of bytes shown as bytes; from there on a size is
/// shown in a larger unit. Sizes use decimal units, a thousand to the next.
const UNIT_STEP: u64 = 1000;

/// The message that shows `size` and the amount it shows, in the largest
/// unit that keeps the amount at one or more, with one digit after the
/// decimal point.
#[expect(
    clippy::cast_precision_loss,
    reason = "a size is shown to one decimal place, far coarser than the precision lost"
)]
fn size_message(size: Bytes) -> (&'static str, f64) {
    const UNITS: [&str; 3] = ["size-kilobytes", "size-megabytes", "size-gigabytes"];
    if size.0 < UNIT_STEP {
        return ("size-bytes", size.0 as f64);
    }
    let mut amount = size.0 as f64 / UNIT_STEP as f64;
    let mut unit = 0;
    while amount >= UNIT_STEP as f64 && unit + 1 < UNITS.len() {
        amount /= UNIT_STEP as f64;
        unit += 1;
    }
    (UNITS[unit], (amount * 10.0).round() / 10.0)
}

/// The messages of one language, with the first translation behind it for
/// any message that language lacks.
pub struct Catalog {
    chosen: FluentBundle<FluentResource>,
    fallback: FluentBundle<FluentResource>,
}

impl Catalog {
    /// The catalog for the first of `preferred` that the app is translated
    /// into. `preferred` holds language tags such as `de-AT`, the most
    /// wanted first; a translation matches a tag when their languages are
    /// the same.
    #[must_use]
    pub fn new(preferred: &[&str]) -> Self {
        let languages = preferred
            .iter()
            .filter_map(|tag| tag.parse::<LanguageIdentifier>().ok());
        let translated = |wanted: LanguageIdentifier| {
            TRANSLATIONS.iter().find(|translation| {
                let offered = translation.tag.parse::<LanguageIdentifier>();
                offered.is_ok_and(|offered| offered.language == wanted.language)
            })
        };
        let first = &TRANSLATIONS[0];
        let chosen = languages.into_iter().find_map(translated).unwrap_or(first);
        Self {
            chosen: bundle(chosen),
            fallback: bundle(first),
        }
    }

    /// The text of `message` in this catalog's language.
    #[must_use]
    pub fn text(&self, message: &Message) -> Text {
        let mut arguments = FluentArgs::new();
        for (name, value) in message.values() {
            match value {
                Value::Verbatim(text) => arguments.set(name, text),
                Value::Size(size) => arguments.set(name, self.size(size)),
            }
        }
        let text = self.format(message.id(), &arguments);
        // A message that no catalog holds shows as its identifier: wrong,
        // but visible and traceable. The tests rule it out.
        Text::new(
            message.id(),
            text.unwrap_or_else(|| message.id().to_owned()),
        )
    }

    fn size(&self, size: Bytes) -> String {
        let (id, amount) = size_message(size);
        let mut arguments = FluentArgs::new();
        arguments.set("amount", FluentValue::from(amount));
        self.format(id, &arguments)
            .unwrap_or_else(|| amount.to_string())
    }

    /// The message `id` with `arguments` filled in, from the chosen language
    /// or else from the fallback.
    fn format(&self, id: &str, arguments: &FluentArgs<'_>) -> Option<String> {
        [&self.chosen, &self.fallback]
            .into_iter()
            .find_map(|bundle| {
                let pattern = bundle.get_message(id)?.value()?;
                let mut problems = Vec::new();
                Some(
                    bundle
                        .format_pattern(pattern, Some(arguments), &mut problems)
                        .into_owned(),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use fluent_bundle::{FluentArgs, FluentResource};

    use super::{Catalog, TRANSLATIONS, bundle, size_message};
    use crate::text::{Bytes, Message};

    /// The text without the marks that keep a value's writing direction
    /// from mixing with the sentence around it.
    fn plain(text: &str) -> String {
        text.replace(['\u{2068}', '\u{2069}'], "")
    }

    #[test]
    fn every_catalog_is_free_of_mistakes() {
        for translation in TRANSLATIONS {
            let parsed = FluentResource::try_new(translation.messages.to_owned());
            let mistakes = parsed.err().map(|(_, mistakes)| mistakes);
            assert_eq!(mistakes, None, "in the catalog for `{}`", translation.tag);
        }
    }

    /// The identifiers of the messages a catalog defines. In Fluent a
    /// message starts at the beginning of a line with its identifier;
    /// comments start with `#`, terms with `-`, and everything that belongs
    /// to a message is indented.
    fn defined(messages: &str) -> BTreeSet<String> {
        let starts_a_message =
            |line: &&str| line.starts_with(|first: char| first.is_ascii_alphabetic());
        let identifier = |line: &str| line.split([' ', '=']).next().unwrap_or(line).to_owned();
        messages
            .lines()
            .filter(starts_a_message)
            .map(identifier)
            .collect()
    }

    #[test]
    fn the_first_catalog_holds_exactly_the_messages_the_code_declares() {
        let sizes = [
            "size-bytes",
            "size-kilobytes",
            "size-megabytes",
            "size-gigabytes",
        ];
        let declared: BTreeSet<String> = Message::every()
            .iter()
            .map(Message::id)
            .chain(sizes)
            .map(str::to_owned)
            .collect();
        assert_eq!(defined(TRANSLATIONS[0].messages), declared);
    }

    #[test]
    fn no_catalog_holds_a_message_the_first_lacks() {
        let known = defined(TRANSLATIONS[0].messages);
        for translation in TRANSLATIONS {
            let unknown: Vec<String> = defined(translation.messages)
                .difference(&known)
                .cloned()
                .collect();
            assert_eq!(
                unknown,
                Vec::<String>::new(),
                "in the catalog for `{}`",
                translation.tag
            );
        }
    }

    #[test]
    fn every_message_gets_exactly_the_values_it_shows() {
        for translation in TRANSLATIONS {
            let bundle = bundle(translation);
            for message in Message::every() {
                let Some(pattern) = bundle
                    .get_message(message.id())
                    .and_then(|found| found.value())
                else {
                    continue;
                };
                let mut arguments = FluentArgs::new();
                for (name, _) in message.values() {
                    arguments.set(name, format!("<{name}>"));
                }
                let mut problems = Vec::new();
                let text = bundle.format_pattern(pattern, Some(&arguments), &mut problems);
                assert_eq!(problems, [], "`{}` in `{}`", message.id(), translation.tag);
                for (name, _) in message.values() {
                    let shown = text.contains(&format!("<{name}>"));
                    assert!(
                        shown,
                        "`{}` in `{}` never shows `{name}`",
                        message.id(),
                        translation.tag
                    );
                }
            }
        }
    }

    #[test]
    fn a_text_carries_its_message_and_its_values() {
        let catalog = Catalog::new(&["en-GB"]);
        let text = catalog.text(&Message::TooLarge {
            name: "poster.png".to_owned(),
            needed: Bytes(3_460_000_000),
            limit: Bytes(512_000_000),
        });
        assert_eq!(text.id(), "error-too-large");
        assert_eq!(
            plain(text.as_str()),
            "“poster.png” needs 3.5 GB of memory and 512 MB is available to Photolith. \
             Close other documents and try again."
        );
        assert_eq!(text.to_string(), text.as_str());
    }

    #[test]
    fn a_language_without_a_translation_gets_the_first_catalog() {
        let english = Catalog::new(&[]);
        let message = Message::Damaged {
            name: "a.png".to_owned(),
        };
        for preferred in [&["tlh", "x"][..], &["not a tag"], &["de-AT", "en"]] {
            assert_eq!(
                Catalog::new(preferred).text(&message),
                english.text(&message)
            );
        }
    }

    #[test]
    fn a_size_is_shown_in_the_unit_that_suits_it() {
        let shown = |bytes| size_message(Bytes(bytes));
        assert_eq!(shown(0), ("size-bytes", 0.0));
        assert_eq!(shown(999), ("size-bytes", 999.0));
        assert_eq!(shown(1000), ("size-kilobytes", 1.0));
        assert_eq!(shown(1_250_000), ("size-megabytes", 1.3));
        assert_eq!(shown(999_949_999), ("size-megabytes", 999.9));
        assert_eq!(shown(2_000_000_000), ("size-gigabytes", 2.0));
        assert_eq!(shown(u64::MAX), ("size-gigabytes", 18_446_744_073.7));
    }

    #[test]
    fn one_byte_is_not_plural() {
        let catalog = Catalog::new(&["en"]);
        assert_eq!(plain(&catalog.size(Bytes(1))), "1 byte");
        assert_eq!(plain(&catalog.size(Bytes(2))), "2 bytes");
        assert_eq!(plain(&catalog.size(Bytes(0))), "0 bytes");
    }
}
