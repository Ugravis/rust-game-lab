# Project Guidelines

## Project Rules

- **Performance is rule #1.** Every feature is designed for a MINIMUM stable 60 fps on desktop. 
- Approche, code et choix professionnels. 
- Adopte un regard critique par rapport à mes instructions. 
- Le projet doit être écrit de manière à ce que chaque partie puisse être réutilisable. 

### Réponses de l'Agent
- Quand tu parles de modifications ou d'éléments concrets du code, privilégie ou ajoute des noms techniques exacts entre backticks afin que je puise ensuite les retrouver facilement dans le code si j'en ai l'utilité.

## Interaction & Git

- Language: French for discussion, English for code/docs/commits.
- Git: Gitflow, Conventional Commits (no AI/Claude mentions). User validates PRs.
- PRs are merged with merge commits (no squash): keep each branch commit meaningful.

## File Inspection & Token Guardrails

- Source code: Max 150 lines per read. If > 150 lines, locate targets via `grep -n` and inspect using `offset`/`limit`.
- Configs/Locks/Data: NEVER read full lockfiles, logs, GeoJSON, GPX, or Docker files. Use `jq`, `yq`, `grep`, `head`, `tail`.
- Tests: Run targeted files only (never full suite). Silence linters (`--quiet`).

## Output Rules

- Output changed lines only (minimal diff style).
- No unrequested architectural overhauls or passive code echoes.

## Task Delegation

Spawn subagents to isolate context, parallelize independent work, or offload bulk mechanical tasks. Don't spawn when the parent needs the reasoning, when synthesis requires holding things together, or when spawn overhead dominates.

Pick the cheapest model that can do the subtask well:

- Haiku: bulk mechanical work, no judgment
- Sonnet: scoped research, code exploration, in-scope synthesis
- Opus: subtasks needing real planning or tradeoffs

If a subagent realizes it needs a higher tier than itself, return to the parent.

Parent owns final output and cross-spawn synthesis. User instructions override.