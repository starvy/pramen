/** Plays the map: time, people, names, and a view that follows the family. */
import { fit, room, seed, trail, where, type Box, type Point, type View } from '../map.ts';
import type { Move, Stay } from '../types.ts';

interface Data { first: number; last: number; km: number; at: Record<string, Point>; moves: Move[]; walkers: Stay[][]; pause: string; play: string; kilometres: string }

document.documentElement.classList.add('js');
const atlas = document.querySelector<HTMLElement>('.atlas')!;
const get = <T extends Element = HTMLElement>(query: string) => atlas.querySelector<T>(query)!;
const all = <T extends Element = HTMLElement>(query: string) => [...atlas.querySelectorAll<T>(query)];
const data: Data = JSON.parse(get('.data').textContent!);
const plane = get('.plane');
const world = get<SVGGElement>('.world');
const range = get<HTMLInputElement>('input');
const run = get<HTMLButtonElement>('.run');
const follower = get<HTMLButtonElement>('[data-do=follow]');
const feed = all('.now li');
const trails = all<SVGPathElement>('.trails path');
const dots = all<SVGGElement>('.walker');
const calm = matchMedia('(prefers-reduced-motion: reduce)');
/** Seconds in which the whole time passes, within bearable speeds. */
const RUN = 50;
const speed = Math.min(12, Math.max(2, (data.last - data.first) / RUN));

let view: View | undefined;
let goal: View | undefined;
let now = Number(atlas.dataset.year);
let shown = NaN;
let playing = false;
let begun = false;
let following = true;

const spots = all<SVGGElement>('.place').map((g) => ({ g, id: g.dataset.id!, at: data.at[g.dataset.id!], text: g.querySelector('text')!, reach: 5, rank: 2 }));
const signs = all<SVGGElement>('.town, .water').map((g) => {
  const [x, y] = g.dataset.at!.split(' ').map(Number);
  return { g, x, y, text: g.querySelector('text')!, town: g.classList.contains('town'), city: g.classList.contains('city') };
});
const own = new Set(spots.map((s) => s.text.textContent));

const widths = new Map<string, number>();
function width(text: SVGTextElement, key: string): number {
  if (!widths.has(key)) widths.set(key, text.getComputedTextLength());
  return widths.get(key)!;
}

/** Names take the first free side of their place. What has no room is left out, those for orientation first. */
function names(): void {
  if (!view) return;
  const k = view.scale;
  const list = spots.map((s) => ({ ...s, x: s.at[0] * k, y: s.at[1] * k })).sort((a, b) => a.rank - b.rank);
  const taken: Box[] = list.map(({ x, y, reach: r }) => ({ x: x - r, y: y - r, w: 2 * r, h: 2 * r }));
  for (const { g, id, text, x, y, reach: r, rank } of list) {
    const w = width(text, `${id} ${rank ? 1 : 0}`) + 4;
    const h = rank ? 15 : 19;
    const sides = [['middle', 0, r + h], ['middle', 0, -r - 6], ['start', r + 6, 5], ['end', -r - 6, 5]];
    const boxes = [[x - w / 2, y + r + 3], [x - w / 2, y - r - h - 3], [x + r + 5, y - h / 2], [x - r - 5 - w, y - h / 2]];
    const n = room(taken, boxes.map(([x, y]) => ({ x, y, w, h })));
    // Where somebody lives is always named.
    const side = sides[n] ?? (rank ? undefined : sides[0]);
    g.querySelector('a')!.classList.toggle('off', !side);
    if (!side) continue;
    ['text-anchor', 'x', 'y'].forEach((name, i) => text.setAttribute(name, String(side[i])));
  }
  // From far above only cities.
  const near = k * data.km > 1.6;
  for (const { g, text, town, city, ...at } of signs) {
    const name = text.textContent!;
    const w = width(text, name);
    const [x, y] = [at.x * k, at.y * k];
    const box = town ? { x: x - 4, y: y - 9, w: w + 14, h: 18 } : { x: x - w / 2, y: y - w / 3, w, h: w / 1.5 };
    g.classList.toggle('off', !(near || city) || (town && own.has(name)) || room(taken, [box]) < 0);
  }
}

