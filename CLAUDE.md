# CLAUDE.md

Guidance for Claude Code in this repository.

## What this is

`tessera-studio`: **TesseraStudio**, the full editor (egui UI), as a desktop application (winit) and on the web (wasm). Crates: `tessera-studio-ui` (reusable egui components, egui-wgpu layer, i18n and `locales/`, perf overlay, platform layer) and `tessera-studio` (the apps: viewer, model editor, part editor, gallery; desktop binary and wasm lib), plus `web/` (HTML/JS shell).

Dependency rule: `tessera-studio` → `tessera-engine` → `tessera-core`. Two web deliverables stay distinct: the viewer (in engine) and the studio web build (here).

## Commands

`make` alone lists the targets. Main ones: `run`, `dev`, `view`, `edit`, `notice`, `part`, `build`, `web`, `web-npm`, `serve-web`, `sky`, `app`, `install`, `dmg`, `test`, `check`, `clean-web`.

- Tests: `cargo test --workspace`. Everything (native tests, wasm, Windows/Linux checks, viewer guard): `make check`.
- Web: `web/build.sh` (sources in `web/src`: pages at the root, `assets/`, `js/`; output `web/dist`, wasm in `studio/pkg/`; `--no-ldraw` leaves the library out). The pages show the studio only: the viewer element has its own demo in `tessera-engine/web/demo`. npm package `@tessera/studio`: `web/pack-npm.sh` (sources in `web/npm/`).
- Interface strings: `locales/en.txt` and `fr.txt` must have the same keys; `cargo test -p tessera-studio-ui` checks it.
- Mockups: design in figcraft **before** coding any interface.
- Viewer recipe: the scripts that drive `<tessera-viewer>` moved to `tessera-engine/web/demo/js/scripts.js` (checked by `node --test web/test/*.test.mjs` in the engine). Note the point in `RECETTE_RELEASE.md`.
- Release: the workflow `.github/workflows/release.yml` (tag `vX.Y.Z` = workspace version = `web/npm/package.json`) builds the desktop files (dmg, Windows zip, Linux tar.gz), the web build and the npm package.
- Follow-up lives in `TODO.md` (tracked). Do not create `*_PLAN.md` or other progress files in the repository.

## Documentation

The `docs/*.md` files and the README of each crate are the **source** of the developer documentation published at <https://tessera-bricks.github.io/docs/developer/studio/>. Rust examples in them are compiled by `cargo test`: keep them working.

**When you add, change, rename or delete a file in `docs/` (or a crate README, or the README at the root), rebuild the published copy in the same work:**

1. From `../tessera-bricks.github.io/`: `make import-docs` (script `docs/tools/import-dev-docs.py`). A new page must first be added to the `PAGES` list of that script; a deleted one removed from it.
2. Check the site still builds: `cd docs && npm run build`.
3. Tell the user that the site repository has generated files to commit (`docs/src/content/docs/developer/` and `en/developer/`). Never edit those files by hand.

User-facing documentation (installation, shortcuts, files, command line, MCP) is written on the site itself, in `../tessera-bricks.github.io/docs/src/content/docs/`, not here.

Here, `docs/` keeps what concerns building the application (architecture, macOS bundle, web build, part checks).

## Git

Ask the user before every commit, even if an earlier one was approved; never commit on your own initiative. Commit messages are in English, in Conventional Commits format (`type(scope): description`: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`; `!` or a `BREAKING CHANGE:` footer for a breaking change). Imperative, lowercase, no final period, 72 characters at most; the body says why. Group related work: one readable change per commit, not one per step.

## Language

Everything in this repository (Markdown, comments, commit messages, `locales/en.txt`) is in **English**. Only `locales/fr.txt` holds French strings. Do not write the word LEGO in texts, say "brick" (except in trademark notices and when naming a third party's file format).
