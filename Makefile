# TesseraStudio commands. `make` alone lists them.
CARGO ?= $(shell command -v cargo || echo $(HOME)/.cargo/bin/cargo)
export PATH := $(HOME)/.cargo/bin:$(PATH)

# MODEL=path/to/model.mpd  MODE=viewer|edit|notice  ARGS="--lang en --perf"
MODEL ?=
MODE ?= viewer
ARGS ?=
PORT ?= 8000
# report: where the HTML problem report goes (default tessera-shots/<model>-report.html)
OUT ?= tessera-shots/$(basename $(notdir $(MODEL)))-report.html
LDRAW ?= $(HOME)/Library/Application Support/Tessera/ldraw

STUDIO = $(CARGO) run --release -p tessera-studio --
FILE = $(if $(MODEL),"$(MODEL)")

.DEFAULT_GOAL := help
.PHONY: help run dev view edit notice part cli-help build tools web web-npm serve-web sky app install dmg \
        report test check targets check-wasm check-windows check-linux clean clean-web

help: ## List the commands
	@if [ -t 1 ] && [ -z "$$NO_COLOR" ]; then \
	  b=$$(printf '\033[1m'); c=$$(printf '\033[36m'); y=$$(printf '\033[33m'); d=$$(printf '\033[2m'); r=$$(printf '\033[0m'); \
	fi; \
	printf '\n%sTesseraStudio%s  %smake <command> [VARIABLE=value]%s\n' "$$b" "$$r" "$$d" "$$r"; \
	awk -v b="$$b" -v c="$$c" -v y="$$y" -v r="$$r" -F':.*## ' \
	  '/^##@/{printf "\n%s%s%s%s\n", b, y, substr($$0,5), r} /^[a-z-]+:.*## /{printf "  %s%-15s%s %s\n", c, $$1, r, $$2}' $(firstword $(MAKEFILE_LIST)); \
	printf '\n%s%sVariables%s\n' "$$b" "$$y" "$$r"; \
	printf "  $$c%-15s$$r %s\n" MODEL "file to open" MODE "viewer, edit or notice ($(MODE))" \
	  ARGS 'more options, e.g. "--lang en --perf"' PORT "of serve-web ($(PORT))" SIZE "width of the sky made by sky" OUT "file written by report"; \
	printf '\n%sExample%s  make run MODEL=car.mpd MODE=edit\n\n' "$$d" "$$r"

##@ Run
run: ## The studio window (MODEL, MODE, ARGS)
	$(STUDIO) studio $(FILE) --mode $(MODE) $(ARGS)

dev: ## Same, debug build (quicker to compile)
	$(CARGO) run -p tessera-studio -- studio $(FILE) --mode $(MODE) $(ARGS)

view: ## Viewer on MODEL
	$(STUDIO) view $(FILE) $(ARGS)

edit: ## Model editor (MODEL, or a new model)
	$(STUDIO) edit $(FILE) $(ARGS)

notice: ## Building instructions of MODEL
	$(STUDIO) studio $(FILE) --mode notice $(ARGS)

part: ## Part editor (MODEL=part.dat, or a new part)
	$(STUDIO) part $(FILE) $(ARGS)

cli-help: ## Command line help
	@$(STUDIO) --help

report: ## HTML problem report of MODEL with pictures (OUT, ARGS="--looks color,bfc,facets --thumbs 8 --min warning")
	@test -n "$(MODEL)" || { echo "report: give MODEL=path/to/model"; exit 2; }
	@# a model typed with "\ " inside quotes keeps its backslashes: they are dropped here
	@m=$$(printf '%s' "$(MODEL)" | sed 's/\\ / /g'); \
	out=$$(printf '%s' "$(OUT)" | sed 's/\\ / /g'); \
	mkdir -p "$$(dirname "$$out")"; \
	$(STUDIO) check "$$m" "$$out" --format html --fail-on never $(ARGS) || exit $$?; \
	if [ "$$(uname)" = Darwin ]; then open "$$out"; fi

##@ Build
build: ## Release build of the studio and its tools
	$(CARGO) build --release -p tessera-studio

tools: ## Check of the installation (tessera-tools doctor)
	$(CARGO) run --release -p tessera-studio --bin tessera-tools -- doctor $(ARGS)

web: ## Web pages of the studio into web/dist
	LDRAWDIR="$(LDRAW)" web/build.sh

web-npm: ## The npm package @tessera/studio (web/npm-out, tarball in web/); no LDraw library needed
	web/pack-npm.sh

serve-web: ## Serve web/dist on http://127.0.0.1:PORT/ (after `make web`)
	$(CARGO) run --release -q --manifest-path ../tessera-engine/Cargo.toml -p tessera-serve -- web/dist --port $(PORT)

sky: ## Regenerate the sky of the web demo (SIZE=width, default 1024)
	python3 scripts/make_env_hdr.py web/src/assets/models/env.hdr $(or $(SIZE),1024)

app: ## macOS: target/Tessera.app
	scripts/bundle-macos.sh

install: ## macOS: build the app and copy it to /Applications
	scripts/bundle-macos.sh --install

dmg: ## macOS: disk image (SIGN_IDENTITY and NOTARY_PROFILE to sign and notarise)
	scripts/package-macos.sh

##@ Check
test: ## Tests of this workspace
	$(CARGO) test --workspace

check: ## Core, engine and studio (needs the whole Tessera folder)
	../scripts/check-all.sh

targets: ## Install the Rust targets used by the checks
	rustup target add wasm32-unknown-unknown x86_64-pc-windows-msvc x86_64-unknown-linux-gnu

check-wasm: ## Type check for the browser
	$(CARGO) check -p tessera-studio --target wasm32-unknown-unknown

check-windows: ## Type check for Windows (no binary)
	$(CARGO) check --workspace --target x86_64-pc-windows-msvc

check-linux: ## Type check for Linux (no binary)
	$(CARGO) check --workspace --target x86_64-unknown-linux-gnu

clean: ## Remove all build outputs (target/ is large: a full rebuild follows)
	$(CARGO) clean
	rm -rf web/dist

clean-web: ## Remove only web/dist
	rm -rf web/dist
