// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Compiled-in Fluent message catalogs and text formatting.

use std::sync::Arc;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

use crate::text::{Bytes, Message, Percent, Text, Value};

struct Translation {
    tag: &'static str,
    messages: &'static str,
}

/// First entry is the fallback locale.
const TRANSLATIONS: &[Translation] = &[Translation {
    tag: "en",
    messages: include_str!("../../../locales/en/app.ftl"),
}];

type Bundle = FluentBundle<Arc<FluentResource>>;

/// One translation's messages, parsed once and read two ways.
struct Bundles {
    /// Each value between isolation marks (U+2068, U+2069), so a name stays readable in text of
    /// the other direction.
    messages: Bundle,
    /// Unit messages, a number and its unit as one value: a mark between a number and a sign
    /// would part them in right-to-left text (Unicode Bidirectional Algorithm, rule W5).
    units: Bundle,
}

impl Bundles {
    fn new(translation: &Translation) -> Self {
        let language: LanguageIdentifier = translation.tag.parse().unwrap_or_default();
        // Keep valid messages if a catalog has syntax errors; tests reject any parse errors.
        let resource = FluentResource::try_new(translation.messages.to_owned())
            .unwrap_or_else(|(sound, _)| sound);
        let resource = Arc::new(resource);
        let bundle = || {
            let mut bundle = FluentBundle::new_concurrent(vec![language.clone()]);
            bundle.add_resource_overriding(Arc::clone(&resource));
            bundle
        };
        let mut units = bundle();
        units.set_use_isolating(false);
        Self {
            messages: bundle(),
            units,
        }
    }
}

/// Decimal SI units (1000-based) for file/memory sizes.
const UNIT_STEP: u64 = 1000;

#[expect(
    clippy::cast_precision_loss,
    reason = "formatted to one decimal place, well below f64 precision loss"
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

/// Active locale message catalog with English fallback.
pub struct Catalog {
    chosen: Bundles,
    fallback: Bundles,
}

impl Catalog {
    /// Selects the first available translation matching `preferred` BCP-47 tags by language,
    /// falling back to English.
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
            chosen: Bundles::new(chosen),
            fallback: Bundles::new(first),
        }
    }

    /// Formats `message` using the active catalog.
    #[must_use]
    pub fn text(&self, message: &Message) -> Text {
        let mut arguments = FluentArgs::new();
        for (name, value) in message.values() {
            match value {
                Value::Verbatim(text) => arguments.set(name, text),
                Value::Size(size) => arguments.set(name, self.size(size)),
                Value::Percentage(percentage) => arguments.set(name, self.percentage(percentage)),
            }
        }
        let messages = [&self.chosen.messages, &self.fallback.messages];
        let text = format(messages, message.id(), &arguments);
        // Surface the message ID if missing from all catalogs; tests rule this out.
        Text::new(
            message.id(),
            text.unwrap_or_else(|| message.id().to_owned()),
        )
    }

    /// The place, in characters, of the letter that a menu entry named by `message` is to be chosen
    /// by, where its translation says one, in an attribute `access`.
    pub(crate) fn access(&self, message: &Message) -> Option<usize> {
        let messages = [&self.chosen.messages, &self.fallback.messages];
        // Of the language the name itself comes in.
        let bundle = messages
            .into_iter()
            .find(|bundle| bundle.has_message(message.id()))?;
        let attribute = bundle.get_message(message.id())?.get_attribute("access")?;
        let mut problems = Vec::new();
        let letter = bundle.format_pattern(attribute.value(), None, &mut problems);
        let letter = letter.chars().next()?;
        let name = self.text(message);
        name.as_str().chars().position(|known| known == letter)
    }

    fn size(&self, size: Bytes) -> String {
        let (id, amount) = size_message(size);
        self.unit(id, amount)
    }

    fn percentage(&self, percentage: Percent) -> String {
        self.unit("percent", f64::from(percentage.hundredths) / 100.0)
    }

    /// Formats unit message `id` for `amount`, the number and its unit as one value.
    fn unit(&self, id: &str, amount: f64) -> String {
        let mut arguments = FluentArgs::new();
        arguments.set("amount", FluentValue::from(amount));
        let units = [&self.chosen.units, &self.fallback.units];
        format(units, id, &arguments).unwrap_or_else(|| amount.to_string())
    }
}

