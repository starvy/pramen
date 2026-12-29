# The website of a family

Made by `pramen site new`. It needs [Node](https://nodejs.org) 22.23 or newer and no server.

```sh
npm ci
npm run dev       # look at it while you change it
npm run check     # finds mistakes in the template
npm run build     # the finished website, in dist
```

Any host for static files can serve `dist`. Nothing is loaded from elsewhere: no fonts, maps or statistics.

After more research, `pramen site update FOLDER` replaces `data` and `public/media`, and nothing else. Do not edit those two; everything else is yours.

## Before you publish

What is on the web can be copied and cannot be taken back.

- pramen lists whom and what it left out whenever it writes the data. Read the list, and then the website. A text like "his grandson in Prague" names nobody, so pramen does not notice it.
- Pictures of files and records are there only if a person has allowed each with `"visible_to": ["public"]`. The `rights` of a source are shown but not judged: check them before you allow its pictures. Texts of records are there without being allowed.
- To take something back, change the project, run `pramen site update`, build, and replace the whole folder on the host.

## Settings

`settings.json`:

| | |
|---|---|
| `title` | Name of the website. Empty: that of the project, unless it names somebody who may be alive. |
| `language` | `en` or `cs`, for menus and dates. Empty: the language of most texts. |
| `base` | Path on the host, such as `/family/`. |
| `index` | `true` lets search engines list the website. This only asks them politely and protects nothing. |

## Changing the design

| | |
|---|---|
| `src/styles/base.css` | Colours and fonts are at the top. `tree.css` is for the tree. |
| `src/i18n` | Every word, one file for each language. To add one, translate `en.ts` and name it in `index.ts`. |
| `src/pages` | One file for each kind of page. |
| `src/tree.ts`, `src/map.ts` | Where everything stands in the tree and on the map. `src/scripts` move it. |
| `src/data.ts` | Reads the data and knows the address of everything. |

Another template is a folder that reads the same data, with any generator. It needs `template.json` with a `name` and the data `formats` it can read; `pramen site new DIR --template FOLDER` copies it without `node_modules`, `dist`, `.astro`, `.git`, `data` and `public/media`. When a new pramen writes a format that a website does not list, it refuses to update it and changes nothing.

Texts come from people and agents who read letters and websites. Show HTML in them as text, and do not load pictures from other addresses.

# Data, format 1

Files in `data`, each a list except `site.json`. `src/types.ts` has the same as types. What is not known is missing, never `null` or empty, except in `site.json`. New optional fields can appear without a new format number, so ignore what you do not know.

- **Ids** (`P1`, `R7`) are unique across all files and stay the same between updates.
- **Dates** are `1812-10-19`, `1706-09`, `1887`, `about 1768`, `before 1650`, `after 1700` or `1567/1840` for between.
- **Certainty** is `certain`, `probable`, `possible` or `refuted`. Always show it.
- **Images** are `{src, width, height, small}`. `src` is a file in `public/media`, at most 1800 pixels; `small` is the same picture with at most 720, and missing if it would not be much smaller.
- **Texts** marked *text* below are Markdown with ids: `[R12]` or `[R12, S3]` cites, `[the miller](P4)` links, `![at the mill](F3)` shows a photo.

**Somebody who may be alive** has only `id`, `living: true`, `parents` and `children`. Their id, `living-1`, changes between updates. They are there only where the tree needs them.

| File | Fields |
|---|---|
| `site.json` | `format`, `title` (may be empty), `language` (may be empty), `root` (person the tree starts from), `updated` |
| `people.json` | `id`, `name`, `surname`, `sex` (`male`, `female`), `variants` (other spellings), `note` (*text*), `born` (or baptised), `died` (or buried), `parents`, `children` (oldest first), `partners`, and ids of `claims` (also those where they are `other`), `records`, `photos`, `stories`, `questions` |
| … `parents` | Best supported first: `person`, `claim`, `certainty`, `parentage` (`adoptive`, `step`, `foster`; missing for birth). Only `person` if either of the two may be alive. |
| `claims.json` | `id`, `person`, `kind`, `certainty`, `other` (second person), `value`, `date`, `place`, `house`, `parentage`, `name_type`, `records` (evidence), `kept` (it rests on something the family keeps for itself; say so instead of calling it unproven), `note` (*text*, the reasoning) |
| `records.json` | `id`, `source`, `kind`, `title`, `date`, `date_text` (as written), `page`, `url`, `language`, `transcription`, `translations` (by language), `summary` (*text*), `doubts` (*text*), `people` (`name` as written, `role`, `person`, `detail`), `images`, and ids of `claims`, `stories` |
| `sources.json` | `id`, `title`, `quality` (`original`, `secondary`, `oral`), `repository`, `call_number`, `url`, `rights`, `date`, `places`, `note` (*text*), `records` (in order of time) |
| `places.json` | `id`, `name`, `kind`, `within` (larger place), `variants`, `at` (latitude, longitude), `note` (*text*), `claims` |
| `photos.json` | An image with `id`, `title`, `date`, `place`, `people` (`person`, `region` as `x,y,width,height` in parts of the picture), `source`, `rights`, `note` (*text*) |
| `stories.json` | `id`, `title`, `language`, `text` (*text*), `people` |
| `journey.json` | `stays` (`person`, `place`, `from`, `to`: years), `moves` (`people`, `from`, `to`: places; `after`, `by`: years), `events` (`kind`, `year`, `date`, `place`, `people`); worked out from the claims |
| `land.json` | What lies under the map, or `null`: `origin`, `sheets` (`image` in `public/media/map`), `rivers`, `towns`. Units are those of Web Mercator at zoom level 10, counted from `origin` |
| `questions.json` | `id`, `title`, `status` (`open`, `resolved`, `abandoned`), `text` (*text*), `people`, `for` and `against` (records), `next` (steps), `answer` (*text*), `lookups` (`sought`, `outcome`: `found`, `not_found`, `inconclusive`; `source`, `note`) |

Kinds of claims: `birth`, `baptism`, `name`, `marriage`, `divorce`, `death`, `burial`, `parent`, `partner`, `origin`, `residence`, `occupation`, `military`, `event`. Kinds of records and types of names are in `src/types.ts`.
