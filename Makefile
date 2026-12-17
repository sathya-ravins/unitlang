SAFE := tools/safe-run.sh
RUST := PATH="/opt/homebrew/opt/rustup/bin:$$PATH"

.PHONY: lint test check wasm

lint:
	$(RUST) cargo fmt --check
	$(RUST) cargo clippy --all-targets --locked -- -D warnings
	bash tools/style-check.sh

test:
	$(RUST) $(SAFE) cargo test --locked

check: lint test
	gitleaks detect --no-banner
	trivy fs --scanners vuln,misconfig,secret --severity HIGH,CRITICAL .

# JavaScript bindings for the playground. The wasm-bindgen CLI must match the
# crate's pinned version (brew install wasm-bindgen).
wasm:
	$(RUST) $(SAFE) cargo build -p unitlang-wasm --release --target wasm32-unknown-unknown --locked
	wasm-bindgen --target web --out-dir web/pkg target/wasm32-unknown-unknown/release/unitlang_wasm.wasm
