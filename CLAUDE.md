# Project: unitlang

Part of a 21-project cloud portfolio. Follow docs/STANDARDS.md in full;
the rules below are the short version.

## Standards
- Python 3.12 + type hints, ruff, mypy, pytest. TypeScript strict, ESLint, Vitest.
- Infrastructure as Terraform in infra/. Tag every resource project=unitlang.
- No secrets in code; keep .env.example current.
- Every feature has tests. Keep CI green. Conventional Commits, one logical change each.
- Docs as you go: docs/architecture.md and docs/decisions/.

## Workflow
- Milestones; commit after each with tests passing.
- Never create cloud resources or spend money without asking. Always provide teardown.
- Heavy commands go through tools/safe-run.sh.
- Leave README "What I learned" as headings only.