/// Formats message `id` from the first of `bundles` that holds it.
fn format(bundles: [&Bundle; 2], id: &str, arguments: &FluentArgs<'_>) -> Option<String> {
    bundles.into_iter().find_map(|bundle| {
        let pattern = bundle.get_message(id)?.value()?;
        let mut problems = Vec::new();
        Some(
            bundle
                .format_pattern(pattern, Some(arguments), &mut problems)
                .into_owned(),
        )
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use fluent_bundle::{FluentArgs, FluentResource};

    use super::{Bundle, Bundles, Catalog, TRANSLATIONS, size_message};
    use crate::text::{Bytes, Message, Percent};

    /// Unit messages: the catalog formats them itself, so `Message` does not declare them.
    const UNITS: [&str; 5] = [
        "size-bytes",
        "size-kilobytes",
        "size-megabytes",
        "size-gigabytes",
        "percent",
    ];

    /// Strip Fluent bidi isolation marks (FSI/PDI).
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

    /// Top-level Fluent message IDs start with an ASCII letter at column 0.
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
        let declared: BTreeSet<String> = Message::every()
            .iter()
            .map(Message::id)
            .chain(UNITS)
            .map(str::to_owned)
            .collect();
        assert_eq!(defined(TRANSLATIONS[0].messages), declared);
    }

    #[test]
    fn a_letter_that_chooses_an_entry_is_one_of_its_name() {
        for translation in TRANSLATIONS {
            let messages = translation.messages.lines();
            let letters: Vec<&str> = messages
                .filter_map(|line| line.trim_start().strip_prefix(".access = "))
                .collect();
            let single = |letter: &&str| letter.chars().count() == 1;
            assert!(letters.iter().all(single), "in `{}`", translation.tag);
            let catalog = Catalog::new(&[translation.tag]);
            // What it leaves out comes from the first, with that one's letter.
            let own = defined(translation.messages);
            let every = Message::every();
            let every = every.iter().filter(|message| own.contains(message.id()));
            let found = every.filter_map(|message| catalog.access(message));
            assert_eq!(found.count(), letters.len(), "in `{}`", translation.tag);
        }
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

    /// Formats message `id` from `bundle`, where it has one, with a marker for each of `names`,
    /// and fails unless it formats without problems and shows every marker.
    fn assert_shows(bundle: &Bundle, id: &str, names: &[&str], tag: &str) {
        let Some(pattern) = bundle.get_message(id).and_then(|found| found.value()) else {
            return;
        };
        let mut arguments = FluentArgs::new();
        for name in names {
            arguments.set(*name, format!("<{name}>"));
        }
        let mut problems = Vec::new();
        let text = bundle.format_pattern(pattern, Some(&arguments), &mut problems);
        assert_eq!(problems, [], "`{id}` in `{tag}`");
        for name in names {
            let shown = text.contains(&format!("<{name}>"));
            assert!(shown, "`{id}` in `{tag}` never shows `{name}`");
        }
    }

    #[test]
    fn every_message_gets_exactly_the_values_it_shows() {
        for translation in TRANSLATIONS {
            let bundles = Bundles::new(translation);
            for message in Message::every() {
                let names: Vec<&str> = message.values().into_iter().map(|(name, _)| name).collect();
                assert_shows(&bundles.messages, message.id(), &names, translation.tag);
            }
            for unit in UNITS {
                assert_shows(&bundles.units, unit, &["amount"], translation.tag);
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
    fn a_percentage_keeps_its_sign_beside_it_in_a_right_to_left_language() {
        // Hebrew writes a percentage as English does, so this holds for its own catalog too.
        let catalog = Catalog::new(&["he"]);
        let percent = Percent { hundredths: 7600 };
        assert_eq!(catalog.percentage(percent), "76%");
        let zoom = catalog.text(&Message::StatusZoom { percent });
        assert_eq!(zoom.as_str(), "76%");
    }

    #[test]
    fn a_percentage_shows_its_decimals_without_trailing_zeros() {
        let catalog = Catalog::new(&["en"]);
        let shown = |hundredths| catalog.percentage(Percent { hundredths });
        assert_eq!(shown(3333), "33.33%");
        assert_eq!(shown(1250), "12.5%");
        assert_eq!(shown(10_000), "100%");
        assert_eq!(shown(5), "0.05%");
        assert_eq!(shown(639_999), "6399.99%");
    }

    #[test]
    fn a_unit_in_a_sentence_is_set_apart_whole() {
        let catalog = Catalog::new(&["en"]);
        let told = catalog.text(&Message::OutOfMemory {
            needed: Bytes(3_460_000_000),
        });
        assert_eq!(
            told.as_str(),
            "The system could not provide \u{2068}3.5 GB\u{2069} of memory. \
             Close other documents or applications and try again."
        );
    }

    #[test]
    fn one_byte_is_not_plural() {
        let catalog = Catalog::new(&["en"]);
        assert_eq!(catalog.size(Bytes(1)), "1 byte");
        assert_eq!(catalog.size(Bytes(2)), "2 bytes");
        assert_eq!(catalog.size(Bytes(0)), "0 bytes");
    }
}
