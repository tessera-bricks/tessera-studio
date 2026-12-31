//! tessera-studio-ui: the reusable building blocks of TesseraStudio: egui panels (scene, timeline,
//! rail), gizmos, the egui-wgpu layer, shot capture, translations, the performance overlay and
//! the desktop/browser platform layer. No application lives here: the viewer and the editors are
//! in `tessera-studio`.
// Interface code passes many values around.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

pub mod sysdialog;
pub mod banner;
pub mod welcome_art;
pub mod archive_ui;
pub mod assembly_panel;
pub mod model_panels;
pub mod my_stages;
pub mod problems;
pub mod compose_ui;
pub mod brandart;
pub mod branding;
pub mod config;
pub mod dock;
pub mod exchange_ui;
pub mod export_ui;
pub mod gizmo;
pub mod hints;
pub mod icons;
pub mod i18n;
pub mod aim;
pub mod light_gizmos;
pub mod placement_overlay;
pub mod live;
pub mod part_gizmo;
pub mod busy;
pub mod header;
pub mod applog;
pub mod logs_ui;
pub mod report;
pub mod perf;
pub mod pick;
pub mod platform;
#[cfg(target_arch = "wasm32")]
pub mod ground_worker;
pub mod performance;
pub mod popin;
pub mod window_frame;
pub mod properties_ui;
pub mod rail;
pub mod shell;
pub mod shortcuts_ui;
pub mod shots;
pub mod stage_panel;
#[cfg(any(test, feature = "testkit"))]
pub mod testkit;
pub mod splash;
pub mod part_picker;
pub mod start;
pub mod theme;
pub mod topbar;
pub mod tokens;
pub mod timeline_ui;
pub mod tutorial;
pub mod toast;
pub mod tree;
pub mod view_menu;
pub mod widgets;
pub mod mcp_ui;
pub mod number_field;
pub mod ui;
