# Writing guidance

How to write or restructure an `AGENTS.md`, a skill or a reference so that agents find it, load little and act correctly.

| When | Read |
|---|---|
| You state, move or repeat a rule | "Every rule has one home" in [SKILL.md](../SKILL.md#every-rule-has-one-home) |
| You doubt a rule below, or want to change how guidance is structured or loaded | [guidance-research.md](guidance-research.md), the evidence and its limits |
| Your subject depends on an unmade decision | The relevant specification's open questions, such as [client plugin open work](../../../../doc/src/specifications/app-architecture/client-plugins/work.md) |

## Where it goes

| Content | Home |
|---|---|
| A fact or rule every task needs | Root `AGENTS.md` |
| When to load a skill | The skill's `description`, plus one row in the root `AGENTS.md` table |
| What an agent needs every time it does one kind of task | That skill's `SKILL.md` |
| Detail only some of those tasks need | A file in that skill's `references/` |
| A design rule | The spec in `doc/src/specifications/`. Guidance links to it. |
| A front-end infrastructure rule | `packages/AGENTS.md` |

## Structure

- **Keep `SKILL.md` lean, not empty.** It holds the core model, hard rules, checks and points to ask about. Stay under 500 lines and 5,000 tokens; shorter is better.
- **Split by task.** Move a section to a reference when some of the skill's tasks don't need it. Keep a rule in `SKILL.md` if missing it would cause harm, because agents may not open the link.
- **Say when to read each reference.** Use a When/Read table near the top. Name the task that triggers it: "You add or change an event", not "More about events".
- **Link every reference from `SKILL.md`.** Never make an agent follow one reference to discover another.
- **Write the `description` for matching.** Say what the skill does and when to use it, in the words a task would use.
- **Give each skill one always-loaded line** in the root `AGENTS.md` table. State the condition. Don't write "You MUST invoke this skill", and don't add a separate rule file that repeats the line.

## Content

- **Write only what an agent would get wrong without it.** Cut general knowledge and exhaustive edge cases.
- **Describe `bytemaster/head`, not `main`.** Check each claim against its code. Count open pull requests by James (`James-Mart`) for that branch, including ones stacked on them, as merged.
- **Mark planned behavior** as *Not built*, and say what to do today.

## Open decisions

Never present an unmade decision as settled, even if the code or a plan already leans one way.

1. Say in the guidance that it is an open design question.
2. Tell agents what to do until it is decided: leave existing code that depends on it as it is.
3. Record the question in the relevant specification and link to it from the guidance. If it is already recorded, use the existing entry.

Example: "**Who checks callers, the plugin or the broker, is an open design question.** Until it is decided, leave the access checks already in the code as they are."

## Before you finish

- Every rule you touched is stated in full in one file only.
- Every link resolves, and every reference has a row in its skill's table.
- A new skill has a symlink in `.claude/skills/` and a row in the root `AGENTS.md` table.
- An agent that reads only `SKILL.md` would do nothing harmful.
