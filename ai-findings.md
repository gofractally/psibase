# AI document findings

Analysis of the agent-facing documents on `mm/ai-guidance-docs` at commit `23051bc`: the two `AGENTS.md` files, the two skills and their references, the `.claude/skills` symlinks, and the adoption proposal. File and line references are to that commit. Each finding separates what was verified from judgment.

## Summary

The two skills are a good base, the two `AGENTS.md` files are the weak part, and nothing ties the set together. Size is not the issue. The findings that matter most:

1. **The root guide does not route.** Every task loads it, but it does not point to the skills, the specs, or how to build and test. Someone changing consensus code is never told that the C++ and Rust versions must change together.
2. **The front-end guide is an outdated copy of the spec's principles.** Some of its rules describe behavior this branch's code does not have.
3. **The skills contradict each other on security.** One reference says never to put a check that guards a plugin inside that plugin. The main skill says that, for now, the plugin checks access. An agent that reads only the first could remove the only check there is today.
4. **The recommended examples fail the required audit.** The skills say to copy from apps such as Profiles and AppStore, which the repo lists as failing checks that new plugins must pass.

Keep the skills' layout: short main files, with tables saying when to read each reference. The biggest open decision is whether design rules should live only in the specs, with everything else linking to them. This analysis recommends that.

## Verdict

**The two skills are a good base. The two `AGENTS.md` files are the weak part, and nothing joins the set together.**

Size is not the problem: all eleven instruction files total about 10,200 tokens. The problems are routing, drift and trust:

- The root file never mentions the skills, the specs, the build or the tests.
- `packages/AGENTS.md` is an outdated copy of the spec's principles, with some rules this branch's code does not follow.
- The skills do not link to any document outside their own folders.
- A C++ or Rust core change gets almost no useful guidance.

## What loads for typical tasks

Tokens were counted with OpenAI's `o200k_base` tokenizer. Claude's counts will differ. The table assumes Claude Code or Cursor started at the root, with the agent following every matching pointer.

| Task | Loads | Tokens |
|---|---|---|
| Small service change | Root, packages, `psibase-app`, `service-memory` | ~3,200 |
| Same, if it affects events or queries | Adds `psibase-client-state`, `events` | ~6,200 |
| New page or view | Root, packages, both skills, `live-queries`, `account-names` | ~5,800 |
| Client plugin change | Root, packages, both skills, `live-queries`, `events` | ~6,600 |
| Page or plugin change involving another app | Adds `asking-another-app` | +1,900 |
| Broker or plugin runtime in `rust/` | Root, `psibase-client-state`, `host-and-broker` | ~3,000 |
| Other C++ or Rust core | Root only | ~500 |

How each tool finds these files, per its documentation:

