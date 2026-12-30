---
name: i18n-string
description: Adds, changes or removes text that the user sees or a screen reader speaks, through the message catalog that every interface shares. Use for labels, tooltips, menu items, errors, notices, accessible names, and numbers or sizes shown in words.
---

# Text for the user

All text comes from the core, as messages. A user interface shows the `Text` it is given. It writes out none, and joins none together.

## Steps

1. **Look for a message with the same meaning** in `core/app/src/text.rs`. Share a message only when the meaning is the same in every place. The same English words with two meanings are two messages, as other languages may tell them apart.
2. **Declare it** in `messages!` in `core/app/src/text.rs`; the variant needs no doc comment. A value it shows is a named field: a `String` is shown as it is, `Bytes` in the unit that suits it, and `Percent` with its sign. Another kind of value needs its own `Value`; a number with a unit or sign is written as a unit message, as `percent` is, and the catalog formats it as one value.
3. **Write it** in `locales/en/app.ftl` under the same ID, in the section for its part of the app:
   - Where the words alone do not say what it is for, a `#` comment right above it says so, and what each value is; translators read only this file.
   - A whole phrase or sentence, with named values in it, such as `{ $name }`. Never build one out of pieces: word order differs between languages.
   - Anything counted needs a selector for plurals; `size-bytes` has one.
   - The app's name is `{ -app-name }`.
   - A menu entry can name the letter that chooses it, one of its own, in an attribute: `.access = y`. Without one it gets the first that is free in its menu.
4. **Show it** with `catalog.text(&Message::...)` where the core builds a topic's state, in a field of type `Text`.
5. **Say it again when the language changes.** `Application` publishes its topics again then, so text made while a topic is built needs nothing more. State that keeps a text, as jobs and notices do, must also keep its `Message`, and the code that handles the change must make the text again from it.

An error says what happened and what the user can do about it. What went wrong inside goes to the log (`core/app/src/error.rs` has both).

Each value in a text stands between two invisible marks (U+2068 and U+2069), which keep names readable in text of the other direction; a text that is one value alone has none. No mark stands between a number and its unit, as in right-to-left text one would part a sign from its number. A test that compares a text with a value in it must include the marks, or compare the ID and look for the value.

## What catches a missed step

The tests named here are in `core/app/src/catalog.rs`, but for the last.

| Missed | Caught by |
|---|---|
| A message in only one of the code and the English catalog | `the_first_catalog_holds_exactly_the_messages_the_code_declares` |
| A value that is missing, or has another name | `every_message_gets_exactly_the_values_it_shows` |
| A mistake in the catalog's syntax | `every_catalog_is_free_of_mistakes` |
| A translation of a message that is gone | `no_catalog_holds_a_message_the_first_lacks` |
| A kept text that is not said again | Only a test that changes the language, such as `a_change_of_language_says_the_published_texts_again` in `core/app/tests/open_and_view.rs` |
| Text written out in a user interface, or a sentence built from pieces | **Nothing.** Look for both in the diff |
| A message that nothing shows any more | **Nothing.** Search for its variant |
