# Every rule has one home

Each rule, definition, process, or skill is stated in full in exactly one file. Every other mention is a pointer to that file and section, not a restatement. A pointer may carry one short line saying what the rule is about, so the reader can decide whether to follow it, but never the rule's test, its examples, or its exceptions.

When a rule changes, change it in its home. Do not add a sentence to each place that mentions it; that is how the same idea came to live in six files with six wordings, and how edits to one left the others wrong.

When you find the same idea stated in more than one place, pick its home, make that statement complete, and reduce the others to pointers. Do this as part of whatever edit brought you there, not as a separate cleanup.

Historical records are not restatements. Decision logs (`pipeline/02-under-development.md`) keep their wording as written. Anything in an `archived/` folder is old material: do not read it as an input, do not edit it, and do not point live docs at it.

# Root cause analysis before guidance updates

When dealing with output an agent produced — code, comments, documentation, or anything a human is giving feedback on — investigate to the best of your ability to find the root cause of the symptom before changing any skill, guidance, or `AGENTS.md` file.

Updates to skills, guidance, or `AGENTS.md` files may only be made in light of that investigation. Do not make off-the-cuff edits to these files without root-cause analysis.

# Code comments

Comments may only be added to developer-facing code — that is, WIT files in the legacy system or their equivalents in the current system.

Never add a comment to code that a third-party developer would not see.

Comments state current behavior concisely — no implementation coupling, no what-it-isn't comments, no prompt residue, and no details that will rot. (PRs #2004, #2008, #2085, #2130, and #2237, James.)

# Name by intent and abstract only when it adds meaning

Name functions for what they do, not how, and don't extract helpers just to cut lines. (PR #2130, resource providers, James.)
