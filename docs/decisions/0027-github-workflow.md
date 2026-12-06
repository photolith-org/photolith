# Work is planned and reported in issues, and recorded in pull requests

Status: accepted

- **Milestones are phases.** Each states its goal and exit criteria and ends with a review issue that is blocked by the rest. Later stages hold whole features, split into phases when their turn comes.
- **Issues are planned tasks and reports.** Reports from users (bugs, file compatibility, feature requests) arrive with the `triage` label; triage confirms one, labels its area, and gives it a milestone when it belongs to the plan. Small fixes need no issue.
- **Tasks** are written so someone can start cold: the goal, what done means and which tests show it, what is out of scope, the files it will likely touch, and the decisions and docs it relies on. Dependencies are "blocked by" links, and a feature that splits into parts becomes sub-issues. Work that crosses the facade has its data shape written into the parent issue first, so core and interface work can run side by side.
- **Claiming.** Any open issue with a clear scope, no open blocker and no open decision can be taken, in a milestone or not. One assignee claims it. Labels name the areas. The core and each native interface have a team named after their label, which reviews changes to their folders; a team does not own its area's issues. The maintainer, the owner in `CODEOWNERS`, decides dependencies, gated features and decisions; collaborators with write access branch in this repository, everyone else works from a fork.
- **Pull requests are the record.** One branch and one pull request per issue. The pull request closes its issue and says what changed, why, and how it was tested.
- **Decisions.** A decision that binds later work is debated in an issue labeled `decision` and recorded in `docs/decisions/` by the pull request that adopts it. Changing one takes a pull request.
- **Merging.** Squash merges only, with the pull request's title as the commit subject. CI checks the title together with the " (#N)" GitHub appends, against the same rules the commit hook applies. Every changed file needs an approval from one of its code owners other than the author; the maintainer may merge their own once the checks pass. The names check runs on every text on GitHub (decision 0028). `CODEOWNERS` sends changes to the core and the native interfaces to their teams, and everything else to the maintainer, the project's rules and every Cargo manifest included. The maintainer belongs to every team, so a change by a team's only other member still has an owner to approve it.
- **Credit.** Trailers such as `Co-authored-by` stay, whether GitHub adds them for people who have commits in a pull request or an author's tool adds them; attribution to tools is the author's choice.

## Why

- Several people work in parallel; dependency links and written briefs keep them out of each other's way without anyone owning an area's issues.
- Each commit on the default branch is one change that passed the whole check, and its "(#N)" leads to the full record.
- Nobody has to tidy branch history.