- **Claude Code:**
  - It [reads `AGENTS.md`](https://code.claude.com/docs/en/memory) from v2.1.277, if no `CLAUDE.md` or `CLAUDE.local.md` exists at or above the working directory.
  - Nested files load when it opens a file in that directory.
  - [Project skills](https://code.claude.com/docs/en/skills) come from `.claude/skills`, so the symlinks are needed.
- **Codex:**
  - It [builds its `AGENTS.md` chain once](https://developers.openai.com/codex/guides/agents-md), from the root down to the starting directory. Started at the root, it does not load `packages/AGENTS.md`.
  - It reads `.agents/skills`, but since CLI 0.176.0 it [lists only skill names and locations](https://developers.openai.com/codex/skills) by default, not descriptions.
- **Cursor:** It applies [nested `AGENTS.md` files](https://cursor.com/docs/rules) by directory and [reads both skill folders](https://cursor.com/docs/skills).

## Findings, by impact

### 1. The root file does not route, and core work has no guidance

**Verified**
- `AGENTS.md` has 27 lines and no links. It covers documentation policy, comments and naming.
- It has no build, test, layout or skill pointers.
- Line 9 cites `pipeline/02-under-development.md` and `archived/` folders. Neither exists here.
- C++ and Rust consensus code must change together (`doc/consensus/paths.txt:3-6`), and `tools/check-consensus-twins.py` checks this. No agent document mentions it.
- The test runner and the Rust format check are in `README.md:86-94`, also unlinked.

**Why it hurts:** The only file every task loads spends its space on editing guidance files. A core agent can break the twin rule without ever seeing it.

**Direction:** Make the root a short map: layout, build and test commands, hard rules, and "if you are changing X, read Y". Move the documentation-maintenance rules into their own skill.

### 2. `packages/AGENTS.md` is a drifted copy of the spec

**Verified:** Principles 1–7 also appear in `client-plugins.md:68-94`, and the copies now differ.

| Topic | `packages/AGENTS.md` | Spec or code |
|---|---|---|
| View updates | "a view is told that something changed" (26) | "a view's open queries are answered again" (87) |
| Browser vault | Runs `vault.wasm` (23-24) | TypeScript site (`hosts.md:38`); sharing the module is an open question (`work.md:30`) |
| Principle 8 | Server-side storage encryption | The broker decides the same way on every host (95) |
| Plugin storage | "Server-side", citing [#2134](https://github.com/gofractally/psibase/pull/2134) (30-32) | Still in `localStorage` here (`pages.md:107`) |
| Session cookie | Expires with the token (35-36) | Fixed 30 days (`Host/plugin/auth/src/lib.rs:51,65`) |

The cookie rule also cites [#2619](https://github.com/gofractally/psibase/pull/2619), which is still open.

**Why it hurts:** The notify-then-reread model is what the client-state skill replaces. An agent gets both.

**Direction:** Keep the principles only in the spec and link to them. Move the legacy login and storage rules to a file scoped to the `Host` plugins, marked as built or planned.

### 3. The rules contradict each other on security and framing

**Verified**
- **Who checks callers:**
  - `host-and-broker.md:5` says "Never put a check that guards a plugin inside that plugin."
  - `psibase-app/SKILL.md:36`, `asking-another-app.md:58` and `packages/AGENTS.md:52-55` require plugin checks.
  - `psibase-client-state/SKILL.md:60` explains it: the broker should do this, but "For now, the plugin checks access."
- **Frames:** `psibase-client-state/SKILL.md:75` says never embed the supervisor in an app page. The required `clientPlugin()` library creates that frame itself outside the dock (`client-plugin.ts:731`).
- **"Supervisor"** means the broker in `asking-another-app.md:7`, but the browser host in `host-and-broker.md:3`.

**Why it hurts:** An agent that reads only the host reference could remove the only access check that exists today.

**Direction:** State today's rule first and the target second, in one place. Define broker, host, Supervisor and Home once.

**Also verified:** `packages/AGENTS.md` tells authors to document allowed callers in WIT, while `psibase-app/SKILL.md:39` says never to add a legacy `plugin/` crate, and `agents-enabling.md` says client plugins do not use WIT. The guide does not say that its WIT rules apply only to legacy plugins.

### 4. The skills do not link to the rest of the documentation

**Verified:** Every link in the skills stays inside its own skill. These useful documents are named vaguely or not at all:

| Skill text | Missing link |
|---|---|
| "update **What is built** in *Client plugins and their hosts*" (client-state 29) | `client-plugins/status.md` |
| "the book's app overview and call flows" (app 62) | `doc/src/development/apps/` |
| Prepared queries (`live-queries.md:27`) | `doc/src/development/front-ends/README.md`, which has the full steps |
| Account spelling (`account-names.md:18`) | `hosts.md:60`, which documents `account_names` |
| Compliance audit (client-state 81) | `tools/client-state/README.md`, which explains the allow-files |

- The front-ends README says `yarn build` alone does not generate prepared queries. `psibase-app/SKILL.md:126` lists `yarn build` without that warning.
- The status page is stale. `status.md:87` says "No app's page uses the step yet", but Tokens, VServer, AppStore and Psi do (`web-apps.cmake:408-438`).
- `client-plugins.md:23` says only Profiles uses live queries in both views. Psi, Accounts and Contacts also have both.

**Direction:** Add repository-relative links that say when to follow them. Fix the status page before sending agents there.

### 5. The recommended examples fail the required audit

**Verified**
- `psibase-client-state/SKILL.md:81` says "New plugins must pass all checks."
- `known-noncompliant.txt` lists AppStore (S1, S3), Profiles (S1) and Tokens (S1, D5, D8).
- `compliant.txt` has no entries.
- `psibase-app/SKILL.md:109` says to follow Profiles' layout. Profiles still has a legacy `plugin/`, which line 39 forbids adding.

**Why it hurts:** Agents copy examples more faithfully than prose.

**Direction:** Note each example's known failures beside it, or choose examples that pass.

### 6. Discovery is fragile

**Verified**
- `.gitignore:47` ignores `AGENTS.md`. The two existing files are tracked, but any new one needs `git add -f`.
- A default `rg` search did not find either existing file.
- `packages/AGENTS.md` does not cover the client plugins in `apps/` or the broker and runtime in `rust/`.

**Judgment:** The descriptions trigger well where they are shown. The names alone are weaker: `psibase-client-state` does not suggest events, queries or the broker.

**Direction:** Remove the ignore line, choose task-shaped skill names, and list both skills in the root file.

### 7. The "one home" rule is not followed

**Verified**
- "A view talks only to its own app's client plugin" is stated in full in `packages/AGENTS.md:12`, `psibase-app/SKILL.md:35` and `client-plugins.md:73`.
- "Base new or changed rules on…" is identical in both skills (app 30, client-state 25).
- `asking-another-app.md` overlaps heavily with `permissions.md`.

**Direction:** Specs own design and reasons; skills own procedure. Allow a skill to repeat a critical rule in one line, with a link.

### 8. The comment rule conflicts with the codebase and a skill

**Verified**
- `AGENTS.md:21` says "Never add a comment to code that a third-party developer would not see."
- About 36% of lines in the browser host source are comments, some of which keep mirrored code in sync.
- `asking-another-app.md:52` sends agents to `allowed_sites.rs`, where each entry "says what was consulted", in comments.
- Lines 23 and 27 carry PR numbers and a reviewer's name, while banning "details that will rot".

**Direction:** Confirm the intended scope, then state it with one exception for safety and sync notes.

### 9. The adoption proposal is out of date

**Verified**
- Three of its four design links are broken (`agents-enabling.md:98-100`).
- It suggests an `AGENTS.md` in `external/psio/`, which is fetched at build time and ignored by git.
- It suggests `AGENTS.local.md` (130), which Claude Code does not read.
- It says Nix makes toolchains match CI (45-47), but CI builds in Ubuntu images.
- It names a specific bot account and token variable (78-79).
- The root file it describes, with build, test and PR rules, is not the one that was written.

**Direction:** Move its useful commands into the root file, then retire it.

### 10. Current rules, targets and placeholders are mixed

**Verified**
- The skills carry about 18 "Not built", "Partly built" or "Not decided" lines. Six are in `host-and-broker.md`.
- `packages/AGENTS.md:43` and `:62` are "*To be filled in.*"
- That file also mixes internal and third-party audiences.

**Judgment:** The labels are honest and useful, but these lines will go stale fastest.

**Direction:** Keep gaps that change what an agent does today. Move the rest to the status page and delete the placeholders.

## What to keep

- **The skill structure:** short main files, one-level references, and "When / Read" tables.
- **"Done when" checks** and reports marked passed, failed or not run.
- **"Not built" labels** and the "Ask first" list.
- **`events.md` and `service-memory.md`:** specific, bounded and checkable. The 56-event and 2,048-byte limits match the code.
- **The "Copy from" idea,** including its warnings about older patterns.
- **The symlinks,** which give Claude Code and Codex one source.
- **`tools/client-state/README.md`,** which links back to its skill. The rest of the set should do the same.

## Documents

| Document | Purpose | Loads | Lines / tokens | Main issue |
|---|---|---|---|---|
| `AGENTS.md` | Repo-wide rules | Always | 27 / 481 | No routing or commands |
| `packages/AGENTS.md` | Design principles | By directory; Codex only if started there | 62 / 937 | Drifted copy |
| `psibase-app/SKILL.md` | App workflow | Skill trigger | 129 / 1,438 | Examples fail the audit |
| `account-names.md` | Showing accounts | On demand | 28 / 367 | Omits the existing API |
| `asking-another-app.md` | Cross-app requests | On demand | 92 / 1,937 | Overlaps `permissions.md` |
| `service-memory.md` | Memory target | On demand | 23 / 350 | None significant |
| `wallet-links.md` | Wallet links | On demand | 19 / 363 | Partly unbuilt |
| `psibase-client-state/SKILL.md` | State and queries | Skill trigger, or via `psibase-app` | 100 / 1,913 | No outside links |
| `events.md` | Event design | On demand | 51 / 1,099 | None significant |
| `host-and-broker.md` | Host internals | On demand | 29 / 620 | Contradicts plugin checks |
| `live-queries.md` | Live queries | On demand | 47 / 705 | Omits the build guide |
| `.claude/skills/*` | Symlinks | Claude Code, Cursor | 2 links | None |
| `agents-enabling.md` | Proposal | Never automatically | 134 / 1,709 | Stale; nothing links to it |

## Open items

1. **Which files count as customer-facing code?**
   - **Doc to update:** `AGENTS.md`, "Code comments" section.
   - **Issue:** The rule allows comments only in "WIT files in the legacy system or their equivalents in the current system". New plugins don't use WIT, so it's unclear which of their files count as customer-facing.
   - **Decision needed:** How to define customer-facing code for the new plugin system.

### Main-only or unmerged work

Questions about work that is only on `main`, or not yet merged into `bytemaster/head`, go here.
Treat open pull requests by James (`James-Mart`) for `bytemaster/head`, including ones stacked on them, as already merged.

2. **Should plugin storage live on the server?** Open. What is or isn't on `bytemaster/head` does not decide this.
   - **Doc to update:** `packages/AGENTS.md`, `host:db` storage rule, which marks it open.
   - **Issue:** [#2134](https://github.com/gofractally/psibase/pull/2134) did this on `main` only. James has no open pull request bringing it to `bytemaster/head`; `work.md:43` lists it as open work.
   - **Decision needed:** Whether and when to bring server-side storage to `bytemaster/head`.
3. **Should Wasm components use WIT files and composition?** Open. `bytemaster/head` currently uses neither for client plugins. That was a unilateral decision, is not final, and may be questioned later.
   - **Doc to update:** `client-plugins/modules.md:22`, which says client plugins need no separate WIT declarations. The answer also affects open item 1 and the WIT rules in `packages/AGENTS.md`.
   - **Issue:** Guidance written for `bytemaster/head` can make this look settled.
   - **Decision needed:** Whether to keep plugins without WIT and composition, or bring them back.

Treated as merged:

- [#2619](https://github.com/gofractally/psibase/pull/2619), James's port of #2455: token lifetime, cookie expiry and disconnect. It leaves out "direct login never mints", so `packages/AGENTS.md` no longer says that.
- [#2627](https://github.com/gofractally/psibase/pull/2627) and [#2629](https://github.com/gofractally/psibase/pull/2629) (draft), stacked on #2619: account import and login through the auth services.

### Paused for team discussion

4. **Do we still need a checked-in status page, and should a Git hook help keep it current?** Paused Dec 23, 2026. Nothing gets built until the team has discussed it.
   - **Docs to update:** `client-plugins/status.md`, the "Client plugin status" rule in the root `AGENTS.md`, and "Ownership of implementation status" in `client-plugins/work.md`. This also covers open decision 5.
   - **Issue:** The page goes stale when code changes without it. A hook would remind people to update it, but the hook is only worth building if the page stays.
   - **Decide first: does the page stay?** Agents can read the code and tests, so they may be able to work out the status when someone asks.
     - **Keep it checked in:** People and agents can read it at once, and changes to it get reviewed. It has to be kept current by hand.
     - **Work it out on demand:** Nothing goes stale. Each answer costs time and tokens, and two runs may disagree. Code shows what exists, but not always what is intended, or what is left out on purpose.
     - **Generate it in CI:** There is always a fresh page to read. It adds load to CI, which is already over capacity.
   - **If the page stays, the proposed hook:**
     - **When it runs:** Before a push, on the developer's machine rather than in CI, and only in an interactive terminal.
     - **What it does:** If watched code changed and its status rows didn't, it asks: "Has the status in `<status file>` been updated to match the changes in `<changed paths>`?"
     - **How it matches code to status:** A checked-in config file maps source paths to status rows. The match is deterministic and uses no LLM.
   - **Still to decide for the hook:**
     - **Agents:** Pushes without an interactive terminal, which includes many agent pushes, would never see the prompt. Is the `AGENTS.md` rule enough for them?
     - **Skipping:** Is answering the prompt enough, or should there also be a reason line in a commit message or an environment variable? Git's own `--no-verify` always skips the hook.
     - **Scope:** Which paths the map covers beyond the shared runtime, broker and hosts, and who keeps the map current.
     - **Comparison:** Which branch to compare a push against, and what to do when that can't be determined.
     - **Setup:** Git doesn't turn on a repository's hooks when it is cloned, so each developer would have to opt in.
   - **Decision needed:** Whether to keep the page, generate it, or drop it. If it stays, whether to build the hook.

### Core C++ and Rust work

5. **Is the Rust node ready to become canonical?** Open. As of Dec 23, 2026, the C++ node is treated as canonical until this is reconsidered.
   - **Docs to update:** Pages that defer to the Rust node or put it first: `doc/consensus/host-api.md:4`, `doc/consensus/header-v2.md:21-23`, `doc/node-files/health-ring.md:4` and `rust/node/psinode-native/INDEX-THREADS.md:1035-1037`.
   - **Issue:** Daniel's Dec 3 plan, [#2389](https://github.com/gofractally/psibase/issues/2389), lists twelve gaps that must close before Rust is canonical:
     - Linux support
     - UI and history events
     - Usage metering
     - Mounts and file serving
     - TLS
     - Hardware keys
     - Config through `x-admin`
     - Log stream
     - Consensus simulation and fuzzers
     - Python cluster tests
     - Sanitizers over `unsafe` code
     - The psitri pin, sub-transactions and typed values
   - **To investigate:** Which of the twelve are closed. Code now exists for at least parts of TLS, the log stream and config through `x-admin`, but it was only read, not run, and some Rust node notes still list these as missing. The plan also has six "should close" gaps, including a long mixed-network run, a large real chain and power loss.
   - **Decision needed:** Whether and when Rust becomes canonical, and what has to be true first.
   - **Question for Michael:** When the investigation concludes, should the outcome live in the core `AGENTS.md` (open item 6), or elsewhere, such as `doc/consensus/`?
6. **Where should guidance for core C++ and Rust work live?** Open. A placeholder `AGENTS.md` for this work is wanted, somewhere agents will load it when they edit core code. It has not been created, because its location is undecided. This also covers open decision 7.
   - **Doc to update:** The new `AGENTS.md`, and the "Consensus twins" rule in the root `AGENTS.md` if any of it moves.
   - **What goes in it:** Whatever combination makes sense of the existing rule that C++ and Rust consensus changes land together (`doc/consensus/paths.txt`) and future core guidance.
   - **Issue:** Core code is spread over `libraries/`, `programs/` and `rust/`, and only the root contains all of it. A nested file in one of those directories would not load for work in the others.
   - **Decision needed:** Where the file goes, and which rules move into it.

## Open decisions

1. ~~**Where do design rules live?**~~ **Decided Dec 23, 2026:** The eight shared principles live only in the client plugins spec. `packages/AGENTS.md` links to them and keeps only the four front-end infrastructure rules.
2. ~~**Which branch do the rules describe?**~~ **Decided Dec 23, 2026:** All guidance describes `bytemaster/head`, the line this branch is based on, not `main`. Open pull requests by James for that branch count as merged.
3. **Who should check callers, the plugin or the broker?** **Open design question:** There is no final decision on whether the checks still move to the broker, or when. For now, the plugin checks (`psibase-client-state/references/plugin-interface.md`).
4. ~~**How strict is the comment rule meant to be?**~~ **Decided Dec 23, 2026:** No comments on internal code, only on customer-facing code. The only exceptions are safety notes and notes that keep mirrored code in sync.
5. **Who keeps `status.md` current?** `work.md:55` already asks this.
6. **Is third-party guidance in scope?** If so, it needs its own document.
7. **Should core work get its own skill or nested files?** I recommend at least one for consensus code.

## What I could not verify

- **Actual agent behavior.** Loading is based on vendor documentation, not test sessions. I also could not confirm whether Cursor lists the symlinked skills twice.
- **The build, tests and audit.** I ran none of them; audit results come from the checked-in lists.
- **Whether the PRs support the comment and naming rules.** I checked the cited PRs' status, not their review threads.
- **Every "Not built" claim.** I checked the ones cited here, not all of them.
- **The full spec.** I read the overview, status, model, pages, permissions, hosts, queries and open-work pages, but only parts of the others.
