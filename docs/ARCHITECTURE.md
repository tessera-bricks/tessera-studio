# Architecture

```
tessera-studio      modes, windows, command line, MCP server, web entry point
      │
tessera-studio-ui   panels, gizmos, timeline, dock, translations, platform layer
      │
tessera-engine      scene, animation, rendering
      │
tessera-core        LDraw
```

Nothing below `tessera-studio-ui` depends on egui or winit.

## Modes

Each mode is a type that implements `host::Mode` (draw a frame, handle window events, answer MCP calls). The host owns the window and the GPU and switches between modes. They share the model through `project::Project`.

Panels do not change the model while they draw: they return **actions**, which the mode carries out. This is what lets the panels be tested without a window.

| Path | Content |
|---|---|
| `workspace/` | The model being built: selection, collisions, magnets, commands (no interface) |
| `modes/view` | Viewer |
| `modes/edit` | Model editor: `layout` and `panels` draw, `apply` acts, `files`, `stock`, `checks`, `window` |
| `modes/part` | Part editor |
| `modes/notice` | Building instructions |
| `studio.rs`, `host.rs` | The unified window |
| `mcp.rs`, `mcp_access.rs` | MCP server and the folders it may use |

## Web and desktop

The same code builds for both. Differences go through `platform.rs` (files, downloads) or a `cfg(target_arch = "wasm32")` block. `web.rs` and `web_studio.rs` are the browser's entry points.

## Translations

`crates/tessera-studio-ui/locales/fr.txt` and `en.txt` hold the same keys. A new string needs both.

## Tests

`cargo test --workspace` needs no window. Interface tests use `tessera_studio_ui::testkit::Screen` (feature `testkit`), which draws egui frames, finds what is written on them and clicks it:

```rust,ignore
let mut screen = Screen::new(340.0, 800.0);
screen.show(|ui| stage_panel::show(&mut stage, ui));
screen.click(&t("stage.tab_render"), |ui| stage_panel::show(&mut stage, ui));
assert!(!stage.changed);
```

Some tests read the real library and are skipped without it; `TESSERA_REQUIRE_LDRAW=1` makes that a failure.
