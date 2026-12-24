# Desktop

User documentation (commands, options, the LDraw library, installing, Finder files) is on the site: <https://tessera-bricks.github.io/docs/reference/ligne-de-commande/>. This page keeps what concerns whoever builds the application.

```sh
cargo run --release -p tessera-studio -- <command> ...
```

## macOS application

`scripts/bundle-macos.sh` builds `target/Tessera.app` (add `--install` to put it in `/Applications` and register it). Inside it:

- an invisible **launcher** that receives documents from the Finder: a double-click on a `.tsra` composition, or on a `.mpd` / `.ldr` model,
  opens it in the studio (one window per file); the app on its own opens the empty model editor. `.tsra` is the type `app.tessera.archive`;
  the LDraw models are declared with a lower rank, so another LDraw program stays their default if you have one;
- the **studio**, an application of its own (`Contents/Resources/Studio/Tessera.app`): it has the Dock icon and the menu bar. It is a separate
  bundle because the launcher is a background application, and a program inside that bundle would have no Dock icon either;
- a **Quick Look extension** (`Contents/PlugIns/TesseraPreview.appex`): the space bar in the Finder shows a page for a `.tsra` and for a `.mpd`,
  without starting the program. The sources are in `scripts/macos/preview/`; `preview_cli` (see `preview_cli.m`) writes the same page to a file,
  to test it. The extension runs in a sandbox and cannot start the renderer, so the 3D picture of a model comes from a cache the program fills
  (`~/Library/Caches/Tessera/thumbnails`, see `thumbs.rs`).

The document icons are drawn by `scripts/macos/make_doc_icons.py` (Pillow). The bundle is signed for this machine only (ad hoc).
A `.tsra` made by `tessera-studio archive` can take `--thumbnail picture.png`.
