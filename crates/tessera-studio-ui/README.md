# tessera-studio-ui

The reusable pieces of TesseraStudio: no application lives here.

| Modules | Content |
|---|---|
| `ui`, `theme`, `widgets` | The egui-wgpu layer, colours and common controls |
| `dock`, `rail`, `tree`, `view_menu`, `shell`, `toast` | Panels, tool rail, model tree, menus |
| `stage_panel`, `shots`, `compose_ui`, `assembly_panel` | Setting, shooting cameras, compositions, assembly |
| `timeline_ui` | The timeline |
| `gizmo`, `part_gizmo`, `light_gizmos`, `aim`, `pick` | Handles in the 3D view |
| `i18n` + `locales/` | French and English |
| `platform`, `config` | Files on the desktop and in the browser, preferences |
| `testkit` | A window-less screen for interface tests (feature `testkit`) |

See [Architecture](../../docs/ARCHITECTURE.md).
