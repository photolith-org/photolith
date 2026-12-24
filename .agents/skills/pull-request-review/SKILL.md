---
name: pull-request-review
description: Reviews a pull request against its issue and AGENTS.md, from reading the context to leaving the review on GitHub. Use when asked to review a pull request, or before approving one.
---

# Review a pull request

Every pull request needs an approval from someone other than its author. The review decides whether the change does what its issue asks, in the way this project works, and nothing else.

## 1. Read the context

```sh
gh pr view <number>      # the description, and the issue it closes
gh pr checks <number>    # CI, the Text workflow, the window check
```

Read the issue too: its "Done when" is what the change is measured against. If a check fails, the author fixes that first; say so and stop.

## 2. Read the change

`gh pr diff <number>` shows it. For anything beyond a few lines, run it: `gh pr checkout <number>` (it asks first, as it changes the checkout), then `cargo xtask check`. For a visual change, compare the screenshots and any video before and after in the description, or take them with `cargo xtask ui-shot`.

## 3. Look at it from each angle

- **Correctness:** it does what the issue asks; edge cases, failure paths and inputs from files are handled.
- **Tests:** each new behavior has a test that would fail without the change, of the kind `AGENTS.md` asks for (golden image, fuzz target, scenario).
- **Scope:** nothing outside the issue. An unrelated fix belongs in a pull request of its own.
- **Reuse:** nothing rewritten that the code already has.
- **Simplicity:** no state that could be derived, no copy-paste with small differences, no nesting or abstraction the problem does not need. Clarity beats brevity.
- **Cost:** no repeated work on hot paths, nothing slow on an interface thread or in a command handler.
- **Depth:** a fix at the level that owns the problem, not a special case layered on top.
- **Rules and records:** what every platform shares is in the core and what is one platform's own is not (decision 0009); no literal text or appearance; docs, decision records and the changelog changed with the code; comments are reasons, not narration.

The title becomes the commit subject on `main`. The Text workflow checks its form and the names; read it for meaning: imperative, plain, about what changed.

## 4. Write the review

One comment per finding, on its line, with the reason and, where it helps, the fix. Separate what blocks the merge (a defect, a broken rule, a missing test) from preferences, which are suggestions. Then:

```sh
gh pr review <number> --request-changes --body "..."   # something blocks
gh pr review <number> --approve --body "..."           # nothing does
```

Both ask first. Approve only when nothing blocks, and say what was checked and what was not.

## What catches a missed step

| Missed | Caught by |
|---|---|
| A failing check, a bad title form, a banned name | The required checks |
| A change outside the issue, a missing test, a wrong design | **Nothing.** That is the review's job |
