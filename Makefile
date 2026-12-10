SAFE := tools/safe-run.sh

.PHONY: setup lint test check up down

setup:
	uv sync --all-extras
	pre-commit install

lint:
	uv run ruff check . && uv run ruff format --check . && uv run mypy src

test:
	$(SAFE) uv run pytest -n 2

check: lint test
	gitleaks detect --no-banner
	trivy fs --scanners vuln,misconfig,secret --severity HIGH,CRITICAL .

up:
	tools/containers.sh up && docker compose up -d

down:
	docker compose down