function people(year: number): void {
  const there = new Map<string, number[]>();
  // Ancestors are last in the list and stand in the middle.
  for (let i = data.walkers.length - 1; i >= 0; i--) {
    const place = where(data.walkers[i], year);
    dots[i].classList.toggle('off', !place);
    if (place) there.set(place, [...(there.get(place) ?? []), i]);
  }
  for (const [place, ids] of there) {
    ids.forEach((i, n) => {
      const [x, y] = seed(n, ids.length);
      dots[i].style.transform = `translate(${data.at[place][0]}px, ${data.at[place][1]}px)`;
      dots[i].querySelector('circle')!.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`;
    });
  }
  for (const spot of spots) {
    const count = there.get(spot.id)?.length ?? 0;
    const past = data.walkers.some((stays) => stays.some((s) => s.place === spot.id && s.from <= year));
    spot.reach = count ? Math.hypot(...seed(count - 1, count)) + 7 : 5;
    spot.rank = count ? 0 : past ? 1 : 2;
    spot.g.classList.toggle('lived-in', count > 0);
    spot.g.classList.toggle('past', past);
  }
}

function go(to: number): void {
  now = Math.min(data.last, Math.max(data.first, to));
  get('.head').style.left = `${((now - data.first) / Math.max(1, data.last - data.first)) * 100}%`;
  data.moves.forEach((m, i) => {
    trails[i].setAttribute('d', trail(m, now, data.at[m.from], data.at[m.to]));
    trails[i].classList.toggle('open', now < m.by);
    trails[i].classList.toggle('old', now > m.by + 25);
  });
  const year = Math.floor(now);
  if (year === shown) return;
  shown = year;
  range.value = String(year);
  get('.year').textContent = String(year);
  people(year);
  names();
  // The newest is first.
  const past = feed.filter((li) => Number(li.dataset.year) <= year).slice(0, 5);
  feed.forEach((li) => {
    li.hidden = !past.includes(li);
    li.classList.toggle('latest', li === past[0]);
    li.classList.toggle('new', Number(li.dataset.year) >= year - 1);
  });
  if (following) look(around(year));
}

/** What matters around a year. It looks ahead, so that the view is there in time. */
function around(year: number): Point[] {
  const ids = new Set([year - 4, year, year + 6].flatMap((y) => data.walkers.map((stays) => where(stays, y))));
  for (const m of data.moves) if (m.after <= year + 3 && m.by >= year - 8) ids.add(m.from).add(m.to);
  return [...ids].filter((id) => id !== undefined).map((id) => data.at[id]);
}

function look(points: Point[], atOnce = calm.matches): void {
  if (!points.length) return;
  const [w, h] = [plane.clientWidth, plane.clientHeight];
  goal = fit(points, 24 * data.km, w, h, w < 720 ? 0 : Math.min(380, w * 0.28));
  if (atOnce || !view) paint(goal);
  else wake();
}

let placed = 0;
function paint(next: View): void {
  view = next;
  const move = `translate(${view.x}px, ${view.y}px) scale(${view.scale})`;
  world.style.transform = move;
  get('.ground').style.transform = move;
  plane.style.setProperty('--k', String(1 / view.scale));
  const round = [1000, 500, 200, 100, 50, 20, 10, 5, 2].find((n) => n * data.km * view!.scale < 150) ?? 1;
  get('.scale i').style.width = `${round * data.km * view.scale}px`;
  get('.scale span').textContent = data.kilometres.replace('0', String(round));
  if (Math.abs(view.scale / placed - 1) > 0.03) {
    placed = view.scale;
    names();
  }
}

let frame = 0;
let before = 0;
function wake(): void {
  if (frame) return;
  before = performance.now();
  frame = requestAnimationFrame(tick);
}
function tick(time: number): void {
  frame = 0;
  const passed = Math.min(0.1, Math.max(0, (time - before) / 1000));
  before = time;
  if (playing) {
    go(now + passed * speed);
    if (now >= data.last) play(false);
  }
  if (view && goal) {
    const part = 1 - Math.exp(-passed * 2.6);
    const next = { x: view.x + (goal.x - view.x) * part, y: view.y + (goal.y - view.y) * part, scale: view.scale + (goal.scale - view.scale) * part };
    const there = Math.abs(goal.x - next.x) + Math.abs(goal.y - next.y) < 0.5 && Math.abs(goal.scale / next.scale - 1) < 0.001;
    paint(there ? goal : next);
    if (there) goal = undefined;
  }
  if (playing || goal) frame = requestAnimationFrame(tick);
}

function play(on: boolean): void {
  playing = on;
  // The first time it tells everything from the beginning.
  if (on && (!begun || now >= data.last)) go(data.first);
  begun ||= on;
  run.classList.toggle('on', on);
  run.title = on ? data.pause : data.play;
  run.setAttribute('aria-label', run.title);
  if (on) wake();
}
run.addEventListener('click', () => play(!playing));
range.addEventListener('input', () => {
  begun = true;
  play(false);
  go(range.valueAsNumber);
});

// Moving the map by hand ends the following.
function follow(on: boolean): void {
  following = on;
  goal = undefined;
  follower.setAttribute('aria-pressed', String(on));
  if (on) look(around(Math.floor(now)));
}
function zoom(by: number, x = plane.clientWidth / 2, y = plane.clientHeight / 2): void {
  if (!view) return;
  follow(false);
  const scale = Math.min(14, Math.max(0.0005, view.scale * by));
  const s = scale / view.scale;
  paint({ scale, x: x - (x - view.x) * s, y: y - (y - view.y) * s });
}
const tools: Record<string, () => void> = {
  follow: () => follow(true),
  whole: () => { follow(false); look(Object.values(data.at)); },
  in: () => zoom(1.4),
  out: () => zoom(1 / 1.4),
};
all('[data-do]').forEach((button) => button.addEventListener('click', () => tools[button.dataset.do!]()));
plane.addEventListener('wheel', (e) => {
  e.preventDefault();
  const box = plane.getBoundingClientRect();
  zoom(Math.exp(-e.deltaY * 0.0016), e.clientX - box.left, e.clientY - box.top);
}, { passive: false });
plane.addEventListener('keydown', (e) => {
  if (e.target !== plane || !view) return;
  const step: Record<string, Point> = { ArrowLeft: [80, 0], ArrowRight: [-80, 0], ArrowUp: [0, 80], ArrowDown: [0, -80] };
  if (e.key === ' ') play(!playing);
  else if (e.key === '+' || e.key === '=') zoom(1.4);
  else if (e.key === '-') zoom(1 / 1.4);
  else if (e.key === '0' || e.key === 'Home') follow(true);
  else if (step[e.key]) {
    follow(false);
    paint({ ...view, x: view.x + step[e.key][0], y: view.y + step[e.key][1] });
  } else return;
  e.preventDefault();
});

const hands = new Map<number, Point>();
let dragged = false;
plane.addEventListener('pointerdown', (e) => {
  if (!hands.size) dragged = false;
  hands.set(e.pointerId, [e.clientX, e.clientY]);
});
addEventListener('pointermove', (e) => {
  const from = hands.get(e.pointerId);
  if (!from || !view) return;
  const [dx, dy] = [e.clientX - from[0], e.clientY - from[1]];
  if (!dragged && Math.hypot(dx, dy) < 5) return;
  if (!dragged) follow(false);
  dragged = true;
  const other = [...hands].find(([id]) => id !== e.pointerId)?.[1];
  hands.set(e.pointerId, [e.clientX, e.clientY]);
  if (other) {
    const box = plane.getBoundingClientRect();
    const apart = (p: Point) => Math.max(1, Math.hypot(p[0] - other[0], p[1] - other[1]));
    zoom(apart([e.clientX, e.clientY]) / apart(from), other[0] - box.left, other[1] - box.top);
  } else paint({ ...view, x: view.x + dx, y: view.y + dy });
});
for (const end of ['pointerup', 'pointercancel'] as const) addEventListener(end, (e) => hands.delete(e.pointerId));
// The click that ends a drag opens nothing.
plane.addEventListener('click', (e) => {
  if (!dragged) return;
  e.preventDefault();
  e.stopPropagation();
  dragged = false;
}, true);
plane.addEventListener('dragstart', (e) => e.preventDefault());

go(now);
look(around(Math.floor(now)), true);
goal = undefined;
void document.fonts.ready.then(() => { widths.clear(); names(); });
addEventListener('resize', () => following && look(around(Math.floor(now)), true));
