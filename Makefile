SAFE := tools/safe-run.sh
RUST := PATH="/opt/homebrew/opt/rustup/bin:$$PATH"

.PHONY: lint test coverage check wasm web-test web-e2e web-dev web-build

lint:
	$(RUST) cargo fmt --check
	$(RUST) cargo clippy --all-targets --locked -- -D warnings
	bash tools/style-check.sh

test:
	$(RUST) $(SAFE) cargo test --locked

# The binary's argument handling in main.rs is left out: it is glue, and the
# floor applies to the language crate's library code.
coverage:
	$(RUST) $(SAFE) cargo llvm-cov --locked -p unitlang --summary-only \
		--ignore-filename-regex 'src/main\.rs' --fail-under-lines 80

check: lint test
	gitleaks detect --no-banner
	trivy fs --scanners vuln,misconfig,secret --severity HIGH,CRITICAL .

# JavaScript bindings for the playground. The wasm-bindgen CLI must match the
# crate's pinned version (brew install wasm-bindgen).
wasm:
	$(RUST) $(SAFE) cargo build -p unitlang-wasm --release --target wasm32-unknown-unknown --locked
	wasm-bindgen --target web --out-dir web/pkg target/wasm32-unknown-unknown/release/unitlang_wasm.wasm

web/node_modules: web/package-lock.json
	cd web && npm ci --no-audit --no-fund
	touch $@

web-test: wasm web/node_modules
	cd web && npx eslint . --max-warnings 0 && npx tsc -p . && npx vitest run --coverage

# Chromium against the production build; needs `npx playwright install chromium` once.
web-e2e: wasm web/node_modules
	cd web && npx playwright test

web-dev: wasm web/node_modules
	cd web && npx vite

web-build: wasm web/node_modules
	cd web && npx vite build
