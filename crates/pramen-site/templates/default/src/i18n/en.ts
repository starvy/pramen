import type { Certainty, Claim, Lookup, Parentage, RecordKind, Sex, Source } from '../types.ts';

const months = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
const parent = { male: 'father', female: 'mother', unknown: 'parent' };
const by = (sex: Sex | undefined, male: string, female: string, unknown: string) => ({ male, female, unknown })[sex ?? 'unknown'];

/** Every word the website says. A translation has to have the same shape. */
export const en = {
  title: 'Family tree',
  skip: 'Skip to content',
  menu: 'Sections',
  tree: 'Tree',
  stories: 'Stories',
  people: 'People',
  records: 'Records',
  gallery: 'Gallery',
  galleryLead: 'The entries themselves, as they stand in the old books. Each leads to what it says.',
  galleryPart: { photo: 'Pictures', birth: 'Births and baptisms', marriage: 'Marriages', death: 'Deaths', other: 'Other records' },
  places: 'Places',
  research: 'Research',
  about: 'How to read this website',
  updated: 'Updated',
  notFound: 'This page does not exist',
  notFoundHelp: 'It may have been moved, or taken away for the sake of somebody who is alive.',
  home: 'Back to the beginning',

  living: 'living person',
  born: 'born',
  died: 'died',
  day: (year: number, month?: number, day?: number) => [day, month && months[month - 1], year].filter(Boolean).join('\u00a0'),
  date: (kind: 'on' | 'about' | 'before' | 'after' | 'between', from: string, to?: string) =>
    kind === 'on' ? from : kind === 'between' ? `between ${from} and ${to}` : `${kind} ${from}`,

  // home
  span: (from: number, to: number) => `${from} to ${to}`,
  summary: (people: number, records: number) => `${people} ancestors and relatives, each statement with the record it comes from. ${records} records so far.`,
  openTree: 'Open the tree',
  oldest: 'Oldest known',
  openQuestions: 'What we do not know yet',
  allQuestions: 'All questions',
  allStories: 'All stories',

  // tree
  treeLabel: 'Ancestors, generation by generation from left to right',
  treeOf: (name: string) => `Ancestors of ${name}`,
  zoomIn: 'Zoom in',
  close: 'Close',
  ownPage: 'Open as a page',
  zoomOut: 'Zoom out',
  reset: 'Back to the start',
  unfold: (open: boolean, count: number, name: string) => open ? `Hide the relatives of ${name}` : `Show ${count} relatives of ${name}`,
  generation: (n: number) => n === 1 ? 'Parents' : n === 2 ? 'Grandparents' : n === 3 ? 'Great-grandparents' : `${n - 2}× great-grandparents`,
  ancestor: (n: number, sex?: Sex) => {
    const word = parent[sex ?? 'unknown'];
    return n === 1 ? word : n === 2 ? `grand${word}` : n === 3 ? `great-grand${word}` : `${n - 2}× great-grand${word}`;
  },
  sibling: (sex?: Sex) => by(sex, 'brother', 'sister', 'sibling'),
  partner: (sex?: Sex) => by(sex, 'husband', 'wife', 'partner'),
  child: (sex?: Sex, how?: Parentage) => `${how ? `${{ adoptive: 'adopted', step: 'step', foster: 'foster' }[how]} ` : ''}${by(sex, 'son', 'daughter', 'child')}`,

  // person
  find: 'Find a person',
  findHint: 'Name, place or year',
  found: (n: number) => (n === 1 ? '1 person' : `${n} people`),
  root: 'The tree starts here',
  showInTree: 'Show in the tree',
  showAncestors: 'Show the ancestors',
  alsoWritten: 'Also written',
  life: 'Life',
  family: 'Family',
  parents: 'Parents',
  siblings: 'Siblings',
  partners: 'Partners',
  children: 'Children',
  childrenWith: (name: string) => `Children with ${name}`,
  otherChildren: 'Other children',
  parentage: { adoptive: 'by adoption', step: 'step', foster: 'foster' } as Record<Parentage, string>,
  unknown: 'not known',
  nothing: 'Nothing but the name is known so far.',
  refuted: 'Ruled out',
  pictures: 'Pictures',
  inRecords: 'Named in records',
  inStories: 'Stories',
  inQuestions: 'Open questions',
  claim: {
    birth: 'Born', baptism: 'Baptised', name: 'Name', marriage: 'Married', divorce: 'Divorced', death: 'Died', burial: 'Buried',
    parent: 'Parent', partner: 'Partner', origin: 'From', residence: 'Lived', occupation: 'Work', military: 'Service', event: 'Event',
  } as Record<Claim['kind'], string>,
  nameType: {
    birth: 'at birth', married: 'married name', farm: 'name of the farm', religious: 'religious name', changed: 'changed name', nickname: 'nickname', script: 'in another script',
  } as Record<NonNullable<Claim['name_type']>, string>,
  house: (house: string) => (/^\d/.test(house) ? `no.\u00a0${house}` : house),
  certainty: { certain: 'certain', probable: 'probable', possible: 'possible', refuted: 'ruled out' } as Record<Certainty, string>,
  uncertainLink: (how: string) => `Link not certain: ${how}`,
  certaintyHelp: {
    certain: 'Read in a record that leaves no reasonable doubt about whom it concerns.',
    probable: 'Likely, but no original record proves it.',
    possible: 'An inference or a guess. It may well turn out to be wrong.',
    refuted: 'Contradicted by better evidence. It is kept, so that nobody believes it again.',
  } as Record<Certainty, string>,

  kept: 'The family keeps the record of this.',

  // stories
  chapters: 'Chapters',
  noStories: 'No stories yet.',
  restsOn: 'What this rests on',
  inThisStory: 'People in this story',

  // records
  recordsLead: 'Registers, books and memories that everything else rests on.',
  noRecords: 'No records yet.',
  record: {
    birth: 'Birth register', marriage: 'Marriage register', death: 'Death register', census: 'Census', land: 'Land book', military: 'Military record',
    tax: 'Tax list', court: 'Court record', probate: 'Will or probate', migration: 'Migration record', directory: 'Directory', newspaper: 'Newspaper',
    index: 'Index', photo: 'Photograph', letter: 'Letter', testimony: 'Family memory', report: 'Report', other: 'Record',
  } as Record<RecordKind, string>,
  /** The part somebody plays in a record. The project has them in English, such as `godmother's husband`. */
  role: (role: string): string => role,
  quality: { original: 'original record', secondary: 'somebody else’s work', oral: 'told, not written down' } as Record<Source['quality'], string>,
  asWritten: 'As written',
  writtenDate: (text: string) => `written “${text}”`,
  translation: (language: string) => `In ${language}`,
  inPlainWords: 'In plain words',
  doubts: 'Doubts',
  named: 'People named in it',
  usedFor: 'Used for',
  source: 'Source',
  openArchive: 'Open in the archive',
  openImage: 'Open the image at full size',
  imageOf: (title: string) => `Image of the entry: ${title}`,

  // places
  placesLead: 'Where the family was born, lived and died.',
  map: 'Map',
  mapLabel: 'Where the family lived. Drag to move, scroll to zoom, space to play.',
  mapCredit: 'Heights: Terrain Tiles. Rivers and towns:',
  play: 'Play',
  pause: 'Pause',
  follow: 'Follow the family',
  wholeMap: 'All places',
  year: 'Year',
  and: 'and',
  km: (n: number) => `${n} km`,
  noPlaces: 'No places yet.',
  happened: 'What happened here',
  olderNames: 'Also called',
  openMap: 'Show on OpenStreetMap',
  events: (n: number) => (n === 1 ? '1 event' : `${n} events`),
  placesInside: 'Places in it',
  // Kinds are free text; others are shown as they are.
  placeKind: { village: 'village', town: 'town', city: 'city', parish: 'parish', district: 'district', county: 'county', region: 'region', country: 'country' } as Record<string, string>,

  // research
  researchLead: 'What is not certain, what speaks for and against it, and where to look next.',
  noQuestions: 'No questions at the moment.',
  resolved: 'Answered',
  abandoned: 'given up',
  for: 'For',
  against: 'Against',
  nothingYet: 'Nothing yet',
  next: 'Where to look next',
  searched: 'Already searched',
  outcome: { found: 'found', not_found: 'not there', inconclusive: 'unclear' } as Record<Lookup['outcome'], string>,
  answer: 'Answer',

  // about
  certaintyTitle: 'How certain something is',
  certaintyLead: 'Every statement carries the researcher’s judgement and leads to the records it rests on.',
  linesTitle: 'Colours',
  linesText: 'Each of the four lines of grandparents has its own colour, on every page. A dashed line in the tree is a link between parent and child that is not certain, and everybody beyond it is drawn paler.',
  livingTitle: 'People who are alive',
  livingText: 'Whoever may still be alive is not named here. If the tree needs them to hold together, it says only “living person”. Records, pictures and stories that concern them are left out.',
  madeWith: 'The research is kept in pramen, a genealogy engine that ties every statement to its evidence.',
};

export type Strings = typeof en;
