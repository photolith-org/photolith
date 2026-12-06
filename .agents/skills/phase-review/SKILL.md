---
name: phase-review
description: Reviews a finished phase before its milestone closes, with a code-quality pass over the whole codebase and then the exit criteria in the running app. Use when the last build issue of a milestone is done, or when a phase's review issue is picked up.
---

# Review a phase

The review covers the whole implementation, not only the phase's own code. Copy this checklist into the review issue and tick it off:

```
- [ ] 1. Build work done; review started on the maintainer's word
- [ ] 2. Code scanned, findings listed
- [ ] 3. Findings fixed or filed
- [ ] 4. Numbers measured
- [ ] 5. Dependencies checked
- [ ] 6. Exit criteria shown
- [ ] 7. Changelog updated; issue and milestone closed
```

## 1. Start

When the last build issue of the milestone closes, tell the maintainer that the build work is done and the review comes next. Start on their word.

## 2. Scan the code

Read every crate and interface, area by area, against `AGENTS.md`, from the angles a pull request review uses (`.agents/skills/pull-request-review/SKILL.md`, step 3). A phase review leans on three of them, as code written over a whole phase drifts most there:

- **Reuse:** helpers, tables and types that grew twice in different places. Name the one to keep.
- **Simplification:** state that can be derived, copy-paste with small differences, deep nesting, dead code, comments that restate the code. Name the simpler form.
- **Depth:** special cases layered over shared code where the shared code should change instead.

Keep the balance:

- Behavior never changes. A refactor and a fix are separate pull requests.
- Clarity beats brevity: no dense one-liners, no conditions nested inside one expression.
- A helpful abstraction stays; one function keeps one job.

List each finding with its file, its line and what it costs.

## 3. Fix

Each finding becomes a small pull request of its own, or an issue in a later milestone when it is larger. After each fix, run `cargo xtask check`; if it fails, fix it and run it again. A golden image that changes needs its reason.

## 4. Measure

Measure against the targets in `docs/architecture.md` section 13, with `cargo xtask bench` on documents from `cargo xtask sample`. Record the numbers and the machine in the review issue. Ask before measuring on someone else's machine.

## 5. Check the dependencies

`cargo xtask check` audits licenses and advisories. Look also for anything unmaintained, or behind the pinned runtime. Ask the maintainer whether each approved identifier is still needed, and about the gated features.

## 6. Show the exit criteria

Walk the milestone's exit criteria with the maintainer in the running app, with screenshots for what the interface shows.

## 7. Close

Add what users will notice to the changelog's Unreleased section. Close the review issue and the milestone once the maintainer agrees; anything left over becomes an issue in a later milestone.

## What catches a missed step

| Missed | Caught by |
|---|---|
| A failing check | CI |
| A finding left in prose | **Nothing.** Every finding is a pull request or an issue |
