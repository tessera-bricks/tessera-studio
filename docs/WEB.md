# Web

The page of the whole studio (`studio.html`), with `index.html` to pick a model. The standalone viewer (`<tessera-viewer>`) is not here: its demo and acceptance scripts are in `tessera-engine/web/demo`. Sources are in `web/src/`; the build goes to `web/dist/`, which is what is served.

## Build and serve

1. Once: `rustup target add wasm32-unknown-unknown` and `cargo install wasm-bindgen-cli --version 0.2.130` (the version must equal the `wasm-bindgen` crate's, see `Cargo.lock`).
2. The demo models are in `web/src/assets/models/` (tracked: a scene, an archive and the sky `env.hdr`, made by `scripts/make_env_hdr.py`). Put your own models (`.mpd`, `.ldr`, `.tsra`) or links to them there: they are git-ignored and served without a rebuild.
3. Build and serve, from `tessera-studio/` (needs the [LDraw library](https://tessera-bricks.github.io/docs/demarrer/ldraw/), or `LDRAWDIR=...`):

   ```sh
   make web          # or web/build.sh ; --no-ldraw leaves the library out
   make serve-web    # http://127.0.0.1:8000/ (`tessera-serve`, a crate of `tessera-engine`; this machine only)
   ```

4. Open the address in a browser with WebGPU (recent Chrome); Safari gets WebGL2; `&backend=gl` tries it elsewhere.

## npm package

`make web-npm` (`web/pack-npm.sh`) builds `@tessera/studio`: the wasm, a starter (`startStudio({ canvas, ldraw, model, lang, mode, scene, stage })`, typed) and the worker of the ground (`ground-worker.js`, to serve at `./js/ground-worker.js` of the page). It does not hold the LDraw library: `ldraw` is the address of a server that serves it. The workflow `release` publishes it on a `vX.Y.Z` tag, with the desktop files.

## Address parameters and differences with the desktop

For users, on the site: <https://tessera-bricks.github.io/docs/reference/studio-web/>.

For checking: `node web/test/drive.mjs <url> <script.json> <out-prefix>` drives headless Chrome (see the header of the file).

The standalone viewer (JS API, no UI) is built from `tessera-engine/web/build.sh` (demo: `web/dev.sh`, then `/demo/`; package `@tessera/viewer`).
