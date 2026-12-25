//! Keyboard shortcuts and the clipboard in the browser (wasm only).
//!
//! `egui-winit` has no clipboard there and cannot tell a Mac from the rest: Cmd+A, C, V, X, Z did nothing (the Cmd key was not
//! "command"). This module tells egui the system, hands the text copied by the interface to the browser, and brings back
//! the text of the browser's clipboard when Cmd/Ctrl+V is pressed (winit stops the default action of every key, so the
//! page's own `paste` event never comes).

use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = "
const waiting = [];
export function user_agent() { return typeof navigator !== 'undefined' ? navigator.userAgent : ''; }
export function write_text(text) { try { navigator.clipboard.writeText(text).catch(() => {}); } catch (e) {} }
export function take_pastes() { return waiting.splice(0).join(''); }
if (typeof window !== 'undefined') window.addEventListener('keydown', (e) => {
  if ((e.metaKey || e.ctrlKey) && !e.altKey && (e.key === 'v' || e.key === 'V') && navigator.clipboard && navigator.clipboard.readText) {
    navigator.clipboard.readText().then((t) => { if (t) waiting.push(t); }).catch(() => {});
  }
}, true);
")]
extern "C" {
    fn user_agent() -> String;
    fn write_text(text: &str);
    fn take_pastes() -> String;
}

/// Tells egui which system this is, so that Cmd (Mac) or Ctrl (the others) is the "command" key.
pub fn set_os(ctx: &egui::Context) {
    ctx.set_os(egui::os::OperatingSystem::from_user_agent(&user_agent()));
}

/// Adds to this frame's input what was pasted from the browser's clipboard.
pub fn add_pastes(raw: &mut egui::RawInput) {
    let text = take_pastes();
    if !text.is_empty() {
        raw.events.push(egui::Event::Paste(text));
    }
}

/// Sends the text the interface copied to the browser's clipboard.
pub fn copy_out(out: &egui::PlatformOutput) {
    for c in &out.commands {
        if let egui::OutputCommand::CopyText(t) = c {
            write_text(t);
        }
    }
}
