SHELL := /bin/sh
CARGO := cargo
BIN := target/release/hamilton-grid
TSC ?= $(shell if [ -x web/node_modules/.bin/tsc ]; then printf '%s' web/node_modules/.bin/tsc; else command -v tsc 2>/dev/null || printf '%s' tsc; fi)
PYTHON := python3
DOT := dot

.PHONY: all bootstrap doctor build test demo bench acceptance verify docs release \
        cycle-test full-fill soak soak-24h neg-controls loc-audit clean web-test

all: build

bootstrap:
	@echo "Checking required toolchains..."
	@$(CARGO) --version
	@rustc --version
	@$(PYTHON) --version
	@node --version
	@test -x "$(TSC)" || (echo "TypeScript compiler tsc not found; install via npm install -g typescript" && exit 1)
	@command -v $(DOT) >/dev/null || (echo "Graphviz dot not found" && exit 1)
	@echo "Bootstrap checks complete."

doctor: build
	@$(BIN) doctor

build:
	@$(CARGO) build --workspace --release
	@if [ -d web/src ]; then "$(TSC)" -p web/tsconfig.json; fi

test: web-test
	@$(CARGO) test --workspace

web-test:
	@"$(TSC)" -p web/tsconfig.json
	@node --test web/tests/runtime-regressions.test.mjs

cycle-test: build
	@$(BIN) cycle-test --out evidence/cycle_test_report.json

full-fill: build
	@$(BIN) full-fill --width 1000 --height 1000 --seed 20261213 --out-dir evidence/full_fill

bench: build
	@$(BIN) bench --out evidence/bench_report.json

SOAK_DIR ?= evidence/soak_pilot
SOAK_24H_DIR ?= evidence/soak_24h

soak: build
	@$(BIN) soak --duration-secs 120 --out-dir "$(SOAK_DIR)"
	@$(BIN) soak-audit --dir "$(SOAK_DIR)"

soak-24h: build
	@$(BIN) soak --duration-secs 86400 --out-dir "$(SOAK_24H_DIR)"
	@$(BIN) soak-audit --dir "$(SOAK_24H_DIR)"

neg-controls: build
	@$(BIN) neg-controls --bundle evidence/acceptance_bundle --out evidence/neg_controls_report.json

acceptance: build
	@$(BIN) acceptance --out-dir evidence/acceptance_bundle

verify: build
	@$(BIN) verify --bundle evidence/acceptance_bundle --out evidence/verification_report.json

demo: build
	@echo "Starting Hamilton Grid interactive server on http://127.0.0.1:8787 ..."
	@$(BIN) serve --host 127.0.0.1 --port 8787 --web-dir web

docs:
	@$(PYTHON) scripts/render_diagrams.py
	@$(PYTHON) scripts/lint_docs.py

loc-audit:
	@$(PYTHON) scripts/loc_audit.py

release: verify docs neg-controls
	@echo "Release bundle verified and documentation checks passed."

clean:
	@$(CARGO) clean
	@rm -rf web/dist
