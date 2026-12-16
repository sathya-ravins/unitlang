SAFE := tools/safe-run.sh
RUST := PATH="/opt/homebrew/opt/rustup/bin:$$PATH"

.PHONY: lint test check

lint:
	$(RUST) cargo fmt --check
	$(RUST) cargo clippy --all-targets --locked -- -D warnings
	bash tools/style-check.sh

test:
	$(RUST) $(SAFE) cargo test --locked

check: lint test
	gitleaks detect --no-banner
	trivy fs --scanners vuln,misconfig,secret --severity HIGH,CRITICAL .
