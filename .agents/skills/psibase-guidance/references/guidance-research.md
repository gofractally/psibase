# Research behind the guidance rules

Evidence for [writing-guidance.md](writing-guidance.md), checked in December 2026. Tools change quickly, so check a source again before relying on its details.

## Skill design

**Conclusion:** use a short main file with the core rules, and one level of links that say when to read them.

| Finding | Source |
|---|---|
| `SKILL.md` is an overview that points to detail. Keep it under 500 lines and link references directly from it, because agents may only partly read nested ones. | [Anthropic](https://platform.claude.com/docs/en/agents-and-tools/agent-skills/best-practices) |
| Keep only what every run needs, under 500 lines and 5,000 tokens. Say when to load each file. Moderate detail beats exhaustive coverage. | [Agent Skills guidance](https://agentskills.io/skill-creation/best-practices) |
| One level of links is enough. A second never helped and sometimes sharply reduced accuracy. The test was question answering over books, not coding. | [He et al.](https://arxiv.org/html/2607.17598v1) |
| Compact and detailed skills raised pass rates by 17.1 and 18.8 points. Comprehensive ones lowered them by 2.9, in a much smaller sample. | [SkillsBench](https://arxiv.org/html/2602.12670v2) |

**Tradeoff:** agents can miss anything behind a link, but putting everything in one file also hurts. Keep rules that prevent harm in the main file.

## One always-loaded line per skill

**Conclusion:** a well-supported technique, not an official standard. Neither Anthropic's nor the Agent Skills guidance reviewed here recommends it.

A skill's `description` is the smallest always-loaded pointer in tools that list descriptions. An extra line in `AGENTS.md` costs little and makes use more reliable.

[Vercel's tests](https://vercel.com/blog/agents-md-outperforms-skills-in-our-agent-evals) of one Next.js documentation skill:

| Setup | Skill used | Pass rate |
|---|---|---|
| No documentation | n/a | 53% |
| Skill installed | 44% of cases (never invoked in 56%) | 53% |
| Skill plus an instruction in `AGENTS.md` | Over 95% | 79% |
| Documentation index in `AGENTS.md`, no skill | n/a | 100% |

- **Wording matters.** "You MUST invoke the skill" did worse than exploring the project first, then using the skill.
- **Limits.** This is one company testing one framework. [Skill Roulette](https://arxiv.org/html/2611.23266v1), a broader study of when agents invoke skills, has published its plan but no results.

## What loads automatically

| Tool | At the start | On demand |
|---|---|---|
| [Claude Code](https://code.claude.com/docs/en/features-overview) | `CLAUDE.md`, or `AGENTS.md` if there is none; rules without `paths`; skill names and descriptions | Rules with `paths`, when a matching file is opened; skill bodies |
| [Cursor](https://cursor.com/docs/rules) | `AGENTS.md`; rules marked `alwaysApply` | Other rules, by file pattern, description or mention; skill bodies |
| [Codex CLI](https://developers.openai.com/codex/skills) | `AGENTS.md`; skill names and locations, without descriptions by default | Skill bodies |

So "rules are always loaded" is not true in general. Because Codex omits descriptions, the root `AGENTS.md` table is the pointer that works in all three.
