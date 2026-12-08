# AI PR reviewer

An advisory reviewer for psibase pull requests. It learns from how the team actually reviews code and surfaces likely review feedback before a human reviewer sees the PR.

## Scope

- Advisory only. It never blocks a PR and never posts comments on its own.
- Starts as a local, personal tool. The long-term goal is to run it on every PR.
- Refreshed manually. A single training run is expected to be enough; there is no scheduled retraining.

## Training data

- Source: all PRs in the gofractally/psibase repository.
- The scraper uses an authenticated GitHub account and is tuned to that account's rate limits. If those limits make the run long, it is scheduled overnight, when Michael is not using the machine.
- Input: the diff between the code as first submitted and the code as merged.
- Labels: the review comments on that PR, attached to the changes they prompted.
- Each review comment is matched to code by GitHub's own line anchors for that comment. The tool expands outward from those lines to pull in as much surrounding code as the context needs.
- Initial labeling is done by a general model, such as Grok or Claude Haiku. Its labels train the classifier; they are not used directly at review time.
- The labeling model is chosen at implementation time by weighing cost against capability. It must be strong enough to reliably assign the review category, so candidate models from Cursor's lineup are evaluated on that task before the final pick, and the cheapest one that does it well is used.
- The labeling prompt is drafted by a capable AI agent during implementation. Michael can give input, but the agent owns it.
- Sending PR data to hosted models for labeling is acceptable: psibase is open source and all of its PR data is already public. The local-only requirement applies to the classifier, not to labeling API calls.

## Categories

The classifier separates feedback into five labels:

1. Code style
2. Logic issues
3. Test issues
4. Comment style
5. AI common mistakes

The fifth label covers mistakes AI-written code tends to make. Its rules are stated positively (what correct code does) rather than as a list of past errors, and it is included in classifier training like the other four.

The seed signal for this label is explicit human callouts in review comments from roughly the last three to six months, where reviewers flagged a change as AI-generated (for example, "this looks like AI slop" or "AI making verbose comments").

## Classifier

- Model: an open-source classifier, chosen by the implementer. It must run locally and support fine-tuning on psibase PR data. Review data does not leave the machine at review time.
- The commercial ZEV decision model (zev-decide.com) is not used, because fine-tuning it requires a paid enterprise license.
- `zev-rs` (github.com/bhubbard/zev-rs) is a separate MIT-licensed engine, not the ZEV model. Evaluate it on its own merits like any other candidate.
- Each input is a single review hunk plus its surrounding code, not a whole diff, sized to the chosen model's context limit.

## Evaluation

There is no held-out test set. The team keeps developing on GitHub, so review feedback on each new PR serves as rolling evaluation of the classifier.

## Output

A list of findings, one row per finding, ranked by confidence score. Each row is tagged with its category (code style, logic issues, test issues, comment style, or AI common mistakes) shown alongside its confidence score. There is no separate severity measure. Nothing is posted to GitHub automatically.

Confidence thresholds and calibration are left to the implementer's judgment. They are set after an initial sweep catalogs roughly 30 to 50 review comments and a human verifier checks the category tags on that seed set.

## TUI

The tool ships with a terminal UI from the start.

The TUI framework is left to the implementer; use whichever works best.

- Findings are listed in confidence order.
- The user multi-selects rows and sends them to Claude Opus 5.5 (medium effort) to produce fixes.
- Opus is called through Cursor, using Michael's own Cursor account and key.
- Each accepted fix is committed immediately as its own commit and pushed to the PR branch.
- A fix that would change code outside the selected finding's scope is not applied. It is queued in the TUI for the user to approve or reject.

## Conflicting fixes

When two fixes touch the same code in incompatible ways, the agents producing them get one round to reconcile. If they still conflict, both fixes are flagged in the TUI for the user to decide.

## Rules

The learned rules, including the positively stated AI-common-mistakes rules, are not stored in this repository. They are built into the reviewer tool itself, so the tool improves as its rules improve.

## Distribution

The TUI and the classifier are built together as a standalone tool, not as part of the standard Cursor extension. The tool is designed so it can later be integrated into a Cursor or Visual Studio Code extension, such as Michael's existing Cursor extension.

The tool's code lives in the same repository as that Cursor extension, believed to be `psibase-dev-tools` (name not yet confirmed), as its own standalone tool within that repository.
