#!/usr/bin/env python3
"""Render the Autoference website from website/src into website/public.

Run without arguments to write the pages, or with --check to confirm that the
committed pages match the sources.
"""

import argparse
import sys
from html import escape
from pathlib import Path
from string import Template
from textwrap import indent

ROOT = Path(__file__).resolve().parents[1] / "website"
SOURCE = ROOT / "src"
PUBLIC = ROOT / "public"
HOST = "autoference.baryonos.org"
SITE_URL = f"https://{HOST}"

# (slug, title, description); the first four also appear in the header.
PAGES = [
    ("index", "Autoference", "A research platform that studies how hardware, software and settings work together. Local AI is its first field of use."),
    ("how-it-works", "How it works", "What a run inspects, plans, measures and records, and what keeps it within bounds."),
    ("use", "Install and use", "What the research software needs, how to start it and where the results go."),
    ("faq", "Questions and troubleshooting", "Short answers about downloads, system changes, refusals to start and platforms."),
    ("research", "The research engine", "What the engine is meant to discover, what works today and what is still a goal."),
    ("hardware", "Hardware and backends", "What runs today, which platforms are targets and what is not verified."),
    ("evidence", "Benchmarks and evidence", "How results are recorded and which claims this site does not make."),
    ("privacy", "Privacy and shared knowledge", "What leaves the computer today and how shared research results are meant to work."),
    ("baryonos", "Autoference and Baryon OS", "How the research platform relates to the operating system, and where the boundary lies."),
]
PRIMARY = 4
# Short labels for the header, where four items must fit on a phone.
HEADER_LABELS = {"index": "Overview", "use": "Use", "faq": "Questions"}


def route(slug):
    return "/" if slug == "index" else f"/{slug}/"


def links(pages, current, labels):
    mark = ' aria-current="page"'
    return "\n".join(
        f'          <li><a href="{route(slug)}"{mark if slug == current else ""}>'
        f'{escape(labels.get(slug, title))}</a></li>'
        for slug, title, _ in pages
    )


def render():
    layout = Template((SOURCE / "layout.html").read_text(encoding="utf-8"))
    outputs = {}
    for slug, title, description in PAGES:
        body = (SOURCE / "pages" / f"{slug}.html").read_text(encoding="utf-8")
        path = PUBLIC / "index.html" if slug == "index" else PUBLIC / slug / "index.html"
        outputs[path] = layout.substitute(
            title=escape(title if slug == "index" else f"{title} · Autoference"),
            heading=escape(title),
            description=escape(description),
            canonical=SITE_URL + route(slug),
            primary=links(PAGES[:PRIMARY], slug, HEADER_LABELS),
            pages=links(PAGES, slug, {"index": "Overview"}),
            body=indent(body.strip(), "        "),
        )
    urls = "\n".join(f"  <url><loc>{SITE_URL}{route(slug)}</loc></url>" for slug, _, _ in PAGES)
    outputs[PUBLIC / "sitemap.xml"] = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        f'<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n{urls}\n</urlset>\n'
    )
    outputs[PUBLIC / "robots.txt"] = f"User-agent: *\nAllow: /\n\nSitemap: {SITE_URL}/sitemap.xml\n"
    outputs[PUBLIC / "CNAME"] = HOST + "\n"
    outputs[PUBLIC / ".nojekyll"] = ""
    return outputs


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="compare the committed pages with the sources")
    args = parser.parse_args()
    outputs = render()
    if args.check:
        expected = set(outputs)
        present = {path for path in PUBLIC.rglob("*") if path.is_file()}
        stale = sorted(
            path for path in expected | present
            if path not in expected or not path.is_file() or path.read_text(encoding="utf-8") != outputs[path]
        )
        for path in stale:
            print(f"Stale or unexpected website file: {path.relative_to(ROOT)}")
        if stale:
            return 1
    else:
        for path in PUBLIC.rglob("*"):
            if path.is_file() and path not in outputs:
                path.unlink()
                print(f"Removed, not generated: {path.relative_to(ROOT)}")
        for path, content in outputs.items():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding="utf-8")
    print(f"{len(PAGES)} website pages {'match the sources' if args.check else 'rendered'}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
