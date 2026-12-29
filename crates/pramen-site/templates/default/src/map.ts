/** A drawn map without any map service: points, distances and the way the family went. */
import { claims, ink, members, named, people, places } from './data.ts';
import { couple, textWidth, type Ink } from './tree.ts';

export interface Point { id: string; name: string; x: number; y: number; r: number; label?: { x: number; y: number; anchor: 'start' | 'middle' | 'end' } }
export interface Way { d: string; ink: Ink; width: number; chevron: string }
export interface Drawing { width: number; height: number; points: Point[]; ways: Way[]; grid: string; scale: { km: number; width: number } }

const KM = 111.2;
const TEXT = 16;

/** Where somebody was born, or baptised. */
function birthplace(id: string): string | undefined {
  const own = (people.get(id)?.claims ?? []).map((c) => claims.get(c)!);
  const born = own.find((c) => ['birth', 'baptism'].includes(c.kind) && c.certainty !== 'refuted' && c.place && places.get(c.place)?.at);
  return born?.place;
}

export function draw(width: number, tallest: number): Drawing | undefined {
  const known = [...places.values()].filter((p) => p.at && p.claims?.length);
  if (!known.length) return undefined;
  const lat = known.map((p) => p.at![0]);
  const lon = known.map((p) => p.at![1]);
  const middle = [(Math.min(...lat) + Math.max(...lat)) / 2, (Math.min(...lon) + Math.max(...lon)) / 2];
  // Degrees of longitude get narrower towards the poles.
  const narrow = Math.max(0.05, Math.cos((middle[0] * Math.PI) / 180));
  const spanX = Math.max((Math.max(...lon) - Math.min(...lon)) * narrow, 0.02);
  const spanY = Math.max(Math.max(...lat) - Math.min(...lat), 0.02);
  const pad = Math.min(120, width * 0.17);
  const scale = Math.min((width - 2 * pad) / spanX, (tallest - 2 * pad) / spanY);
  const height = Math.max(width * 0.45, spanY * scale + 2 * pad);
  const x = (l: number) => width / 2 + (l - middle[1]) * narrow * scale;
  const y = (l: number) => height / 2 - (l - middle[0]) * scale;

  const points: Point[] = known
    .map((p) => ({ id: p.id, name: p.name, x: x(p.at![1]), y: y(p.at![0]), r: 4 + 2.2 * Math.sqrt(p.claims!.length) }))
    .sort((a, b) => b.r - a.r);
  const steps = new Map<string, { from: Point; to: Point; ink: Ink; count: number }>();
  for (const child of named) {
    const to = birthplace(child.id);
    for (const parent of couple(members, child.id)) {
      const from = parent && birthplace(parent);
      if (!to || !from || from === to) continue;
      const color = ink(parent);
      const key = `${from} ${to} ${color}`;
      const step = steps.get(key) ?? { from: points.find((p) => p.id === from)!, to: points.find((p) => p.id === to)!, ink: color, count: 0 };
      if (!step.from || !step.to) continue;
      step.count++;
      steps.set(key, step);
    }
  }
  const crossings: [number, number][] = [];
  const beside = new Map<string, number>();
  const ways = [...steps.values()].map(({ from, to, ink, count }) => {
    const pair = `${from.id} ${to.id}`;
    const n = beside.get(pair) ?? 0;
    beside.set(pair, n + 1);
    const [dx, dy] = [to.x - from.x, to.y - from.y];
    const length = Math.hypot(dx, dy) || 1;
    const bend = 0.14 + 0.09 * n;
    const [cx, cy] = [(from.x + to.x) / 2 - dy * bend, (from.y + to.y) / 2 + dx * bend];
    const [mx, my] = [(from.x + 2 * cx + to.x) / 4, (from.y + 2 * cy + to.y) / 4];
    for (let t = 0.02; t < 1; t += 0.02) {
      const at = (a: number, b: number, c: number) => (1 - t) ** 2 * a + 2 * t * (1 - t) * b + t ** 2 * c;
      crossings.push([at(from.x, cx, to.x), at(from.y, cy, to.y)]);
    }
    const [ux, uy] = [(dx / length) * 6, (dy / length) * 6];
    const f = (v: number) => v.toFixed(1);
    return {
      d: `M${f(from.x)} ${f(from.y)}Q${f(cx)} ${f(cy)} ${f(to.x)} ${f(to.y)}`,
      chevron: `M${f(mx - ux - uy)} ${f(my - uy + ux)}L${f(mx + ux)} ${f(my + uy)}L${f(mx - ux + uy)} ${f(my - uy - ux)}`,
      ink,
      width: Math.min(5, 1.75 + count * 0.5),
    };
  });

  type Box = [number, number, number, number];
  const taken: Box[] = points.map((p) => [p.x - p.r, p.y - p.r, p.x + p.r, p.y + p.r]);
  for (const p of points) {
    const w = textWidth(p.name, TEXT) + 4;
    const gap = p.r + 7;
    const options = [
      { x: p.x + gap, y: p.y, anchor: 'start', left: p.x + gap },
      { x: p.x - gap, y: p.y, anchor: 'end', left: p.x - gap - w },
      { x: p.x, y: p.y + gap + 9, anchor: 'middle', left: p.x - w / 2 },
      { x: p.x, y: p.y - gap - 9, anchor: 'middle', left: p.x - w / 2 },
    ] as const;
    const boxes = options.map((o): Box => [o.left, o.y - 10, o.left + w, o.y + 10]);
    const free = boxes.map((box) => box[0] > 4 && box[2] < width - 4 && box[1] > 4 && box[3] < height - 4
      && taken.every((t) => box[2] < t[0] || t[2] < box[0] || box[3] < t[1] || t[3] < box[1]));
    const crossed = ([x1, y1, x2, y2]: Box) => crossings.filter(([x, y]) => x1 < x && x < x2 && y1 < y && y < y2).length;
    // Where the fewest lines run. Names nobody could read are left out; the list below has them all.
    const best = [0, 1, 2, 3].filter((n) => free[n]).sort((a, b) => crossed(boxes[a]) - crossed(boxes[b]))[0];
    if (best === undefined) continue;
    taken.push(boxes[best]);
    const at = options[best];
    p.label = { x: at.x, y: at.y, anchor: at.anchor };
  }

  const round = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000];
  const km = round.filter((n) => (n / KM) * scale < width / 3).at(-1) ?? 1;
  const step = (km / KM) * scale;
  let grid = '';
  for (let at = (width / 2) % step; at < width; at += step) grid += `M${at.toFixed(1)} 0V${height.toFixed(1)}`;
  for (let at = (height / 2) % step; at < height; at += step) grid += `M0 ${at.toFixed(1)}H${width}`;
  return { width, height, points, ways, grid, scale: { km, width: step } };
}
