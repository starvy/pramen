/**
 * The ancestor chart: who stands where, and its markup. Used by the build and by the browser, which draws it
 * again whenever a branch is unfolded.
 *
 * Generations are columns with the root at the left. A father continues his child's stem in a straight line;
 * the mother's side is moved away until it clears the father's in every generation they share. That is why
 * names cannot overlap and lines cannot cross. The father's side grows upwards and the mother's downwards.
 */
import { t } from './i18n/index.ts';
import type { Certainty, Parentage, Sex } from './types.ts';

/** What the chart needs to know about somebody; without a name they may be alive. */
export interface Member {
  name?: string;
  sex?: Sex;
  /** For a card and for a row of a list. */
  dates?: string;
  years?: string;
  parents?: { person: string; certainty?: Certainty; parentage?: Parentage }[];
  children?: string[];
  partners?: string[];
}
export type Members = Record<string, Member>;

/** One of the four lines of grandparents, or none of them. */
export type Ink = 'root' | '0' | '1' | '2' | '3' | 'none';

export interface Size { width: number; above: number; below: number }
interface Placed { key: string; id: string; generation: number; axis: number; size: Size; open: boolean }
interface Join { parent: string; generation: number; from: number; to: number }
interface Block { axis: number; people: Placed[]; joins: Join[]; extent: Map<number, [number, number]> }
export interface Node extends Placed { x: number; end: number }
export interface Link { parent: string; from: [number, number]; to: [number, number] }
export interface Layout { nodes: Node[]; links: Link[]; columns: { x: number; width: number }[]; width: number; height: number }

/** Deeper than any real pedigree; stops data that goes in a circle. */
const MAX_GENERATIONS = 60;

type Couple = [string | undefined, string | undefined];

/** Best supported parent by birth for each side. One of unknown sex takes the side that is left. */
export function couple(people: Members, child: string): Couple {
  const found = (people[child]?.parents ?? []).filter((p) => !p.parentage && people[p.person]);
  const of = (sex?: Sex) => found.filter((p) => people[p.person].sex === sex).map((p) => p.person);
  const unknown = of(undefined);
  const father = of('male')[0] ?? unknown.shift();
  return [father, of('female')[0] ?? unknown.shift()];
}

/** From the position in the pedigree: `f` father, `fm` father's mother. A parent has the ink of their father. */
export function inkOf(key: string): Ink {
  if (!key) return 'root';
  const side = key[0] === 'f' ? 0 : 2;
  return String(side + (key[1] === 'm' ? 1 : 0)) as Ink;
}

export function layout(root: string, parents: (id: string) => Couple, size: (key: string, id: string) => Size, between: number, depth: number): Layout {
  const shift = (b: Block, by: number) => {
    b.axis += by;
    for (const p of b.people) p.axis += by;
    for (const j of b.joins) { j.from += by; j.to += by; }
    for (const range of b.extent.values()) { range[0] += by; range[1] += by; }
  };
  /** `side` is where mothers go: 1 below the father, -1 above him. */
  const build = (id: string, generation: number, key: string, side: number): Block => {
    const [father, mother] = generation < MAX_GENERATIONS ? parents(id) : [];
    const block: Block = father
      ? build(father, generation + 1, `${key}f`, generation ? side : -1)
      : { axis: 0, people: [], joins: [], extent: new Map() };
    const { axis } = block;
    if (father) block.joins.push({ parent: `${key}f`, generation, from: axis, to: axis });
    if (mother) {
      const down = generation ? side : 1;
      const other = build(mother, generation + 1, `${key}m`, down);
      let by: number | undefined;
      for (const [g, [start, end]] of other.extent) {
        const taken = block.extent.get(g);
        if (taken) by = Math.max(by ?? -Infinity, down > 0 ? taken[1] + between - start : end - taken[0] + between);
      }
      shift(other, by === undefined ? axis - other.axis : by * down);
      block.joins.push({ parent: `${key}m`, generation, from: axis, to: other.axis }, ...other.joins);
      block.people.push(...other.people);
      for (const [g, [start, end]] of other.extent) {
        const range = block.extent.get(g) ?? [start, end];
        block.extent.set(g, [Math.min(range[0], start), Math.max(range[1], end)]);
      }
    }
    const space = size(key, id);
    block.people.push({ key, id, generation, axis, size: space, open: !father && !mother });
    block.extent.set(generation, [axis - space.above, axis + space.below]);
    return block;
  };
  const all = build(root, 0, '', 1);
  shift(all, -Math.min(...[...all.extent.values()].map((e) => e[0])));

  const columns = Array.from({ length: all.extent.size }, () => ({ x: 0, width: 0 }));
  for (const p of all.people) columns[p.generation].width = Math.max(columns[p.generation].width, p.size.width);
  let x = 0;
  for (const column of columns) { column.x = x; x += column.width + depth; }
  return {
    nodes: all.people.map((p) => {
      const { x, width } = columns[p.generation];
      return { ...p, x, end: x + (p.open ? p.size.width : width) };
    }),
    links: all.joins.map((j) => ({
      parent: j.parent,
      from: [columns[j.generation].x + columns[j.generation].width, j.from],
      to: [columns[j.generation + 1].x, j.to],
    })),
    columns,
    width: x - depth,
    height: Math.max(...[...all.extent.values()].map((e) => e[1])),
  };
}

