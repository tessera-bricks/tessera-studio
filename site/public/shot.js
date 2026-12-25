// Screenshots: a click opens the picture full size in a dialog, grown from the thumbnail (and shrunk back into it).
// Esc, a click on the backdrop or the close button closes it. With reduced motion there is no animation.
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const EASE = 'cubic-bezier(.2, .8, .2, 1)';

document.querySelectorAll('figure.shot').forEach((fig) => {
  const dlg = fig.querySelector('dialog');
  const big = dlg.querySelector('img');
  const thumb = fig.querySelector('.shot-open img');
  let busy = false;

  // transform that puts the big picture exactly over the thumbnail
  const fromThumb = () => {
    const a = thumb.getBoundingClientRect();
    const b = big.getBoundingClientRect();
    const sx = a.width / b.width;
    const sy = a.height / b.height;
    return `translate(${a.left - b.left}px, ${a.top - b.top}px) scale(${sx}, ${sy})`;
  };

  const open = async () => {
    if (busy) return;
    busy = true;
    if (!big.src) big.src = big.dataset.src;
    await big.decode().catch(() => {});
    dlg.showModal();
    if (!reduced.matches) {
      big.style.transformOrigin = '0 0';
      big.animate([{ transform: fromThumb(), borderRadius: '6px' }, { transform: 'none', borderRadius: '10px' }], { duration: 420, easing: EASE });
      dlg.animate([{ opacity: 0.6 }, { opacity: 1 }], { duration: 200, easing: 'ease-out' });
    }
    busy = false;
  };

  const close = async () => {
    if (busy || !dlg.open) return;
    busy = true;
    if (!reduced.matches) {
      dlg.classList.add('closing');
      const move = big.animate([{ transform: 'none' }, { transform: fromThumb() }], { duration: 320, easing: 'cubic-bezier(.5, 0, .75, 0)', fill: 'forwards' });
      await move.finished.catch(() => {});
      dlg.classList.remove('closing');
      move.cancel();
    }
    dlg.close();
    busy = false;
  };

  fig.querySelector('.shot-open').addEventListener('click', open);
  dlg.addEventListener('click', (e) => { e.preventDefault(); close(); });
  dlg.addEventListener('cancel', (e) => { e.preventDefault(); close(); });
  dlg.querySelector('form').addEventListener('submit', (e) => { e.preventDefault(); close(); });
});
