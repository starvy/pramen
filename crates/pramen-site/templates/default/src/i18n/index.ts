import site from '../../data/site.json';
import settings from '../../settings.json';
import { cs } from './cs.ts';
import { en, type Strings } from './en.ts';

/** To add a language, translate `en.ts` and name it here. */
const languages: Record<string, Strings> = { en, cs };

const wanted = settings.language || site.language;
/** Language of the website itself; texts in another one are marked where they stand. */
export const lang = wanted in languages ? wanted : 'en';
export const t = languages[lang];

const names = new Intl.DisplayNames([lang], { type: 'language' });
export function languageName(code: string): string {
  try {
    return names.of(code) ?? code;
  } catch {
    return code;
  }
}
