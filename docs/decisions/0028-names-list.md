# The names list stays out of the repository

Status: accepted

The list of names the project never writes is a secret of the GitHub environment `names`, which only workflows running from `main` may use. `cargo xtask names` reads it from the environment (`PHOTOLITH_BANNED_TERMS`, and `PHOTOLITH_ALLOWED_IDENTIFIERS` for approved machine identifiers).

The Text workflow (`.github/workflows/text.yml`) runs from `main`'s own code and checks:

- what lands in the repository, whoever wrote it: a pull request's title, which becomes the commit subject, and the added lines and new paths of its changes, read as data and never run; each push to `main`, its commit messages and every file;
- what the project's own people write (the owner, members and collaborators): issues, comments, reviews, pull request descriptions and commits, without the lines they quote;
- milestones, labels and releases.

Reports from users are their own words and may name the programs they compare with; the check leaves them alone. Replies, titles and summaries by the project describe the behavior instead.

It reads text from the event file, never through step variables, so logs never show it. A report names the place (a file and a line) with any listed name masked, and redacts the place entirely if a name would still show. Run titles are fixed, never a pull request's title or a commit message.

On a contributor's machine the list is optional: maintainers keep it in `private/names.toml`, which cargo reads; without it the hooks skip the names step, and `cargo xtask check --without-names` says so.

## Why

- The list itself names the products it keeps out, so it can never be in a tracked file, a log or a report.
- A workflow file changed on a branch runs with that branch's code; only an environment limited to `main` keeps the list from such code.

## Consequences

- CI's `Check` job runs with `--without-names`; the names check is the Text workflow's.
- A name the project's own people write in an issue, a comment or a description is reported after it is posted. Fixing it means editing the text and deleting the old revision from its edit history.
- An issue whose title names another product may be retitled to describe the behavior, so lists and milestones stay clean; its body stays the reporter's.
- A GitHub secret cannot be read back: whoever maintains the list keeps a copy outside the repository.
