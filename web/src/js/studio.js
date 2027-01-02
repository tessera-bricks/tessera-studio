// TesseraStudio in the browser: the four modes (Viewer, Edit, Animate, Notice) on one model, like the
// desktop application. URL parameters:
//   ?model=/path/model.mpd     the model to open (default: an empty one to edit; the editor's "Open…" picks a local file)
//   ?part=/path/part.dat       the part editor on that part (`?part=` alone: a new part); a part only has the editor
//   ?mode=viewer|edit|notice   the mode to start in (default: viewer, or edit with no model)
//   ?scene=/path/x.scene.json  a scene saved by the studio: setting, shooting cameras, animation
//   ?stage=showroom            start in a setting (sky, ground, lights)
//   ?ldraw=/ldraw              where the LDraw library is served from
//   ?index=./ldraw-parts.txt   list for the search box made by web/build-app.sh (parts for a model, ./ldraw-index.txt primitives for a part: the default follows ?part)
//   ?compare=/path/old.mpd      review `?model=` / `?part=` against that file, read only; `?compare=library`
//                               reviews a part against the library's part of the same name
//   ?lang=fr|en                interface language (default: the last one chosen in the page, else en)
//   ?perf=1                    start with the performance bubble (the "Perf" button of the top bar, or F3, shows or hides it)
//   ?backend=gl|webgpu         WebGL2 or WebGPU. Left out: WebGPU where it gives a device, else WebGL2; always
//                              WebGL2 on WebKit (Safari, and every browser of an iPhone), which draws large
//                              models much faster with it
import init, { start_studio, toggle_perf } from '../studio/pkg/tessera_studio.js';
import config from './config.js';
import { studioLanguage } from './common.js';

const params = new URLSearchParams(location.search);
const canvas = document.getElementById('canvas');
const msg = document.getElementById('msg');
const done = (t, isError = false) => {
  document.title = t;
  msg.textContent = isError ? t : '';
  msg.className = isError ? 'err' : '';
  if (!isError) msg.style.display = 'none';
};

// the page is the studio's alone: WebGPU can stay out of sight for as long as it lives
const backend = params.get('backend');
// `navigator.gpu` can be there with no adapter behind it: ask before the canvas gets a context
const webGpuWorks = async () => {
  try {
    const device = await (await navigator.gpu?.requestAdapter())?.requestDevice();
    device?.destroy();
    return !!device;
  } catch {
    return false;
  }
};
if (backend === 'gl' || (backend !== 'webgpu' && (navigator.vendor === 'Apple Computer, Inc.' || !(await webGpuWorks())))) {
  Object.defineProperty(navigator, 'gpu', { value: undefined, configurable: true });
}

// F3 is the studio's performance bubble: keep Firefox from taking it for "find next" (capture phase: before the page
// or the browser's own shortcut, whatever has the focus).
window.addEventListener('keydown', (e) => { if (e.key === 'F3') e.preventDefault(); }, { capture: true });

// A part is edited alone: its address is `?part=`, the mode is the part editor, and the search
// box lists primitives instead of parts.
const isPart = params.has('part');
const file = isPart ? params.get('part') || undefined : params.get('model') ?? undefined;

try {
  await init();
  await start_studio(
    'canvas',
    params.get('ldraw') ?? config.ldraw,
    params.get('index') ?? `${config.lists}/${isPart ? 'ldraw-index.txt' : 'ldraw-parts.txt'}`,
    file,
    studioLanguage(),
    isPart ? 'part' : params.get('mode') ?? undefined,
    params.get('scene') ?? undefined,
    params.get('stage') ?? undefined,
    params.get('compare') ?? undefined,
  );
  done('READY');
  // the top bar's Perf button (F3 is the browser's, on some of them)
  const button = document.getElementById('perf');
  if (button) {
    const wake = () => canvas.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, clientX: 0, clientY: 0 })); // draws a frame
    const show = (on) => { button.classList.toggle('on', on); wake(); };
    button.hidden = false;
    document.querySelector('header').append(button); // with the language buttons
    button.onclick = () => show(toggle_perf());
    if (params.get('perf') === '1') show(toggle_perf(true));
  }
} catch (e) {
  console.error(e);
  done(`ERROR: ${e?.message ?? e}`, true);
}
