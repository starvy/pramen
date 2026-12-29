/** The map in time, without a browser: who is where in a year, the ways between places, room for names. */
import type { Move, Stay } from './types.ts';

export type Point = [x: number, y: number];
export interface View { x: number; y: number; scale: number }
export interface Box { x: number; y: number; w: number; h: number }

/** The plane is Web Mercator at zoom level 10, like that of `land.json`. */
const WORLD = 256 * 1024;
const EQUATOR = 40075.017;
/** One record is a moment, not a life: somebody stays in the picture this long after the last one. */
const LINGER = 5;

export function project([lat, lon]: Point): Point {
  const north = Math.asinh(Math.tan((Math.min(85, Math.max(-85, lat)) * Math.PI) / 180)) / Math.PI;
  return [((lon + 180) / 360) * WORLD, ((1 - north) / 2) * WORLD];
}

export const kilometre = (lat: number): number => WORLD / (EQUATOR * Math.cos((lat * Math.PI) / 180));

/** `stays` are those of one person in order of time. */
export function where(stays: Stay[], year: number): string | undefined {
  if (!stays.length || year < stays[0].from || year > stays.at(-1)!.to + LINGER) return undefined;
  return (stays.findLast((s) => s.from <= year) ?? stays[0]).place;
}

/** Where the nth of `count` people in a place stands: like the seeds of a sunflower, close but never covered. */
export function seed(n: number, count: number): Point {
  if (count === 1) return [0, 0];
  const away = 9.5 * Math.sqrt(n + 0.5);
  return [away * Math.cos(n * 2.39996), away * Math.sin(n * 2.39996)];
}

/** The way of a move as far as it has got; nothing before it began. */
export function trail(move: Move, now: number, a: Point, b: Point): string {
  const part = Math.min(1, move.by > move.after ? (now - move.after) / (move.by - move.after) : now >= move.by ? 1 : 0);
  if (part <= 0) return '';
  const bend: Point = [(a[0] + b[0]) / 2 + (b[1] - a[1]) * 0.18, (a[1] + b[1]) / 2 - (b[0] - a[0]) * 0.18];
  const mix = (p: Point, q: Point): Point => [p[0] + (q[0] - p[0]) * part, p[1] + (q[1] - p[1]) * part];
  // The first piece of a curve is a curve itself (de Casteljau).
  const first = mix(a, bend);
  const end = mix(first, mix(bend, b));
  const f = (p: Point) => p.map((v) => v.toFixed(2)).join(' ');
  return `M${f(a)}Q${f(first)} ${f(end)}`;
}

/** The view in which `points` fill what is free beside the text, with at least `least` units across. */
export function fit(points: Point[], least: number, width: number, height: number, left: number): View {
  const edge = 70;
  const [xs, ys] = [points.map((p) => p[0]), points.map((p) => p[1])];
  const [x1, x2, y1, y2] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const [w, h] = [Math.max(100, width - left - 2 * edge), Math.max(100, height - 2 * edge)];
  const scale = Math.min(w / Math.max(x2 - x1, least), h / Math.max(y2 - y1, least * 0.7));
  return { scale, x: left + edge + w / 2 - ((x1 + x2) / 2) * scale, y: edge + h / 2 - ((y1 + y2) / 2) * scale };
}

/** Takes the first of `boxes` that is still free. */
export function room(taken: Box[], boxes: Box[]): number {
  const free = (b: Box) => taken.every((t) => b.x + b.w < t.x || t.x + t.w < b.x || b.y + b.h < t.y || t.y + t.h < b.y);
  const n = boxes.findIndex(free);
  if (n >= 0) taken.push(boxes[n]);
  return n;
}
