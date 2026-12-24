# tessera-studio

The applications built on `tessera-studio-ui`:

- the `tessera-studio` binary: Viewer, model and part editors, instructions, gallery, command-line tools ([Desktop](../../docs/DESKTOP.md));
- the `tessera-tools` binary: setup, diagnostics, benchmark, library updates;
- the wasm library behind `web/studio.html` ([Web](../../docs/WEB.md)).

It re-exports the modules of `tessera-studio-ui` it uses, so `crate::ui`, `crate::i18n` and the like resolve here.
