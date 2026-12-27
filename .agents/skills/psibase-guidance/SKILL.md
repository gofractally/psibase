---
name: psibase-guidance
description: Maintain the psibase repository's agent guidance. Use when editing AGENTS.md, a skill or its references, or any other agent guidance, and when handling feedback on output an agent produced (code, comments, documentation or anything else) that might lead to a guidance change.
---

# Agent guidance

Read the references that apply:

| When | Read |
|---|---|
| You write or restructure an `AGENTS.md`, a skill or a reference | [writing-guidance.md](references/writing-guidance.md) |
| You question a structure rule, or change how guidance is loaded | [guidance-research.md](references/guidance-research.md) |

## Every rule has one home

Each rule, definition, process, or skill is stated in full in exactly one file. Every other mention is a pointer to that file and section, not a restatement. A pointer may carry one short line saying what the rule is about, so the reader can decide whether to follow it, but never the rule's test, its examples, or its exceptions.

When a rule changes, change it in its home. Do not add a sentence to each place that mentions it; otherwise the same idea ends up in several files with several wordings, and an edit to one leaves the others wrong.

When you find the same idea stated in more than one place, pick its home, make that statement complete, and reduce the others to pointers. Do this as part of whatever edit brought you there, not as a separate cleanup.

Historical records are not restatements. Keep their wording as written.

## Root cause analysis before guidance updates

When dealing with output an agent produced — code, comments, documentation, or anything a human is giving feedback on — investigate to the best of your ability to find the root cause of the symptom before changing any skill, guidance, or `AGENTS.md` file.

Updates to skills, guidance, or `AGENTS.md` files may only be made in light of that investigation. Do not make off-the-cuff edits to these files without root-cause analysis.
