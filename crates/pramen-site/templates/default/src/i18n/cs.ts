import type { Sex } from '../types.ts';
import type { Strings } from './en.ts';

const months = ['leden', 'únor', 'březen', 'duben', 'květen', 'červen', 'červenec', 'srpen', 'září', 'říjen', 'listopad', 'prosinec'];
const by = (sex: Sex | undefined, male: string, female: string, unknown: string) => ({ male, female, unknown })[sex ?? 'unknown'];
/** 1 záznam, 2 záznamy, 5 záznamů */
const count = (n: number, one: string, few: string, many: string) => `${n}\u00a0${n === 1 ? one : n > 1 && n < 5 ? few : many}`;

export const cs: Strings = {
  title: 'Rodokmen',
  skip: 'Přejít na obsah',
  menu: 'Oddíly',
  tree: 'Strom',
  stories: 'Příběhy',
  people: 'Lidé',
  records: 'Prameny',
  gallery: 'Galerie',
  galleryLead: 'Zápisy tak, jak stojí ve starých knihách. Každý vede k tomu, co se v něm píše.',
  galleryPart: { photo: 'Obrázky', birth: 'Narození a křty', marriage: 'Svatby', death: 'Úmrtí', other: 'Další záznamy' },
  places: 'Místa',
  research: 'Bádání',
  about: 'Jak tento web číst',
  updated: 'Aktualizováno',
  notFound: 'Tato stránka neexistuje',
  notFoundHelp: 'Možná byla přesunuta, nebo odstraněna kvůli někomu, kdo žije.',
  home: 'Zpět na začátek',

  living: 'žijící osoba',
  born: '*',
  died: '†',
  day: (year, month, day) => (day && month ? `${day}.\u00a0${month}.\u00a0${year}` : month ? `${months[month - 1]} ${year}` : `${year}`),
  date: (kind, from, to) =>
    ({ on: from, about: `asi ${from}`, before: `před ${from}`, after: `po ${from}`, between: `mezi ${from} a ${to}` })[kind],

  span: (from, to) => `${from} až ${to}`,
  summary: (people, records) => `${count(people, 'předek a příbuzný', 'předci a příbuzní', 'předků a příbuzných')}, každý údaj se záznamem, ze kterého pochází. Zatím ${count(records, 'záznam', 'záznamy', 'záznamů')}.`,
  openTree: 'Otevřít strom',
  oldest: 'Nejstarší známí',
  openQuestions: 'Co ještě nevíme',
  allQuestions: 'Všechny otázky',
  allStories: 'Všechny příběhy',

  treeLabel: 'Předci po generacích zleva doprava',
  treeOf: (name) => `Předci: ${name}`,
  zoomIn: 'Přiblížit',
  close: 'Zavřít',
  ownPage: 'Otevřít jako stránku',
  zoomOut: 'Oddálit',
  reset: 'Zpět na začátek',
  unfold: (open, n, name) => (open ? `Skrýt příbuzné: ${name}` : `Zobrazit příbuzné (${n}): ${name}`),
  generation: (n) => (n === 1 ? 'Rodiče' : n === 2 ? 'Prarodiče' : n === 3 ? 'Praprarodiče' : `${n}. generace`),
  ancestor: (n, sex) => {
    if (n === 1) return by(sex, 'otec', 'matka', 'rodič');
    const word = by(sex, 'dědeček', 'babička', 'prarodič');
    return n < 5 ? 'pra'.repeat(n - 2) + word : `${n - 2}× pra${word}`;
  },
  sibling: (sex) => by(sex, 'bratr', 'sestra', 'sourozenec'),
  partner: (sex) => by(sex, 'manžel', 'manželka', 'partner'),
  child: (sex, how) => {
    const word = by(sex, 'syn', 'dcera', 'dítě');
    return how === 'foster' ? `${word} v pěstounské péči` : how ? `${{ adoptive: 'adoptivní', step: 'nevlastní' }[how]} ${word}` : word;
  },

  find: 'Najít člověka',
  findHint: 'Jméno, místo nebo rok',
  found: (n) => count(n, 'člověk', 'lidé', 'lidí'),
  root: 'Tady strom začíná',
  showInTree: 'Ukázat ve stromu',
  showAncestors: 'Ukázat předky',
  alsoWritten: 'Psáno také',
  life: 'Život',
  family: 'Rodina',
  parents: 'Rodiče',
  siblings: 'Sourozenci',
  partners: 'Partneři',
  children: 'Děti',
  childrenWith: (name) => `Děti, druhý rodič ${name}`,
  otherChildren: 'Další děti',
  parentage: { adoptive: 'adoptivní', step: 'nevlastní', foster: 'pěstoun' },
  unknown: 'neznáme',
  nothing: 'Zatím známe jen jméno.',
  refuted: 'Vyvráceno',
  pictures: 'Snímky',
  inRecords: 'Zmínky v záznamech',
  inStories: 'Příběhy',
  inQuestions: 'Otevřené otázky',
  claim: {
    birth: 'Narození', baptism: 'Křest', name: 'Jméno', marriage: 'Svatba', divorce: 'Rozvod', death: 'Úmrtí', burial: 'Pohřeb',
    parent: 'Rodič', partner: 'Partner', origin: 'Původ', residence: 'Bydliště', occupation: 'Povolání', military: 'Služba', event: 'Událost',
  },
  nameType: {
    birth: 'rodné', married: 'po sňatku', farm: 'po chalupě', religious: 'řeholní', changed: 'změněné', nickname: 'přezdívka', script: 'v jiném písmu',
  },
  house: (house) => (/^\d/.test(house) ? `č.\u00a0${house}` : house),
  certainty: { certain: 'jisté', probable: 'pravděpodobné', possible: 'možné', refuted: 'vyvráceno' },
  uncertainLink: (how: string) => `Nejistá vazba: ${how}`,
  certaintyHelp: {
    certain: 'Stojí v záznamu, u kterého není rozumná pochybnost, koho se týká.',
    probable: 'Nejspíš to tak je, ale žádný původní záznam to nedokládá.',
    possible: 'Úvaha nebo odhad. Klidně se může ukázat, že neplatí.',
    refuted: 'Odporuje tomu lepší doklad. Zůstává zapsáno, aby tomu nikdo znovu neuvěřil.',
  },

  kept: 'Doklad má rodina u sebe.',

  chapters: 'Kapitoly',
  noStories: 'Zatím žádné příběhy.',
  restsOn: 'Z čeho text vychází',
  inThisStory: 'Lidé v příběhu',

  recordsLead: 'Matriky, knihy a vzpomínky, na kterých stojí všechno ostatní.',
  noRecords: 'Zatím žádné záznamy.',
  record: {
    birth: 'Matrika narozených', marriage: 'Matrika oddaných', death: 'Matrika zemřelých', census: 'Sčítání lidu', land: 'Pozemková kniha', military: 'Vojenský záznam',
    tax: 'Berní soupis', court: 'Soudní spis', probate: 'Závěť nebo pozůstalost', migration: 'Záznam o stěhování', directory: 'Adresář', newspaper: 'Noviny',
    index: 'Rejstřík', photo: 'Fotografie', letter: 'Dopis', testimony: 'Vzpomínka', report: 'Zpráva', other: 'Záznam',
  },
  role: (role) => {
    const roles: Record<string, string> = {
      child: 'dítě', father: 'otec', mother: 'matka', groom: 'ženich', bride: 'nevěsta', deceased: 'zemřelý', spouse: 'manžel nebo manželka', husband: 'manžel', wife: 'manželka',
      witness: 'svědek', 'best man': 'družba', bridesmaid: 'družička', matron: 'svatební matka', godfather: 'kmotr', godmother: 'kmotra', godparent: 'kmotr nebo kmotra', midwife: 'porodní bába', priest: 'kněz',
      grandfather: 'dědeček', grandmother: 'babička', 'maternal grandfather': 'dědeček z matčiny strany', 'maternal grandmother': 'babička z matčiny strany', 'paternal grandfather': 'dědeček z otcovy strany', 'paternal grandmother': 'babička z otcovy strany',
      'maternal great-grandfather': 'pradědeček z matčiny strany', 'paternal great-grandfather': 'pradědeček z otcovy strany', 'maternal great-grandmother': 'prababička z matčiny strany', 'paternal great-grandmother': 'prababička z otcovy strany',
      son: 'syn', daughter: 'dcera', brother: 'bratr', sister: 'sestra', relative: 'příbuzný', informant: 'oznamovatel', holder: 'držitel', 'previous holder': 'předchozí držitel', buyer: 'kupující', seller: 'prodávající', owner: 'majitel',
      listed: 'uveden v seznamu', subject: 'koho se záznam týká', pictured: 'na snímku', author: 'autor', architect: 'architekt', employer: 'zaměstnavatel', head: 'hlava domácnosti', lodger: 'podnájemník', servant: 'služebná osoba',
    };
    // `godmother's husband`
    const of: Record<string, string> = {
      child: 'dítěte', father: 'otce', mother: 'matky', groom: 'ženicha', bride: 'nevěsty', deceased: 'zemřelého', spouse: 'manžela', witness: 'svědka', bridesmaid: 'družičky', matron: 'svatební matky', godfather: 'kmotra', godmother: 'kmotry', holder: 'držitele', midwife: 'porodní báby',
    };
    const [, whose, who] = /^(.+)'s (.+)$/.exec(role) ?? [];
    return whose && of[whose] && roles[who] ? `${roles[who]} ${of[whose]}` : (roles[role] ?? role);
  },
  quality: { original: 'původní záznam', secondary: 'převzato od někoho jiného', oral: 'vyprávění' },
  asWritten: 'Doslovný přepis',
  writtenDate: (text) => `zapsáno „${text}“`,
  translation: (language) => `Překlad (${language})`,
  inPlainWords: 'Co se tu píše',
  doubts: 'Pochybnosti',
  named: 'Koho záznam jmenuje',
  usedFor: 'Dokládá',
  source: 'Pramen',
  openArchive: 'Otevřít v archivu',
  openImage: 'Otevřít snímek v plné velikosti',
  imageOf: (title) => `Snímek zápisu: ${title}`,

  placesLead: 'Kde se rodina rodila, žila a umírala.',
  map: 'Mapa',
  mapLabel: 'Kde rodina žila. Tažením mapu posunete, kolečkem přiblížíte, mezerníkem přehrajete.',
  mapCredit: 'Výšky: Terrain Tiles. Řeky a města:',
  play: 'Přehrát',
  pause: 'Zastavit',
  follow: 'Sledovat rodinu',
  wholeMap: 'Všechna místa',
  year: 'Rok',
  and: 'a',
  km: (n) => `${n} km`,
  noPlaces: 'Zatím žádná místa.',
  happened: 'Co se tu stalo',
  olderNames: 'Jiné názvy',
  openMap: 'Ukázat na OpenStreetMap',
  events: (n) => count(n, 'událost', 'události', 'událostí'),
  placesInside: 'Místa uvnitř',
  placeKind: { village: 'vesnice', town: 'město', city: 'město', parish: 'farnost', district: 'okres', county: 'okres', region: 'kraj', country: 'země' },

  researchLead: 'Co není jisté, co mluví pro a proti a kde hledat dál.',
  noQuestions: 'Teď tu není žádná otázka.',
  resolved: 'Zodpovězené',
  abandoned: 'odložená',
  for: 'Pro',
  against: 'Proti',
  nothingYet: 'Zatím nic',
  next: 'Kde hledat dál',
  searched: 'Už prohledáno',
  outcome: { found: 'nalezeno', not_found: 'není tam', inconclusive: 'nejasné' },
  answer: 'Odpověď',

  certaintyTitle: 'Jak jistý údaj je',
  certaintyLead: 'Každý údaj nese úsudek badatele a vede k záznamům, ze kterých vychází.',
  linesTitle: 'Barvy',
  linesText: 'Každá ze čtyř linií prarodičů má na všech stránkách svou barvu. Přerušovaná čára ve stromu je vazba mezi rodičem a dítětem, která není jistá, a všichni za ní jsou nakresleni slaběji.',
  livingTitle: 'Žijící lidé',
  livingText: 'Kdo by ještě mohl žít, toho tu nejmenujeme. Kde by se bez něj strom rozpadl, stojí jen „žijící osoba“. Záznamy, snímky a příběhy, které se žijících týkají, na webu nejsou.',
  madeWith: 'Výzkum je uložen v programu pramen, který každý údaj váže na jeho doklady.',
};
