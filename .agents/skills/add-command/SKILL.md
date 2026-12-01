---
name: add-command
description: Add a command to the core, or change one. Use when the user or a script must be able to ask the app for something it cannot do yet, or when a command gets a new field or a new way to be wrong.
---

# Add a command

Every user action is a command: plain data with a stable ID. Menus, keys, tests and user interfaces all send the same ones.

Look for one that fits first, in `Command` (`core/app/src/command.rs`). A new value of one of its fields may be enough. A gated feature gets no command: ask the maintainer.

## Steps

1. **Declare it** in `core/app/src/command.rs`:
   - the variant in `Command`, with `#[serde(rename = "area.action")]`. Document each field: its unit, its coordinate space, what is valid. The ID is stored and sent, so it stays as it is;
   - its row in `COMMANDS`: the ID, the message that names it, and what it `Needs`;
   - its arm in `Command::id`;
   - an example in `every()` in the tests, at the same place as in `COMMANDS`.
2. **Name it** with a `Command…` message: see the `i18n-string` skill.
3. **Carry it out** in `Application::command` (`core/app/src/application.rs`):
   - Check everything first. A command that is wrong returns a `Rejection` (`core/app/src/topics.rs`) and changes nothing. Numbers from outside may be infinite or not numbers at all.
   - Change the state, then publish every topic the change shows in. The dock has `arrange` and `change_dock` for this; they also save it.
   - Stay well under a millisecond. Slow work goes to the worker pool with a snapshot of what it needs, comes back as an `Input`, and can be cancelled.
   - When many can wait at once and only their sum or the latest counts, join them in `Application::merge`. Never join a bad one to a good one.
4. **Make it reachable**: a menu item (`core/app/src/menu.rs`), a key, or a control that a user interface makes from published state. An action that takes a drag also needs a way without one. A command that only reports something, such as `view.resize`, needs none of these.
5. **Test it**:
   - In `core/app/tests/rejections.rs`, add every way it can be wrong to the lists behind `bad_commands`. If nothing can be, add its ID to `ALWAYS_TAKEN`, in alphabetical order, and say why in the comment there.
   - Test what it does through `App`, in the file in `core/app/tests` for that part of the app.
   - Send it in its serialized form in a scenario (`tools/scenario`), with a golden image if it changes pixels.

Then run `cargo xtask check`.

## What catches a missed step

| Missed | Caught by |
|---|---|
| The arm in `Command::id`, or carrying it out | The compiler |
| Either the row in `COMMANDS` or the example in `every()`, or their order | `the_table_lists_every_command_once_in_order` |
| **Both** the row and the example | **Nothing.** The command works, but the `commands` topic does not list it |
| An ID that differs between `serde` and `Command::id` | `the_serialized_form_names_the_command_by_its_identifier` |
| The message, in the code or the catalog | The compiler, or the catalog tests |
| Any way it can be wrong, once it is in `COMMANDS` | `the_table_covers_every_command_that_can_be_wrong` |
| Some of the ways it can be wrong | Nothing: that test wants one for each command |
| Publishing a topic | Only a test that reads the topic |
