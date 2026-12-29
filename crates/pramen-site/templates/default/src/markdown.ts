/**
 * Markdown in which `[R12, S3]` is a citation, `[the miller](P4)` a link and `![at the mill](F3)` a picture.
 *
 * HTML in a text is shown as the text it is and never becomes part of the page, because texts are also
 * written by agents that read letters and websites.
 */
import { Marked, type Tokens } from 'marked';
import { label, link, media, photos } from './data.ts';
import { escape } from './tree.ts';

const LIST = String.raw`[A-Z]\d+(?:\s*,\s*[A-Z]\d+)*`;
const ids = (list: string) => list.split(',').map((id) => id.trim());

export interface Text {
  html: string;
  /** What is cited, in the order of the numbers. */
  notes: string[];
}

/** With `notes`, the numbers lead to a list of notes below the text, otherwise straight to what is cited. */
export function markdown(text: string, notes = false): Text {
  const cited: string[] = [];
  const cite = (id: string) => {
    const href = link(id);
    if (!href) return '';
    if (!cited.includes(id)) cited.push(id);
    const n = cited.indexOf(id) + 1;
    return `<a href="${notes ? `#note-${n}` : href}" title="${escape(label(id))}">${n}</a>`;
  };
  const marked = new Marked({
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
          const photo = token.picture && photos.get(token.id);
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
  return { html: marked.parse(text, { async: false }), notes: cited };
}

/** The first words of a text, without citations and marks. */
export function teaser(text: string, length = 220): string {
  const first = text.split(/\n\s*\n/).find((p) => !/^\s*(#|!\[|>|[-*] )/.test(p)) ?? '';
  const plain = first
    .replace(new RegExp(String.raw`\s*\[${LIST}\](?!\()`, 'g'), '')
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/[*_`]/g, '')
    .replace(/\s+/g, ' ')
    .trim();
  return plain.length > length ? `${plain.slice(0, plain.lastIndexOf(' ', length))}…` : plain;
}

