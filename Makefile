# opsmon — root Makefile
# All targets run from the repo root. No target assumes prior state.

SHELL        := /bin/bash
.DEFAULT_GOAL := help

RUST_DIR  := src-tauri
VERSION   := $(shell git describe --tags --always --dirty 2>/dev/null || echo "dev")

# ─── Help ──────────────────────────────────────────────────────────────────
.PHONY: help
help: ## Show this help
	@awk 'BEGIN {FS = ":.*##"; printf "\nUsage: make \033[36m<target>\033[0m\n\nTargets:\n"} \
		/^[a-zA-Z_-]+:.*?##/ { printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2 }' $(MAKEFILE_LIST)

# ─── Setup ─────────────────────────────────────────────────────────────────
.PHONY: setup
setup: ## Install all toolchain dependencies (Rust stable, Bun, Tauri CLI)
	@command -v rustup >/dev/null || (echo "Install rustup first: https://rustup.rs" && exit 1)
	@command -v bun    >/dev/null || (echo "Install Bun first: curl -fsSL https://bun.sh/install | bash" && exit 1)
	rustup toolchain install stable
	rustup component add clippy rustfmt
	cargo install tauri-cli@^2 --locked
	bun install --frozen-lockfile
	@echo ""
	@echo "✓ Toolchain ready. Next: configure ~/.config/opsmon/ and run 'make keychain'."

.PHONY: install
install: ## Install JS dependencies (run after pulling)
	bun install --frozen-lockfile

# ─── Keychain (macOS) ──────────────────────────────────────────────────────
.PHONY: keychain
keychain: ## Interactive: store all required secrets in the macOS keychain
	@echo "Enter secrets for opsmon keychain (values are hidden):"
	@read -s -p "  GitHub PAT (repo scope):        " v && security add-generic-password -U -s opsmon -a opsmon.github_pat        -w "$$v" && echo " ✓"
	@read -s -p "  ArgoCD API token:               " v && security add-generic-password -U -s opsmon -a opsmon.argocd_token      -w "$$v" && echo " ✓"
	@read -s -p "  Woodpecker API token:           " v && security add-generic-password -U -s opsmon -a opsmon.woodpecker_token   -w "$$v" && echo " ✓"
	@read -s -p "  Harbor robot account name:      " v && security add-generic-password -U -s opsmon -a opsmon.harbor_username    -w "$$v" && echo " ✓"
	@read -s -p "  Harbor robot account secret:    " v && security add-generic-password -U -s opsmon -a opsmon.harbor_password    -w "$$v" && echo " ✓"
	@echo ""
	@echo "✓ All secrets stored. Verify with 'make keychain-verify'."

.PHONY: keychain-verify
keychain-verify: ## Check which keychain secrets are present (does not print values)
	@for key in opsmon.github_pat opsmon.argocd_token opsmon.woodpecker_token opsmon.harbor_username opsmon.harbor_password; do \
		security find-generic-password -s opsmon -a $$key -w >/dev/null 2>&1 \
			&& echo "  ✓ $$key" \
			|| echo "  ✗ $$key  (missing)"; \
	done

# ─── Config ────────────────────────────────────────────────────────────────
.PHONY: config-init
config-init: ## Scaffold config directory and template files (does NOT overwrite)
	@mkdir -p ~/.config/opsmon
	@if [ ! -f ~/.config/opsmon/bootstrap.toml ]; then \
		printf 'github_repo = "yourorg/infra"\n' > ~/.config/opsmon/bootstrap.toml; \
		echo "  created ~/.config/opsmon/bootstrap.toml"; \
	else echo "  exists  ~/.config/opsmon/bootstrap.toml"; fi
	@if [ ! -f ~/.config/opsmon/config.toml ]; then \
		printf '[preferences]\nrefresh_interval_secs = 30\ndefault_namespace = "all"\nlog_tail_lines = 200\noptimization_tier_c_unlocked = false\n\nkubeconfig_path = "~/.kube/config"\nargocd_url      = ""\nwoodpecker_url  = ""\nharbor_url      = ""\ntraefik_api_url = ""\nprometheus_url  = ""\nloki_url        = ""\n' > ~/.config/opsmon/config.toml; \
		echo "  created ~/.config/opsmon/config.toml"; \
	else echo "  exists  ~/.config/opsmon/config.toml"; fi
	@echo ""
	@echo "Edit the files above, then run the app."

# ─── Dev ───────────────────────────────────────────────────────────────────
.PHONY: dev
dev: ## Run the full app in dev mode with hot reload (Vite + Tauri window)
	bun run tauri dev

.PHONY: dev-ui
dev-ui: ## Run only the Svelte frontend in a browser (no native window, fast iteration)
	bun run dev

# ─── Quality ───────────────────────────────────────────────────────────────
.PHONY: check
check: ## Type-check Svelte + Rust (no build output)
	bun run check
	cargo check --manifest-path $(RUST_DIR)/Cargo.toml

.PHONY: lint
lint: ## clippy (warnings-as-errors) + svelte-check
	cargo clippy --manifest-path $(RUST_DIR)/Cargo.toml -- -D warnings
	bun run check

.PHONY: fmt
fmt: ## Format all Rust source with rustfmt
	cargo fmt --manifest-path $(RUST_DIR)/Cargo.toml

.PHONY: fmt-check
fmt-check: ## Check formatting without writing (CI-safe)
	cargo fmt --manifest-path $(RUST_DIR)/Cargo.toml -- --check

# ─── Build ─────────────────────────────────────────────────────────────────
.PHONY: build
build: ## Release build for the host platform (.app / .dmg on macOS)
	bun run tauri build
	@echo "→ $(RUST_DIR)/target/release/bundle/"

.PHONY: dmg
dmg: ## Build macOS .dmg installer (requires macOS host)
	bun run tauri build --bundles dmg
	@echo "→ $(RUST_DIR)/target/release/bundle/dmg/"

# ─── Version ───────────────────────────────────────────────────────────────
.PHONY: version
version: ## Print the version that would be embedded in a build
	@echo $(VERSION)

.PHONY: tag
tag: ## Create and push a release tag (make tag VERSION=v0.2.0)
	@test -n "$(VERSION)" || (echo "VERSION required, e.g.: make tag VERSION=v0.2.0" && exit 1)
	git tag -s $(VERSION) -m "release $(VERSION)"
	git push origin $(VERSION)

# ─── Hygiene ───────────────────────────────────────────────────────────────
.PHONY: clean
clean: ## Remove build artifacts (Rust target + Vite dist)
	cargo clean --manifest-path $(RUST_DIR)/Cargo.toml
	rm -rf dist node_modules

.PHONY: clean-config
clean-config: ## Remove local opsmon config files (DANGER — does NOT touch keychain)
	@read -p "Remove ~/.config/opsmon/? [y/N] " ans && [ "$$ans" = "y" ] \
		&& rm -rf ~/.config/opsmon/ && echo "removed" || echo "aborted"