// ---- relatives beside the line of ancestors

interface Kin { id: string; relation: string; certain: boolean; children: Kin[]; partner?: boolean }
interface Row { id: string; relation: string; certain: boolean; ink: Ink; depth: number; parent?: number; inside: number; open: boolean }
interface Card { rows: Row[]; inside: number; open: boolean; proven: boolean }

const sure = (certainty?: Certainty) => !certainty || certainty === 'certain';
const count = (kin: Kin[]) => kin.reduce((n, k) => n + 1 + k.children.length, 0);
const birthParents = (people: Members, id: string) =>
  (people[id]?.parents ?? []).filter((p) => !p.parentage && people[p.person]).map((p) => p.person);

/**
 * Partners and children of somebody, without `shown` and the children with them, who are on the screen already.
 * `onChart` also leaves out children whose other parent nobody knows: they are listed as siblings.
 */
function family(people: Members, id: string, shown: string | undefined, onChart: boolean): Kin[] {
  const partners: Kin[] = (people[id].partners ?? [])
    .filter((partner) => partner !== shown && people[partner])
    .map((partner) => ({ id: partner, relation: t.partner(people[partner].sex), certain: true, children: [], partner: true }));
  const alone: Kin[] = [];
  for (const child of people[id].children ?? []) {
    const link = people[child]?.parents?.find((p) => p.person === id);
    // Whoever may be alive is on the chart only where it needs them.
    if (!link || !people[child].name) continue;
    const kin: Kin = { id: child, relation: t.child(people[child].sex, link.parentage), certain: sure(link.certainty), children: [] };
    if (link.parentage) { alone.push(kin); continue; }
    const others = birthParents(people, child).filter((p) => p !== id);
    if ((shown && others.includes(shown)) || (onChart && !others.length)) continue;
    (partners.find((p) => others.includes(p.id))?.children ?? alone).push(kin);
  }
  return [...partners, ...alone];
}

/** Nobody is listed twice: children of both parents on the chart are the siblings of their child there. */
function besideCard(people: Members, at: Map<string, string>, key: string): Kin[] {
  const id = at.get(key)!;
  const own = [at.get(`${key}f`), at.get(`${key}m`)].filter((p) => p !== undefined);
  const siblings = new Map<string, Kin>();
  for (const parent of own) {
    for (const child of people[parent].children ?? []) {
      const link = people[child]?.parents?.find((p) => p.person === parent);
      const half = birthParents(people, child).some((p) => !own.includes(p));
      if (child === id || !link || link.parentage || half || !people[child].name) continue;
      siblings.set(child, { id: child, relation: t.sibling(people[child].sex), certain: sure(link.certainty), children: [] });
    }
  }
  const other = key && at.get(key.slice(0, -1) + (key.endsWith('f') ? 'm' : 'f'));
  return [...siblings.values(), ...family(people, id, other || undefined, key !== '')];
}

