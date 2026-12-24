![Tessera Studio](docs/banner.jpg)

# tessera-studio

**TesseraStudio**, the editor of the Tessera suite: one egui program that runs as a desktop application and in a web page.

- **View** a brick model step by step, in a setting, with shooting cameras and a timeline.
- **Build** a model part by part, with studs that snap, a stock to build from and a quality check.
- **Edit** a part line by line.
- **Print** building instructions as PDF or PNG pages.
- **Drive** it from an assistant through its MCP server (desktop).

The standalone viewer, with a JavaScript API and no interface, is not here: it is `tessera-web`, in `tessera-engine`.

## Quick start

The three repositories (`tessera-core`, `tessera-engine`, `tessera-studio`) sit side by side. From `tessera-studio/`:

```sh
make run                                       # an empty model editor
make run MODEL=car.mpd                         # the Viewer on a model
make run MODEL=car.mpd MODE=edit               # or MODE=notice for the building instructions
make part MODEL=brick.dat                      # the part editor (no MODEL: a new part)
```

The same without `make`:

```sh
cargo run --release -p tessera-studio                                        # an empty model editor
cargo run --release -p tessera-studio -- studio car.mpd --mode viewer|edit|notice
cargo run --release -p tessera-studio -- part brick.dat
```

`studio` options: `--stage <preset|file>`, `--scene <file>`, `--split`, `--ldraw <dir>`, `--lang fr|en`, `--perf`. A `.dat` only opens the part editor.

The other commands work without a window and write files: `shot` (pictures), `gallery`, `export`, `bom` (parts list), `check` (quality report), `diff`, `notice` (instruction pages), `archive`, `thumbnail`, `index`, `setup`. `make cli-help` lists them and `tessera-studio <command> --help` gives the options of one.

Without an LDraw library, a setup window opens first and downloads one or lets you choose a folder. It is looked for, in order, in `--ldraw`, `$LDRAWDIR`, the preferences, the application's data folder, then an `ldraw/` folder next to the program.

In the browser: `make web`, then `make serve-web`, and open `http://127.0.0.1:8000/studio.html?model=/assets/models/42110_Range_Roger_Defender.tsra&mode=viewer` (see [Web](docs/WEB.md)).

## Make targets

| Target | What it does |
|---|---|
| `run`, `dev` | The studio window on `MODEL` (`dev` is the debug build, quicker to compile) |
| `view`, `edit`, `notice`, `part` | The same, in one mode (`part`: the part editor on a `.dat`, or a new part) |
| `report` | HTML problem report of `MODEL`, with pictures (`OUT`) |
| `cli-help` | Help of the command line |
| `build`, `tools` | Release build; check of the installation (`tessera-tools doctor`) |
| `web`, `serve-web` | Web pages into `web/dist`; serve them on `http://127.0.0.1:PORT/` |
| `web-npm` | The npm package `@tessera/studio` (wasm and starter), no LDraw library needed |
| `sky` | Regenerate the sky of the web demo, `web/src/assets/models/env.hdr` (`SIZE` = width, default 1024) |
| `app`, `install`, `dmg` | macOS: `target/Tessera.app`; copy it to `/Applications`; disk image (`SIGN_IDENTITY`, `NOTARY_PROFILE` to sign and notarise) |
| `test` | Tests of this workspace |
| `check` | Core, engine and studio together: native tests, wasm, Windows and Linux (needs the whole Tessera folder; it runs `../scripts/check-all.sh`) |
| `targets`, `check-wasm`, `check-windows`, `check-linux` | Install the Rust targets; type-check one platform |
| `clean`, `clean-web` | Remove all build outputs (`target/` is large); remove only `web/dist` |

The to-do list (`TODO.md`) sits at the root of this folder.

## Documentation

The same pages are published, with the rest of the documentation, at <https://tessera-bricks.github.io/docs/developer/studio/>.

| Guide | Content |
|---|---|
| Modes, shortcuts | [On the site](https://tessera-bricks.github.io/docs/reference/raccourcis/) |
| [Desktop](docs/DESKTOP.md) | Building the macOS application (commands and options: [on the site](https://tessera-bricks.github.io/docs/reference/ligne-de-commande/)) |
| [Web](docs/WEB.md) | Building, serving, address parameters |
| Files | [On the site](https://tessera-bricks.github.io/docs/reference/fichiers/): what is read and written, and where |
| MCP | Documented for users at <https://tessera-bricks.github.io/docs/reference/mcp/> |
| [Architecture](docs/ARCHITECTURE.md) | Crates, modules, tests |

## Crates

| Crate | Role |
|---|---|
| [`tessera-studio-ui`](crates/tessera-studio-ui/README.md) | Reusable egui components and translations |
| [`tessera-studio`](crates/tessera-studio/README.md) | The modes, the binaries and the web library |
| `tessera-serve` (in `tessera-engine`) | Local static server to try the web pages; no dependency, not shipped |

## Place in the suite

```
tessera-core  ←  tessera-engine  ←  tessera-studio
```

## Development

```sh
make test          # cargo test --workspace
make check         # core, engine and studio: tests, wasm, Windows and Linux (needs the three repositories)
make targets       # once: install the Rust targets the checks use
cargo clippy --workspace --all-targets
```

## License

Copyright 2026 Tessera. Licensed under the [Apache License 2.0](LICENSE). Any redistribution, of all or part of the code, must keep the copyright and the [NOTICE](NOTICE) file.

## Trademarks

LEGO® is a trademark of the LEGO Group, which does not sponsor, authorise or endorse this project. LDraw™ is a trademark owned and licensed by the Jessiman Estate.
