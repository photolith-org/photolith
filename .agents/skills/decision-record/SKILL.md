---
name: decision-record
description: Records a decision that binds later work in docs/decisions/, or changes or replaces an existing record. Use when an issue labeled decision is settled, or when a change sets a rule that others must follow.
---

# Record a decision

A decision record says what was decided and why, so nobody has to rediscover it. It is short, and it describes the state as decided, not how the decision was reached; the issue and the pull request keep the discussion.

## When

- An issue labeled `decision` is settled.
- A change sets something later work must follow: a format, a rule of the layout, a dependency policy, a design choice others would otherwise question.
- Not for what the code or `AGENTS.md` already shows plainly, and not for history.

## Steps

1. **Check** `docs/decisions/` for a record that covers it. If one does, change that record, or replace it (step 4).
2. **Name** the file with the next free number and a short slug: `docs/decisions/NNNN-tile-size-and-layout.md`.
3. **Write** it in this form:

   ```markdown
   # A title that states the decision

   Status: accepted

   What is decided, in the present tense: the rule, its numbers and units, where it lives in the code.

   ## Why

   The reasons that still matter, with the measurements or sources behind them.

   ## Rejected

   Only an option someone would otherwise propose again, one line each, with the reason.

   ## Consequences

   - What follows for code and for later work.
   ```

4. **Replace** a record by writing a new one and setting the old one's status to `replaced by NNNN`, the new record's number. Do not rewrite the old record's content.
5. **Link** it where readers need it: from `docs/architecture.md` or `docs/behavior.md` if they describe the area, and from the issue.
6. **Add** it in the pull request that adopts the decision; changing a record always takes a pull request.

## Writing

- The final state only. No "tried", "dropped", "first version", "revised", and no dates of discussions or names of who chose what.
- Keep every detail that matters: numbers, units, limits, licenses, and the reason behind each.
- No task ids or links to private notes; refer to other records by number.
- The prose rules in `AGENTS.md` apply: plain, short, no conversation, no names of other commercial products.

## What catches a missed step

| Missed | Caught by |
|---|---|
| A product name | The names check, in the commit hook and in CI |
| A spelling error | The check's spelling step |
| A stale record that a new one replaced | **Nothing.** Search `docs/decisions/` before writing |
