/** The data of the family, by id, with what the pages have in common. */
import claimList from '../data/claims.json';
import journeyData from '../data/journey.json';
import personList from '../data/people.json';
import photoList from '../data/photos.json';
import placeList from '../data/places.json';
import questionList from '../data/questions.json';
import recordList from '../data/records.json';
import site from '../data/site.json';
import sourceList from '../data/sources.json';
import storyList from '../data/stories.json';
import settings from '../settings.json';
import template from '../template.json';
import { lifespan, order, years } from './dates.ts';
import { lang, t } from './i18n/index.ts';
import { couple, inkOf, type Ink, type Members } from './tree.ts';
import type { Claim, Journey, Person, Photo, Place, Question, Source, SourceRecord, Story } from './types.ts';

if (!template.formats.includes(site.format)) {
  throw new Error(`The data is in format ${site.format}, but this template reads ${template.formats.join(', ')}. The README of a new website describes the new format.`);
}

/** Ids are unique across all kinds: `P1`, `R7`. */
const index = <T extends { id: string }>(list: unknown) => new Map((list as T[]).map((item) => [item.id, item]));
export const people = index<Person>(personList);
export const claims = index<Claim>(claimList);
export const records = index<SourceRecord>(recordList);
export const sources = index<Source>(sourceList);
export const places = index<Place>(placeList);
export const photos = index<Photo>(photoList);
export const stories = index<Story>(storyList);
export const questions = index<Question>(questionList);
export const journey = journeyData as unknown as Journey;

export const title = settings.title || site.title || t.title;
export const root = site.root;
export const updated = site.updated;
/** People with a name. */
export const named = [...people.values()].filter((p) => p.name);
/** Everything in `ids` that is there. */
export const pick = <T>(map: Map<string, T>, ids: string[] = []) => ids.map((id) => map.get(id)).filter((x) => x !== undefined);

const base = import.meta.env.BASE_URL.replace(/\/?$/, '/');
export const url = (path = '') => base + path;
export const media = (src: string) => url(`media/${src}`);

/** The page an id has; claims are shown with their person. */
export function link(id: string): string | undefined {
  const slug = id.toLowerCase();
  if (people.get(id)?.name) return url(`people/${slug}/`);
  if (records.has(id)) return url(`records/${slug}/`);
  if (sources.has(id)) return url(`records/#${slug}`);
  if (places.has(id)) return url(`places/${slug}/`);
  if (stories.has(id)) return url(`stories/${slug}/`);
  if (questions.has(id)) return url(`research/#${slug}`);
  const claim = claims.get(id);
  return claim && link(claim.person) && `${link(claim.person)}#${slug}`;
}

/** What to call something in a list. */
export function label(id: string): string {
  const claim = claims.get(id);
  if (claim) return `${label(claim.person)}: ${t.claim[claim.kind]}`;
  const place = places.get(id);
  if (place) return place.name;
  if (people.has(id)) return people.get(id)!.name ?? t.living;
  return (records.get(id) ?? sources.get(id) ?? stories.get(id) ?? questions.get(id) ?? photos.get(id))?.title ?? '';
}

export const inOrder = (ids: string[] = []) => pick(claims, ids).sort((a, b) => order(a.date) - order(b.date));

export const collator = new Intl.Collator(lang);
export const surname = (p: Person) => p.surname || p.name!.split(/\s+/).at(-1)!;

/** `Lhota, Kunov, Bohemia` */
export function placePath(id: string): string {
  const names: string[] = [];
  for (let at = places.get(id); at && names.length < 12; at = at.within ? places.get(at.within) : undefined) names.push(at.name);
  return names.join(', ');
}

/** What the tree needs, for the build and for the browser. */
export const members: Members = Object.fromEntries([...people.values()].map((p) => [p.id, {
  name: p.name,
  sex: p.sex,
  dates: lifespan(p) || undefined,
  years: years(p) || undefined,
  parents: p.parents?.map(({ person, certainty, parentage }) => ({ person, certainty, parentage })),
  children: p.children,
  partners: p.partners,
}]));

/** Ancestors of the root by id, with their nearest position in the pedigree. */
export const ancestors = new Map<string, string>();
for (let wave: [string, string][] = [[root, '']]; wave.length;) {
  const next: [string, string][] = [];
  for (const [id, key] of wave) {
    if (ancestors.has(id)) continue;
    ancestors.set(id, key);
    couple(members, id).forEach((parent, n) => parent && next.push([parent, key + 'fm'[n]]));
  }
  wave = next;
}

const inks = new Map<string, Ink>();
/** The colour of somebody's branch, the same on every page. Relatives take that of the nearest ancestor. */
export function ink(id: string): Ink {
  const known = inks.get(id);
  if (known) return known;
  const seen = new Set<string>();
  let found: Ink = 'none';
  for (let wave = [id]; wave.length && found === 'none';) {
    const keys = wave.map((p) => ancestors.get(p)).filter((key) => key !== undefined).sort();
    // Both parents on the chart mean their child there, whose ink is that of the father.
    if (keys.length) found = keys.includes('f') && keys.includes('m') ? 'root' : inkOf(keys[0]);
    wave.forEach((p) => seen.add(p));
    wave = wave.flatMap((p) => couple(members, p)).filter((p) => p !== undefined && !seen.has(p)) as string[];
  }
  inks.set(id, found);
  return found;
}
