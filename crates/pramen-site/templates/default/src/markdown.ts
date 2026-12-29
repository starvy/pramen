/**
 * Markdown in which `[R12, S3]` is a citation, `[the miller](P4)` a link and `![at the mill](F3)` a picture.
 *
 * HTML in a text is shown as the text it is and never becomes part of the page, because texts are also
 * written by agents that read letters and websites.
 */
import { Marked, type Token, type Tokens } from 'marked';
import { label, link, media, photos, records } from './data.ts';
import { escape } from './tree.ts';
import type { Photo, RecordKind } from './types.ts';

const LIST = String.raw`[A-Z]\d+(?:\s*,\s*[A-Z]\d+)*`;
const ids = (list: string) => list.split(',').map((id) => id.trim());

/** The first image of a record as a picture. */
function entry(id: string): Photo | undefined {
  const record = records.get(id);
  return record?.images && { ...record.images[0], id, title: record.title, rights: undefined };
}

export interface Text {
  html: string;
  /** What is cited, in the order of the numbers. */
  notes: string[];
}

/** With `notes`, the numbers lead to a list of notes below the text, otherwise straight to what is cited. */
export function markdown(text: string, notes = false): Text {
  const cited: string[] = [];
  return { html: reader(notes, cited).parse(text, { async: false }), notes: cited };
}

export interface Chapter {
  /** Missing for what stands before the first heading. */
  title?: string;
  /** Paragraphs, lists and tables, some followed by the entry of a record. */
  blocks: { html: string; image?: string }[];
}

/** How much the entry of a record tells the reader of a story. The others stay behind their numbers. */
const telling: Partial<Record<RecordKind, number>> = { photo: 0, marriage: 1, birth: 2, death: 3, index: -1, report: -1 };
/** More would interrupt the reading. */
const MOST = 2;

/**
 * A story by chapters. The entry of a record stands once, after the paragraph that cites it first. Whoever
 * placed a picture in a chapter has chosen, so nothing is added there.
 */
export function story(text: string): { chapters: Chapter[]; notes: string[] } {
  const cited: string[] = [];
  const marked = reader(true, cited);
  const chapters: { title?: string; tokens: Token[] }[] = [];
  for (const token of marked.lexer(text)) {
    if (token.type === 'space') continue;
    if (token.type === 'heading') chapters.push({ title: plain(token.text), tokens: [] });
    else if (chapters.length) chapters.at(-1)!.tokens.push(token);
    else chapters.push({ tokens: [token] });
  }
  const placed = (raw: string) => [...raw.matchAll(/!\[[^\]]*\]\(\s*([A-Z]\d+)/g)].map((found) => found[1]);
  const shown = new Set(placed(text));
  return {
    chapters: chapters.map(({ title, tokens }) => {
      const images = new Map<Token, string>();
      if (!tokens.some((token) => placed(token.raw).length)) {
        const found = new Map<string, { token: Token; rank: number }>();
        for (const token of tokens.filter((t) => t.type === 'paragraph')) {
          for (const [, list] of token.raw.matchAll(new RegExp(String.raw`\[(${LIST})\](?!\()`, 'g'))) {
            for (const id of ids(list)) {
              const record = records.get(id);
              const rank = record && (telling[record.kind] ?? 4);
              if (record?.images && rank! >= 0 && !shown.has(id) && !found.has(id)) found.set(id, { token, rank: rank! });
            }
          }
        }
        for (const [id, { token }] of [...found].sort(([, a], [, b]) => a.rank - b.rank)) {
          if (images.size === MOST || images.has(token)) continue;
          images.set(token, id);
          shown.add(id);
        }
      }
      return { title, blocks: tokens.map((token) => ({ html: marked.parser([token]), image: images.get(token) })) };
    }),
    notes: cited,
  };
}

function reader(notes: boolean, cited: string[]): Marked {
  const cite = (id: string) => {
    const href = link(id);
    if (!href) return '';
    if (!cited.includes(id)) cited.push(id);
    const n = cited.indexOf(id) + 1;
    return `<a href="${notes ? `#note-${n}` : href}" title="${escape(label(id))}">${n}</a>`;
  };
  return new Marked({
    extensions: [
      {
        name: 'cite',
        level: 'inline',
        start: (src) => src.search(/\s*\[[A-Z]\d/),
        tokenizer(src) {
          // The number stands right behind the word.
          const found = new RegExp(String.raw`^\s*\[(${LIST})\](?!\()`).exec(src);
          return found ? { type: 'cite', raw: found[0], ids: ids(found[1]) } : undefined;
        },
        renderer: (token) => {
          const links = (token.ids as string[]).map(cite).filter(Boolean);
          return links.length ? `<sup class="cite">${links.join(' ')}</sup>` : '';
        },
      },
      {
        name: 'about',
        level: 'inline',
        start: (src) => src.search(/!?\[[^\]]*\]\(\s*[A-Z]\d/),
        tokenizer(src) {
          const found = new RegExp(String.raw`^(!?)\[([^\]]*)\]\(\s*(${LIST})\s*\)`).exec(src);
          if (!found) return undefined;
          return { type: 'about', raw: found[0], picture: found[1] === '!', id: ids(found[3])[0], text: found[2], tokens: this.lexer.inlineTokens(found[2]) };
        },
        renderer(token) {
          const inside = this.parser.parseInline(token.tokens!);
          const photo = token.picture && (photos.get(token.id) ?? entry(token.id));
          if (photo) {
            const { src, width, height, small } = photo;
            const set = small ? ` srcset="${media(small.src)} ${small.width}w, ${media(src)} ${width}w" sizes="(min-width: 48rem) 42rem, 100vw"` : '';
            const rights = photo.rights ? ` <span class="rights">${escape(photo.rights)}</span>` : '';
            return `<span class="picture"><a href="${media(src)}"><img src="${media(src)}"${set} width="${width}" height="${height}" alt="${escape(token.text || photo.title)}" loading="lazy"></a><span class="caption">${inside || escape(photo.title)}${rights}</span></span>`;
          }
          const href = link(token.id);
          return href && !token.picture ? `<a href="${href}">${inside}</a>` : inside;
        },
      },
    ],
    tokenizer: {
      // "27. ledna 1773" begins with a date, not with a list.
      list: (src) => (/^ {0,3}\d/.test(src) && !/^ {0,3}1[.)] [^]*\n {0,3}2[.)] /.test(src) ? undefined : false),
    },
    renderer: {
      html: ({ text }: Tokens.HTML | Tokens.Tag) => escape(text),
      heading({ tokens }) { return `<h2>${this.parser.parseInline(tokens)}</h2>`; },
      link({ href, tokens }) {
        const inside = this.parser.parseInline(tokens);
        return /^https?:\/\//.test(href) ? `<a href="${escape(href)}" rel="noopener">${inside}</a>` : inside;
      },
      // A picture from elsewhere would tell its server who reads this.
      image: ({ text }) => escape(text),
    },
  });
}

/** The first words of a text, without citations and marks. */
export function teaser(text: string, length = 220): string {
  const first = text.split(/\n\s*\n/).find((p) => !/^\s*(#|!\[|>|[-*] )/.test(p)) ?? '';
  const words = plain(first);
  return words.length > length ? `${words.slice(0, words.lastIndexOf(' ', length))}…` : words;
}

/** Without citations and marks. */
function plain(text: string): string {
  return text
    .replace(new RegExp(String.raw`\s*\[${LIST}\](?!\()`, 'g'), '')
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/[*_`]/g, '')
    .replace(/\s+/g, ' ')
    .trim();
}