function rows(people: Members, kin: Kin[], ink: Ink, unfolded: Set<string>, path: string[], depth = 0, parent?: number, all: Row[] = []): Row[] {
  for (const k of kin) {
    // Cousins who married must not lead in circles.
    const more = path.includes(k.id) || !people[k.id].name ? [] : family(people, k.id, k.partner ? path.at(-1) : undefined, false);
    const inside = count(more);
    const open = inside > 0 && unfolded.has(k.id);
    const index = all.push({ id: k.id, relation: k.relation, certain: k.certain, ink: k.partner ? 'none' : ink, depth, parent, inside, open }) - 1;
    rows(people, k.children, ink, unfolded, path, depth + 1, index, all);
    if (open) rows(people, more, ink, unfolded, [...path, k.id], depth + 1, index, all);
  }
  return all;
}

// ---- markup

const ABOVE = 32;
const BELOW = 28;
const ROWS_GAP = 8;
const ROW = 28;
const INDENT = 22;
const FOLD = 48;
const rowTop = (n: number) => ABOVE + BELOW + ROWS_GAP + n * ROW;
const rowLeft = (depth: number) => (depth + 1) * INDENT;

/** Close enough to reserve space without asking the browser. */
export function textWidth(text: string, px: number): number {
  let width = 0;
  for (const c of text) {
    if ('mwMW–'.includes(c)) width += 0.9;
    else if ('iíjlľtfrř. \u00a0/'.includes(c)) width += 0.38;
    else width += c !== c.toLowerCase() ? 0.72 : 0.57;
  }
  return width * px;
}

export const escape = (text: string) => text.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);
/** Older generations are drawn with a finer pen. */
export const pen = (generation: number) => [7, 6, 5, 4, 3][generation] ?? 2.25;

export const connector = ({ from: [x1, y1], to: [x2, y2] }: Link) => {
  const middle = (x1 + x2) / 2;
  // A hair of overlap, so that no seam shows between connector and stems.
  return `M${x1 - 0.6} ${y1}H${x1}C${middle} ${y1} ${middle} ${y2} ${x2} ${y2}H${x2 + 0.6}`;
};

export interface Chart {
  html: string;
  width: number;
  height: number;
  /** Middle of the line of everybody on the chart, by position. */
  places: Map<string, { id: string; x: number; y: number }>;
  legend: { ink: Ink; id: string; name: string }[];
  uncertain: boolean;
}

