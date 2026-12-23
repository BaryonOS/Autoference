# Autoference website

Sources for the public Autoference website, intended for
`autoference.baryonos.org` (project owner decision of 22 December 2026). The
site presents Autoference as a
research engine for hardware, software and settings, with local AI as its first
field of use. Autoference inside Baryon OS will be described at
`https://baryonos.org/autoference/`; the pages link there once that page is
published.

## Build

```sh
python3 -B tools/build_website.py           # write website/public
python3 -B tools/build_website.py --check   # confirm the committed pages match the sources
python3 -B -m unittest tests.test_website
```

`src/layout.html` is the page frame, `src/pages/` holds one HTML fragment per
page, and the page list with titles and descriptions is in `tools/build_website.py`. The
generator needs only the Python standard library. It is a development tool and
no part of the product.

`website/public` holds generated files only. A build removes every other file
there and prints its name, so an asset must be written by the generator.

## Text

Public text follows the editorial standard in the Baryon OS repository
(`docs/EDITORIAL-STANDARD.md`). Each claim about a capability states its status:
demonstrated, experimental, planned or long-term direction. A page states
nothing that the repository does not record.

## Design

The visual design belongs to the design workstream. The pages use the Baryon OS
site's stylesheet and font directly from `https://baryonos.org/assets/`, so the
design has one source and this repository holds no copy of it. The header shows
the product name as text, in the form the design workstream prescribed, until
an Autoference mark is supplied. The intro band carries no artwork. A new
colour, component or drawing is a design decision and is not added here.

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

The pages contain no script, no tracking and no form.
