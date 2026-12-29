import { t } from './i18n/index.ts';
import type { HistoricalDate } from './types.ts';

type Kind = 'on' | 'about' | 'before' | 'after' | 'between';
interface Day { year: number; month?: number; day?: number }

const day = (text: string): Day => {
  const [year, month, day] = text.split('-').map(Number);
  return { year, month, day };
};

function parse(date: HistoricalDate): { kind: Kind; from: Day; to?: Day } {
  if (date.includes('/')) {
    const [from, to] = date.split('/');
    return { kind: 'between', from: day(from), to: day(to) };
  }
  const [word, rest] = date.split(' ');
  return rest ? { kind: word as Kind, from: day(rest) } : { kind: 'on', from: day(word) };
}

/** `19 October 1812`, `about 1768`, `between 1567 and 1840` */
export function long(date: HistoricalDate): string {
  const { kind, from, to } = parse(date);
  return t.date(kind, t.day(from.year, from.month, from.day), to && t.day(to.year, to.month, to.day));
}

export const year = (date: HistoricalDate): number => parse(date).from.year;

/** `1812`, `~1768`, `<1650`, `>1700`, `1567/1840` */
function short(date: HistoricalDate): string {
  const { kind, from, to } = parse(date);
  const sign = { on: '', about: '~', before: '<', after: '>', between: '' }[kind];
  return `${sign}${from.year}${to ? `/${to.year}` : ''}`;
}

/** `1812–1884`, `born about 1768`; empty if nothing is known. */
export function years({ born, died }: { born?: HistoricalDate; died?: HistoricalDate }): string {
  if (born && died) return `${short(born)}–${short(died)}`;
  const known = born ?? died;
  if (!known) return '';
  const { kind, from, to } = parse(known);
  return `${born ? t.born : t.died} ${t.date(kind, `${from.year}`, to && `${to.year}`)}`;
}

/** `19 October 1812 – 20 January 1884`, `born 1768` */
export function lifespan(p: { born?: HistoricalDate; died?: HistoricalDate }): string {
  if (p.born && p.died) return `${long(p.born)} – ${long(p.died)}`;
  if (p.born) return `${t.born} ${long(p.born)}`;
  return p.died ? `${t.died} ${long(p.died)}` : '';
}

/** Order in time; what has no date comes last. */
export function order(date?: HistoricalDate): number {
  if (!date) return Infinity;
  const { kind, from } = parse(date);
  const shift = { on: 0, about: 0, before: -1, after: 1, between: 0 }[kind];
  return (from.year + shift) * 10000 + (from.month ?? 0) * 100 + (from.day ?? 0);
}
