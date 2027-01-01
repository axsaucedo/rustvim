.DEFAULT_GOAL := help
.PHONY: help all test-all quick setup dates build debug run look pictures test stress parity patterns record prove holdout lint count clean install start serve tests
COUNT ?= 800
SECONDS ?= 60
# python3 can be a script that looks for the real one on each call, so that is asked once, and only by a target that needs it.
PY ?= $(eval PY := $(shell python3 -c 'import sys; print(sys.executable)'))$(PY)
CHECK = $(PY) $(CURDIR)/check/check.py
CARGO := cargo --config build.jobs=2
# The checks ask the programs in target/, so nothing in the shell may have them built elsewhere.
override CARGO_TARGET_DIR := $(CURDIR)/target
export CARGO_TARGET_DIR
unexport CARGO_BUILD_TARGET

install: setup
start serve: run
tests: test

help: ## list the targets
	@grep -E '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) | awk -F ':.*## ' '{printf "  %-12s %s\n", $$1, $$2}'

setup: ## look for the tools that the other targets need
	@for t in cargo python3 git "$${NVIM:-/opt/homebrew/bin/nvim}"; do command -v $$t || { echo "missing: $$t"; exit 1; }; done

# Cargo goes by the date of a file, so one that was moved or copied here with an old date would not be built.
dates:
	@cd $(CURDIR) && for b in release/replay release/rustvim debug/replay; do [ ! -e target/$$b ] || \
	  find engine tui -name '*.rs' -newercm target/$$b ! -newer target/$$b -exec touch {} +; done

build: dates ## build the engine, its replay program and the terminal program
	@$(CARGO) build --release --quiet --bins --examples

run: build ## edit a file in the terminal program: FILE=...
	@$(CURDIR)/target/release/rustvim $(if $(FILE),'$(FILE)')

look: build ## open a copy of a sample file, to judge the look by
	@mkdir -p $(CURDIR)/tmp && cp $(CURDIR)/tui/sample.txt $(CURDIR)/tmp/look.txt && $(CURDIR)/target/release/rustvim $(CURDIR)/tmp/look.txt

pictures: build ## draw the terminal program into ./tmp/pictures, without a person
	@$(PY) $(CURDIR)/check/pictures.py

debug: dates
	@$(CARGO) build --quiet

quick: ## while you work, in seconds: only the checks of the files that differ from main, without Neovim, clippy, the documentation, the stress, and the holdout unless it differs
	@$(PY) $(CURDIR)/check/all.py quick

all: ## when a change is nearly done: lint, the checks and 3000 fresh cases against Neovim, side by side: JOBS=6
	@$(PY) $(CURDIR)/check/all.py

# In test-all is every check there is: all that make all plays, with make test, make lint, make holdout and 3000 cases of make parity,
# and what else is started by hand: make patterns, make prove, make stress for 60 s, the holdout's checks asked of Neovim, for
# the engine and for the screen, its emulator against Neovim, and its planted faults. What waits for a screen measures time, so it comes last, one after the other. Not in it, since
# they check nothing here: make record (writes the recorded answers), make pictures and docs/walkthrough/render.py (draw), make count,
# and .github/adrs/*/research (compared Vim with Neovim before there was an engine).
test-all: setup ## every check there is, needed before a merge or a release, about 20 minutes: JOBS=4 parts at once
	@$(PY) $(CURDIR)/check/all.py test-all

stress: debug ## random keys and huge counts on odd texts: SECONDS=60 SEED=...
	@SEED=$(SEED) $(PY) $(CURDIR)/check/stress.py $(SECONDS)

test: build debug ## replay the recorded answers, without Neovim, and a short stress
	@$(CHECK) test

parity: build ## fresh cases against live Neovim: COUNT=800 FAMILY=motion,insert ROW=dd SEED=... PHASE=2 SHRINK=40
	@$(CHECK) parity --count $(COUNT) $(if $(FAMILY),--family '$(FAMILY)') $(if $(ROW),--row '$(ROW)') $(if $(SEED),--seed '$(SEED)') $(if $(PHASE),--phase $(PHASE)) $(if $(SHRINK),--shrink $(SHRINK))

patterns: build ## fresh patterns with texts against live Neovim: COUNT=800 SEED=... SHRINK=40
	@$(CHECK) patterns --count $(COUNT) $(if $(SEED),--seed '$(SEED)') $(if $(SHRINK),--shrink $(SHRINK))

record: ## ask Neovim again for the recorded answers: ONLY=found
	@$(CHECK) record $(ONLY)

prove: ## check the checker: Neovim against itself, and planted faults: COUNT=2000 SEED=...
	@$(PY) $(CURDIR)/check/prove.py $(if $(filter file,$(origin COUNT)),2000,$(COUNT)) $(SEED)

EMBED := $(CURDIR)/target/embed
holdout: build ## more checks, written apart from the code: the engine, the terminal program, and an outside program that uses the engine
	@$(PY) $(CURDIR)/holdout/run.py --brief $(wildcard $(CURDIR)/holdout/*.json); engine=$$?; \
	  $(PY) $(CURDIR)/holdout/tui.py --brief; tui=$$?; \
	  perl -e 'alarm 300; exec @ARGV' $(CARGO) build --release --quiet --offline --manifest-path $(CURDIR)/holdout/embed/Cargo.toml --target-dir $(EMBED) && \
	  perl -e 'alarm 30; exec @ARGV' $(EMBED)/release/embed --brief && exit $$((engine + tui))

lint: build debug ## format, clippy, the documentation and its example, the outside program of the holdout, FORBIDDEN.md, and no escape codes in plain output
	@$(CARGO) fmt --check -- --color never
	@$(CARGO) clippy --quiet --all-targets -- -D warnings
	@RUSTDOCFLAGS='-D warnings' $(CARGO) doc --quiet --no-deps -p rustvim-engine
	@$(CARGO) test --quiet --doc -p rustvim-engine
	@$(CARGO) fmt --check --manifest-path $(CURDIR)/holdout/embed/Cargo.toml -- --color never
	@$(CARGO) clippy --quiet --offline --manifest-path $(CURDIR)/holdout/embed/Cargo.toml --target-dir $(EMBED) -- -D warnings
	@$(PY) $(CURDIR)/check/lint.py

clean: ## remove what was built, but not ./tmp, where your practice files are
	@cargo clean --quiet --manifest-path $(CURDIR)/Cargo.toml

count: ## commits by what they touch: product, checks, records
	@git -C $(CURDIR) log --no-merges --name-only --format=tformat:@ | awk '\
	  function add(g) { for (g in s) n[g]++; delete s } \
	  /^@/ { add(); next } !NF { next } \
	  /^(engine|tui)\// { s["product"]; next } /^(check|recorded|holdout|exceptions)\// { s["checks"]; next } { s["records"] } \
	  END { add(); printf "product %d\nchecks  %d\nrecords %d\n", n["product"], n["checks"], n["records"] }'
