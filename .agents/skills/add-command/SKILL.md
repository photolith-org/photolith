---
name: add-command
description: Adds a command to the core or changes one, with its declaration, how the application carries it out or rejects it, how a user reaches it, and its tests. Use when the app must be able to do something new on request, or when a command gains a field or a new way to be wrong.
---

# Add a command

Every user action is a command: plain data with a stable ID. Menus, keys, tests and user interfaces all send the same ones.

Look for one that fits first, in `Command` (`core/app/src/command.rs`). A new value of one of its fields may be enough. A gated feature gets no command: ask the maintainer.

## Steps

1. **Declare it** in `core/app/src/command.rs`:
   - one entry in `commands!`: its variant, fields (document each: unit, coordinate space, what is valid), stable `"area.action"` ID, message, and what it `Needs`. The macro generates `Command`, its `serde` rename, `Command::id` and `COMMANDS` together;
   - an example in `every()` in the tests, at the same place as in `commands!`.
2. **Name it** with a `Command...` message: see the `i18n-string` skill.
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
| Carrying it out in `Application::command` | The compiler |
| The example in `every()`, or its order | `the_table_lists_every_command_once_in_order` |
| The message, in the code or the catalog | The compiler, or the catalog tests |
| Any way it can be wrong | `the_table_covers_every_command_that_can_be_wrong` |
| Some of the ways it can be wrong | Nothing: that test wants one for each command |
| Publishing a topic | Only a test that reads the topic |
