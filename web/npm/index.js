// TesseraStudio in a page of yours. The page holds a <canvas id="canvas">; the library (LDraw parts) is not in
// this package: `ldraw` is the address of a server that holds it.
//
//   import { startStudio } from '@tessera/studio';
//   await startStudio({ canvas: 'canvas', ldraw: '/ldraw', model: '/models/car.mpd', lang: 'en' });
//
// The ground of the staging is worked out in a Web Worker: serve `ground-worker.js` (next to this file) at
// `./js/ground-worker.js` of your page, or the page builds the ground itself (slower, it freezes for a moment).
import init, { start_studio, toggle_perf } from './pkg/tessera_studio.js';

/**
 * Starts the studio on a canvas.
 * @param {object} options
 * @param {string} [options.canvas='canvas']  id of the canvas
 * @param {string} [options.ldraw='/ldraw']   where the LDraw library is served from
 * @param {string} [options.index]            list for the search box (`ldraw-parts.txt`, or `ldraw-index.txt` for a part)
 * @param {string} [options.model]            a model to open (a part when `part` is true)
 * @param {boolean} [options.part]            open the part editor on `model`
 * @param {string} [options.lang='en']        'en' or 'fr'
 * @param {string} [options.mode]             'viewer', 'edit' or 'notice'
 * @param {string} [options.scene]            a scene file saved by the studio
 * @param {string} [options.stage]            a setting (sky, ground, lights)
 * @param {string} [options.compare]          a file to review the model against
 */
export async function startStudio({ canvas = 'canvas', ldraw = '/ldraw', index, model, part = false, lang = 'en', mode, scene, stage, compare } = {}) {
  await init();
  await start_studio(canvas, ldraw, index ?? (part ? './ldraw-index.txt' : './ldraw-parts.txt'), model, lang, part ? 'part' : mode, scene, stage, compare);
}

/** Shows or hides the performance bubble; `on` forces it. Returns whether it is shown. */
export { toggle_perf as togglePerf };
