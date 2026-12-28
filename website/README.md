# Autoference website

Sources for the public Autoference website, intended for
`autoference.baryonos.org` (project owner decision of 22 December 2026). The
site presents Autoference as a
research engine for hardware, software and settings, with local AI as its first
field of use. Autoference inside Baryon OS is described at
`https://baryonos.org/autoference/`.

## Build

```sh
python3 -B tools/build_website.py           # write website/public
python3 -B tools/build_website.py --check   # confirm the committed pages match the sources
python3 -B -m unittest tests.test_website
```

`src/layout.html` is the page frame, `src/pages/` holds one HTML fragment per
page, and `src/locales/en.json` holds the titles, descriptions and other texts outside
the pages. The page list is in `tools/build_website.py`. The
generator needs only the Python standard library. It is a development tool and
no part of the product.

`website/public` holds generated files only. A build removes every other file
there and prints its name, so an asset must be written by the generator.

## Languages

English is the source. Dutch, German, French and Spanish are prepared; another
language is one more row in `LANGUAGES`. The format is the same as for the
Baryon OS website.

- `src/locales/<lang>.json` holds `{"format": 1, "locale": "nl", "messages":
  {"<key>": {"text": "...", "source": "<hash>", "status": "<status>"}}}` with the
  keys of `en.json`. A `max` there is the longest text that fits.
- `src/locales/<lang>/<page>.html` holds a translated page. Its first line is
  `<!-- source: <hash> status: <status> -->`. Elements and links are those of the
  English page, and links keep the English address; the generator adds the
  language.
- `source` is the first eight hexadecimal characters of the SHA-256 of the
  English text, or of the English page file.
- `status` is `machine-translated`, `ai-verified` or `human-reviewed`.
  `ai-verified` means that a second, different model assessed the translation
  independently. `human-reviewed` is used only when a person reviewed it. A text
  that is only `machine-translated` is not shown.
- A language appears once its `index.html` is verified. A page without a
  translation is offered in English only.
- When the English text changes, a translation stays with a notice in the build.
  Pages in `CRITICAL_PAGES` and texts marked `critical` are withdrawn at once.
  So is a page with an element or link that no English page has any more.

With a second language, every page gets a language menu, a list of languages in
the footer and one suggestion to visitors who prefer another language. No page
redirects.

## Text

Public text follows the editorial standard in the Baryon OS repository
(`docs/EDITORIAL-STANDARD.md`). Each claim about a capability states its status:
demonstrated, experimental, planned or long-term direction. A page states
nothing that the repository does not record.

## Design

The visual design belongs to the design workstream. The generator ships the
Orbital stylesheet from `src/site.css` with the site and uses system fonts.
Horizon design studies include fictional data and a text description in each
language. The generator pairs narrow and wide images with light and dark
variants. The browser follows system colour, contrast and motion preferences.
The text, limitations and evidence links remain available without JavaScript.

## Publication

Nothing here is published yet. `.github/workflows/website-publish.yml` publishes
`website/public` of a commit on `main`. It is started by hand, and it first checks
the site and looks for private data. Afterwards it compares every live file with the
packed site. To go back, start it with the full SHA of an earlier commit. A run from
another branch publishes nothing and leaves the packed site as a download for seven days.

The project owner has to set these once, in this order:

1. Settings, Pages: source "GitHub Actions".
2. Settings, Pages: custom domain `autoference.baryonos.org`. GitHub ignores the
   `CNAME` file when a workflow publishes.
3. Settings, Environments, `github-pages`: only the branch `main` may deploy.
4. DNS: a `CNAME` record from `autoference.baryonos.org` to `baryonos.github.io`.
5. Settings, Pages: "Enforce HTTPS", as soon as GitHub offers it.

Start the first publication after step 4. Its last job, `verify`, can fail until GitHub has
issued the certificate; then repeat only that job.

The pages contain no tracking and no form. With a second language they load one
script, `src/language.js`, which manages the language menu, language
suggestion and optional image enlargement. It stores only that the suggestion was answered, in the browser of
the visitor.
