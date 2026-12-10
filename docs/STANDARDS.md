# Engineering standards (all 21 projects)

These rules apply to every repo. They come from two places: what a strict senior
reviewer expects, and the checklist of signals people use to spot AI-generated work.
Most of those signals are just signs of low-effort engineering, so the fix is to do
the engineering properly, not to disguise anything.

What we do **not** do: backdate commits, invent metrics, fake contributors, or
hide AI use where a university or employer asks you to declare it. Interviewers
test understanding, and the playbook's learning prompts exist for that.

## Code

- Python 3.12, type hints, `ruff` (lint + format), `pytest`. TypeScript strict, ESLint, Vitest.
- Names come from the domain (`journey_delay_minutes`, not `data`, `result`, `processed_items`).
- Comments explain *why*, never *what*. No comment above `return x` saying "return x".
- No dead code: no unused helpers, "utils" files with one function, or speculative abstractions.
- Every import, package and API must exist and be pinned. Run it before committing.
- One style per repo, enforced by the formatter, so files don't read as if written by different people.
- Handle the errors that can really happen; don't wrap everything in broad `try/except`.
- Small, focused functions over long generic ones. Prefer the standard library.

## Commits and history

- Commit as the work happens: one logical change per commit, Conventional Commits
  (`feat:`, `fix:`, `test:`, `ci:`, `docs:`, `refactor:`).
- Write subjects about the change itself: `fix: retry S3 put on throttling`, not `Update files`.
- Work on branches and merge by pull request, even when working alone.
- Real timestamps only. A project built in one day shows one day of commits.

## Writing (READMEs, docs, ADRs)

Banned words and phrases in docs, comments and commit messages
(`scripts/style-check.sh` enforces this list):
delve, tapestry, testament, pivotal, seamless(ly), robust, leverage, multifaceted,
"in today's fast-paced", "it's important to note", "let's dive in", "navigate the
landscape", "not just X, it's Y", "in conclusion", "comprehensive solution",
"cutting-edge", "game-changer", "unlock the power".

- Short, plain sentences. State numbers and limits; skip adjectives.
- Bullet lists only for real lists. Bold sparingly. Few em dashes.
- Every metric in a README comes from a run that's recorded in `docs/results/`.
- Include what went wrong and what you'd change: real projects have rough edges.
- Leave **"What I learned"** as headings only. You write it in your own words.
- Citations and links must resolve. No invented references.

## Images and visual design

- Screenshots and GIFs in READMEs are real captures of the running app, never generated images.
- No AI-generated illustrations, logos, avatars or stock "hero" art. Diagrams are Mermaid or drawn from code.
- No default component-library look (stock shadcn theme, purple-blue gradients, glassy cards on every
  page). Each project follows the style in its spec, with its own type scale, colours and spacing tokens.
- Charts carry real data, direct labels and units; no decorative 3D or placeholder numbers.
- Every UI meets WCAG 2.2 AA (contrast, keyboard use, focus states, reduced motion).

## Tests and quality gates (CI blocks the merge)

- Unit tests for logic, integration tests against emulators, API contract tests.
- Coverage floor of 80% on core packages (not on glue code).
- Lint, type check, secret scan (gitleaks), dependency + image scan (trivy),
  SAST (Semgrep; CodeQL once repos are public), Terraform `fmt`/`validate`/`tflint`.
- Data projects: schema and quality checks on every pipeline run.
- ML projects: an evaluation gate (metric must not drop below the baseline in `eval/baseline.json`).

## Mac resource limits (keep browsing smooth)

- Heavy commands run through `scripts/safe-run.sh`, which uses `taskpolicy` (efficiency cores) + `nice`.
- Containers via Colima capped at 2 CPU / 4 GB RAM; stopped when not in use.
- `OMP_NUM_THREADS=2`, `MKL_NUM_THREADS=2`, `pytest -n 2` at most.
- Local ML training uses small samples; full training is a cloud job for later.
- One project built at a time. No dev servers left running.
