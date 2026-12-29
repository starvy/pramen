/** Data format 1, as `pramen site` writes it. The README explains every field. */

export type Certainty = 'certain' | 'probable' | 'possible' | 'refuted';
export type Sex = 'male' | 'female';
export type Parentage = 'adoptive' | 'step' | 'foster';
/** `1812-10-19`, `1706-09`, `1887`, `about 1768`, `before 1650`, `after 1700`, `1567/1840` */
export type HistoricalDate = string;

export interface Site { format: number; title: string; language: string; root: string; updated: string }

export interface Image { src: string; width: number; height: number; small?: Image }

export interface Parent { person: string; claim?: string; certainty?: Certainty; parentage?: Parentage }

export interface Person {
  id: string;
  /** Missing for somebody who may be alive. */
  name?: string;
  surname?: string;
  living?: boolean;
  sex?: Sex;
  variants?: string[];
  note?: string;
  born?: HistoricalDate;
  died?: HistoricalDate;
  parents?: Parent[];
  children?: string[];
  partners?: string[];
  claims?: string[];
  records?: string[];
  photos?: string[];
  stories?: string[];
  questions?: string[];
}

export type ClaimKind =
  | 'birth' | 'baptism' | 'name' | 'marriage' | 'divorce' | 'death' | 'burial'
  | 'parent' | 'partner' | 'origin' | 'residence' | 'occupation' | 'military' | 'event';

export interface Claim {
  id: string;
  person: string;
  kind: ClaimKind;
  other?: string;
  value?: string;
  date?: HistoricalDate;
  place?: string;
  house?: string;
  parentage?: Parentage;
  name_type?: 'birth' | 'married' | 'farm' | 'religious' | 'changed' | 'nickname' | 'script';
  certainty: Certainty;
  records?: string[];
  /** It rests on something the family keeps for itself. */
  kept?: boolean;
  note?: string;
}

export interface Mention { name: string; role?: string; person?: string; detail?: string }

export type RecordKind =
  | 'birth' | 'marriage' | 'death' | 'census' | 'land' | 'military' | 'tax' | 'court' | 'probate'
  | 'migration' | 'directory' | 'newspaper' | 'index' | 'photo' | 'letter' | 'testimony' | 'report' | 'other';

export interface SourceRecord {
  id: string;
  source: string;
  kind: RecordKind;
  title: string;
  date?: HistoricalDate;
  date_text?: string;
  page?: string;
  url?: string;
  language?: string;
  transcription?: string;
  translations?: Record<string, string>;
  summary?: string;
  doubts?: string;
  people?: Mention[];
  images?: Image[];
  claims?: string[];
  stories?: string[];
}

export interface Source {
  id: string;
  title: string;
  quality: 'original' | 'secondary' | 'oral';
  repository?: string;
  call_number?: string;
  url?: string;
  rights?: string;
  date?: HistoricalDate;
  places?: string[];
  note?: string;
  records?: string[];
}

export interface Place {
  id: string;
  name: string;
  kind?: string;
  within?: string;
  variants?: string[];
  at?: [number, number];
  note?: string;
  claims?: string[];
}

export interface Photo extends Image {
  id: string;
  title: string;
  date?: HistoricalDate;
  place?: string;
  people?: { person: string; region?: string }[];
  source?: string;
  rights?: string;
  note?: string;
}

/** `data/journey.json`: where people lived, as far as it is known. */
export interface Stay { person: string; place: string; from: number; to: number }
/** From the last year in the old place to the first in the new one. */
export interface Move { people: string[]; from: string; to: string; after: number; by: number }
export interface Event { kind: 'birth' | 'marriage' | 'death'; year: number; date: HistoricalDate; place: string; people: string[] }
export interface Journey { stays: Stay[]; moves: Move[]; events: Event[] }

/** `data/land.json`: what lies under the map, in units of the plane from `origin`. */
export interface Landscape {
  origin: [number, number];
  sheets: { image: string; x: number; y: number; width: number; height: number }[];
  rivers: { name: string; width: number; path: string; label?: [x: number, y: number, angle: number] }[];
  towns: { name: string; x: number; y: number; rank: number }[];
}

export interface Story { id: string; title: string; language?: string; text: string; people?: string[] }

export interface Lookup { sought: string; outcome: 'found' | 'not_found' | 'inconclusive'; source?: string; note?: string }

export interface Question {
  id: string;
  title: string;
  status: 'open' | 'resolved' | 'abandoned';
  text?: string;
  people?: string[];
  for?: string[];
  against?: string[];
  next?: string[];
  answer?: string;
  lookups?: Lookup[];
}
