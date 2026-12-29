/** Unfolding, zooming and dragging. Moving by touch, wheel and keyboard is left to the browser. */
import { t } from '../i18n/index.ts';
import { chart, type Chart, type Members } from '../tree.ts';
import type { Certainty } from '../types.ts';

const frame = document.getElementById('chart')!;
const canvas = frame.querySelector<HTMLElement>('.canvas')!;
const elsewhere = document.querySelector<HTMLElement>('.elsewhere')!;
const asked = new URLSearchParams(location.search).get('from')?.toUpperCase();
const unfolded = new Set<string>();
let root = frame.dataset.root!;
let zoom = 1;
let loading: Promise<Members> | undefined;

document.documentElement.classList.add('js');

const load = () => (loading ??= fetch(frame.dataset.tree!).then((r) => {
  if (!r.ok) throw new Error(`${r.status}`);
  return r.json() as Promise<Members>;
}).catch((e) => {
  // The next click tries again.
  loading = undefined;
  throw e;
}));
const href = (id: string) => `${frame.dataset.people}${id.toLowerCase()}/`;

function draw(people: Members): Chart {
  const drawn = chart(people, root, unfolded, href);
  canvas.style.setProperty('--width', `${drawn.width}px`);
  canvas.style.setProperty('--height', `${drawn.height}px`);
  canvas.innerHTML = drawn.html;
  return drawn;
}

/** Keeps the point under (x, y) of the frame where it is. */
function setZoom(to: number, x = frame.clientWidth / 2, y = frame.clientHeight / 2): void {
  const sheet = () => canvas.querySelector('.sheet')!.getBoundingClientRect();
  const box = frame.getBoundingClientRect();
  const before = sheet();
  const [px, py] = [(x + box.left - before.left) / zoom, (y + box.top - before.top) / zoom];
  zoom = Math.min(2, Math.max(0.25, to));
  canvas.style.setProperty('--zoom', String(zoom));
  const after = sheet();
  frame.scrollBy(after.left + px * zoom - x - box.left, after.top + py * zoom - y - box.top);
}

function middle(element: Element, x: number): void {
  const box = element.getBoundingClientRect();
  const view = frame.getBoundingClientRect();
  frame.scrollBy(box.left - view.left - x, box.top + box.height / 2 - view.top - view.height / 2);
}

function home(): void {
  setZoom(frame.clientWidth < 720 ? 0.9 : 1);
  middle(canvas.querySelector('.first')!, frame.clientWidth < 720 ? 20 : 64);
}

/** Unfolds or folds the relatives of somebody, who stays where they are on the screen. */
async function toggle(id: string): Promise<void> {
  const people = await load();
  const button = canvas.querySelector<HTMLElement>(`[data-fold="${id}"]`)!;
  const before = button.parentElement!.getBoundingClientRect();
  if (!unfolded.delete(id)) unfolded.add(id);
  draw(people);
  const again = canvas.querySelector<HTMLElement>(`[data-fold="${id}"]`)!;
  const after = again.parentElement!.getBoundingClientRect();
  frame.scrollBy(after.left - before.left, after.top - before.top);
  again.focus({ preventScroll: true });
}

// What a line that is not certain means, where the pointer comes upon it.
const tip = document.querySelector<HTMLElement>('.tip')!;
frame.addEventListener('pointerover', (e) => {
  const certainty = (e.target as Element).getAttribute('data-certainty') as Certainty | null;
  tip.hidden = !certainty;
  if (!certainty) return;
  tip.innerHTML = '<b></b><span></span>';
  tip.firstElementChild!.textContent = t.uncertainLink(t.certainty[certainty]);
  tip.lastElementChild!.textContent = t.certaintyHelp[certainty];
  const box = tip.parentElement!.getBoundingClientRect();
  tip.style.left = `${e.clientX - box.left}px`;
  tip.style.top = `${e.clientY - box.top}px`;
});
frame.addEventListener('pointerleave', () => { tip.hidden = true; });

let dragged = false;
frame.addEventListener('click', (e) => {
  if (dragged && e.detail > 0) return e.preventDefault();
  const id = (e.target as Element).closest<HTMLElement>('[data-fold]')?.dataset.fold;
  if (id) void toggle(id);
}, { capture: true });

document.querySelector('.tools')!.addEventListener('click', (e) => {
  const what = (e.target as Element).closest<HTMLElement>('[data-do]')?.dataset.do;
  if (what === 'in') setZoom(zoom * 1.25);
  if (what === 'out') setZoom(zoom / 1.25);
  if (what === 'home') home();
});
frame.addEventListener('keydown', (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  if (e.key === '+' || e.key === '=') setZoom(zoom * 1.25);
  if (e.key === '-') setZoom(zoom / 1.25);
  if (e.key === '0') home();
});
const inside = (x: number, y: number): [number, number] => {
  const box = frame.getBoundingClientRect();
  return [x - box.left, y - box.top];
};
// A pinch on a touchpad arrives as a wheel with Ctrl.
frame.addEventListener('wheel', (e) => {
  if (!e.ctrlKey && !e.metaKey) return;
  e.preventDefault();
  setZoom(zoom * Math.exp(-e.deltaY / 300), ...inside(e.clientX, e.clientY));
}, { passive: false });

let pinch: { gap: number; zoom: number } | undefined;
const gap = ([a, b]: TouchList | Touch[]) => Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);
frame.addEventListener('touchstart', (e) => { if (e.touches.length === 2) pinch = { gap: gap(e.touches), zoom }; }, { passive: true });
frame.addEventListener('touchmove', (e) => {
  if (!pinch || e.touches.length !== 2) return;
  e.preventDefault();
  const [a, b] = e.touches;
  setZoom((pinch.zoom * gap(e.touches)) / pinch.gap, ...inside((a.clientX + b.clientX) / 2, (a.clientY + b.clientY) / 2));
}, { passive: false });
frame.addEventListener('touchend', () => { pinch = undefined; });

let last: { x: number; y: number; travelled: number } | undefined;
frame.addEventListener('pointerdown', (e) => {
  dragged = false;
  if (e.pointerType === 'mouse' && e.button === 0) last = { x: e.clientX, y: e.clientY, travelled: 0 };
});
addEventListener('pointermove', (e) => {
  if (!last) return;
  last.travelled += Math.hypot(e.clientX - last.x, e.clientY - last.y);
  frame.scrollBy(last.x - e.clientX, last.y - e.clientY);
  Object.assign(last, { x: e.clientX, y: e.clientY });
  // Less than this is an unsteady click.
  dragged ||= last.travelled > 5;
});
addEventListener('pointerup', () => { last = undefined; });
frame.addEventListener('dragstart', (e) => e.preventDefault());

/** Somebody else in the centre: `?from=P12`. */
async function centre(id: string): Promise<void> {
  const people = await load();
  if (!people[id]?.name) return;
  root = id;
  draw(people);
  elsewhere.hidden = false;
  elsewhere.querySelector('span')!.textContent = t.treeOf(people[id].name!);
  home();
}

home();
const target = location.hash && document.getElementById(location.hash.slice(1));
if (target) middle(target, frame.clientWidth / 3);
if (asked && asked !== root) void centre(asked);