/** `href` leads to a person. */
export function chart(people: Members, root: string, unfolded: Set<string>, href: (id: string) => string): Chart {
  const at = new Map<string, string>();
  const certainty = new Map<string, Certainty | undefined>();
  const walk = (id: string, key: string) => {
    at.set(key, id);
    if (key.length >= MAX_GENERATIONS) return;
    couple(people, id).forEach((parent, n) => {
      if (!parent) return;
      const next = key + 'fm'[n];
      certainty.set(next, people[id].parents!.find((p) => p.person === parent && !p.parentage)!.certainty);
      walk(parent, next);
    });
  };
  walk(root, '');
  const proven = (key: string) => [...key].every((_, n) => sure(certainty.get(key.slice(0, n + 1))));

  const cards = new Map<string, Card>();
  for (const [key, id] of at) {
    const kin = besideCard(people, at, key);
    const inside = count(kin);
    const open = inside > 0 && unfolded.has(id);
    cards.set(key, { inside, open, proven: proven(key), rows: open ? rows(people, kin, inkOf(key), unfolded, [id]) : [] });
  }
  const name = (id: string) => people[id].name ?? t.living;
  const size = (key: string, id: string): Size => {
    const card = cards.get(key)!;
    const fold = (inside: number) => (inside ? FOLD : 0);
    const own = Math.max(textWidth(name(id), 19), textWidth(people[id].dates ?? '', 15)) + fold(card.inside) + 6;
    const wide = card.rows.map((r) => rowLeft(r.depth) + textWidth(r.relation, 15) + textWidth(name(r.id), 16) + textWidth(people[r.id].years ?? '', 15) + 20 + fold(r.inside));
    return { width: Math.max(90, own, ...wide), above: ABOVE, below: card.rows.length ? rowTop(card.rows.length) - ABOVE : BELOW };
  };
  const plan = layout(root, (id) => couple(people, id), size, 26, 72);

  const words = (id: string, dates?: string) => {
    const text = `<span class="name">${escape(name(id))}</span><span class="dates">${escape(dates ?? '')}</span>`;
    return people[id].name ? `<a href="${href(id)}">${text}</a>` : `<span class="nobody">${text}</span>`;
  };
  const fold = (id: string, { inside, open }: { inside: number; open: boolean }) => {
    if (!inside) return '';
    const label = escape(t.unfold(open, inside, name(id)));
    return `<button class="fold" data-fold="${id}" aria-expanded="${open}" aria-label="${label}" title="${label}">${open ? '−' : `+${inside}`}</button>`;
  };
  const seen = new Set<string>();
  /** The first place where somebody stands is the one links lead to. */
  const anchor = (id: string) => (seen.has(id) ? '' : (seen.add(id), ` id="${id.toLowerCase()}"`));
  const doubtful = (yes: boolean) => (yes ? ' doubtful' : '');

  const nodes = [...plan.nodes].sort((a, b) => a.generation - b.generation || a.axis - b.axis);
  let twigs = '';
  let html = '';
  for (const node of nodes) {
    const card = cards.get(node.key)!;
    const top = node.axis - ABOVE;
    html += `<div class="card ink-${inkOf(node.key)}${node.key ? '' : ' first'}"${anchor(node.id)} style="left:${node.x}px;top:${top}px">${words(node.id, people[node.id].dates)}${fold(node.id, card)}</div>`;
    card.rows.forEach((row, n) => {
      const x = node.x + rowLeft(row.depth);
      html += `<div class="row ink-${row.ink}"${anchor(row.id)} style="left:${x}px;top:${top + rowTop(n)}px"><span class="relation">${escape(row.relation)}</span>${words(row.id, people[row.id].years)}${fold(row.id, row)}</div>`;
      const from = row.parent === undefined ? rowTop(0) - 6 : rowTop(row.parent) + ROW - 5;
      twigs += `<path class="twig ink-${row.ink}${row.certain ? '' : ' dashed'}" d="M${x - 14} ${top + from}V${top + rowTop(n) + ROW / 2}h10"/>`;
    });
  }
  const links = plan.links.map((link) => {
    const dashed = sure(certainty.get(link.parent)) ? '' : ' dashed';
    return `<path class="ink-${inkOf(link.parent)}${doubtful(!proven(link.parent.slice(0, -1)))}${dashed}" stroke-width="${pen(link.parent.length)}" d="${connector(link)}"/>`;
  });
  const stems = nodes.map((n) => `<path class="ink-${inkOf(n.key)}${doubtful(!cards.get(n.key)!.proven)}" stroke-width="${pen(n.generation)}" d="M${n.x} ${n.axis}H${n.end}"/>`);
  const headings = plan.columns.slice(1).map(({ x, width }, n) => `<span style="--x:${x}px;--w:${width + 60}px">${escape(t.generation(n + 1))}</span>`);
  return {
    html: `<div class="generations" aria-hidden="true">${headings.join('')}</div><div class="sheet"><div class="drawing"><svg class="lines" width="${plan.width}" height="${plan.height}" aria-hidden="true">${twigs}${links.join('')}${stems.join('')}</svg>${html}</div></div>`,
    width: plan.width,
    height: plan.height,
    places: new Map(nodes.map((n) => [n.key, { id: n.id, x: n.x, y: n.axis }])),
    legend: ['ff', 'fm', 'mf', 'mm'].filter((key) => at.has(key)).map((key) => ({ ink: inkOf(key), id: at.get(key)!, name: name(at.get(key)!) })),
    uncertain: [...certainty.values()].some((c) => !sure(c)) || [...cards.values()].some((c) => c.rows.some((r) => !r.certain)),
  };
}
