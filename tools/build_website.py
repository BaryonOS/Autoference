#!/usr/bin/env python3
"""Render the Autoference website from website/src into website/public.

Run without arguments to write the pages, or with --check to confirm that the
committed pages match the sources. website/README.md describes the format of the
translations.
"""

import argparse
import hashlib
import json
import re
import sys
from collections import Counter
from html import escape
from html.parser import HTMLParser
from pathlib import Path
from string import Template
from textwrap import indent

ROOT = Path(__file__).resolve().parents[1] / "website"
SOURCE = ROOT / "src"
PUBLIC = ROOT / "public"
HOST = "autoference.baryonos.org"
SITE_URL = f"https://{HOST}"

# The first four pages also appear in the header.
PAGES = ["index", "how-it-works", "use", "faq", "research", "hardware", "evidence", "privacy", "baryonos"]
PRIMARY = 4
# These pages state conditions, so a translation of an older text is withdrawn.
CRITICAL_PAGES = {"privacy", "use"}
# Code: own name and Open Graph locale. A language appears once its first page is verified.
LANGUAGES = {
    "en": ("English", "en_GB"),
    "nl": ("Nederlands", "nl_NL"),
    "de": ("Deutsch", "de_DE"),
    "fr": ("Français", "fr_FR"),
    "es": ("Español", "es_ES"),
}
STATUSES = {"machine-translated", "ai-verified", "human-reviewed"}
PAGE_MARK = re.compile(r"<!-- source: ([0-9a-f]{8}) status: ([a-z-]+) -->\n")


def digest(text):
    return hashlib.sha256(text.encode("utf-8")).hexdigest()[:8]


def usable(source, status, english, critical, name, notices):
    """Decide whether a translation may be shown, and note why not or that it is old."""
    if status not in STATUSES:
        raise ValueError(f"{name}: unknown status {status!r}")
    current = source == digest(english)
    if not current:
        notices.append(f"{name}: the English text has changed")
    if status == "machine-translated":
        notices.append(f"{name}: not verified yet")
        return False
    return current or not critical


class Structure(HTMLParser):
    """Collect the elements and addresses of a page body, in any order."""

    def __init__(self, text):
        super().__init__()
        self.items = Counter()
        self.feed(text)
        self.close()
        # A browser may read an unfinished tag or a declaration differently from this parser.
        self.sound = sum(self.items.values()) == text.count("<")

    def handle_starttag(self, tag, attrs):
        kept = tuple(sorted((key, "" if key in ("aria-label", "title", "alt") else value or "") for key, value in attrs))
        self.items["<", tag, kept] += 1

    def handle_endtag(self, tag):
        self.items[">", tag] += 1

    def handle_comment(self, data):
        self.items["comment", data] += 1


def load_catalogue():
    return json.loads((SOURCE / "locales" / "en.json").read_text(encoding="utf-8"))["messages"]


def load_messages(lang, catalogue, notices):
    messages = {key: entry["text"] for key, entry in catalogue.items()}
    path = SOURCE / "locales" / f"{lang}.json"
    if lang == "en" or not path.is_file():
        return messages
    data = json.loads(path.read_text(encoding="utf-8"))
    if set(data) != {"format", "locale", "messages"} or data["format"] != 1 or data["locale"] != lang:
        raise ValueError(f"{path.name}: expected format 1, locale {lang} and messages")
    for key in catalogue.keys() - data["messages"].keys():
        notices.append(f"{lang} {key}: no translation")
    for key, entry in data["messages"].items():
        name = f"{lang} {key}"
        if key not in catalogue:
            notices.append(f"{name}: no longer used")
            continue
        text = entry["text"]
        if not text.strip() or "\n" in text or len(text) > catalogue[key].get("max", len(text)):
            raise ValueError(f"{name}: empty, longer than one line or longer than its limit")
        if usable(entry["source"], entry["status"], messages[key], catalogue[key].get("critical"), name, notices):
            messages[key] = text
    return messages


def load_bodies(lang, notices):
    english = {slug: (SOURCE / "pages" / f"{slug}.html").read_text(encoding="utf-8") for slug in PAGES}
    if lang == "en":
        return english
    folder = SOURCE / "locales" / lang
    for path in sorted(folder.glob("*")):
        if path.suffix != ".html" or path.stem not in PAGES:
            raise ValueError(f"{lang}/{path.name}: there is no such page")
    known = {item for text in english.values() for item in Structure(text).items}
    bodies = {}
    for slug, original in english.items():
        path, name = folder / f"{slug}.html", f"{lang}/{slug}.html"
        if not path.is_file():
            if folder.is_dir():
                notices.append(f"{name}: no translation")
            continue
        text = path.read_text(encoding="utf-8")
        mark = PAGE_MARK.match(text)
        if not mark:
            raise ValueError(f"{name}: the first line must give source and status")
        body = text[mark.end():]
        structure = Structure(body)
        if not structure.sound or mark[1] == digest(original) and structure.items != Structure(original).items:
            raise ValueError(f"{name}: elements or links differ from the English page")
        fits = structure.items.keys() <= known
        if not fits:
            notices.append(f"{name}: withdrawn, it has elements or links that no English page has")
        if usable(mark[1], mark[2], original, slug in CRITICAL_PAGES, name, notices) and fits:
            bodies[slug] = body
    return bodies


def route(slug, lang="en"):
    prefix = "/" if lang == "en" else f"/{lang}/"
    return prefix if slug == "index" else f"{prefix}{slug}/"


def links(slugs, current, lang, site, label):
    """List pages; a page without a translation leads to the English one."""
    messages, bodies = site[lang]
    rows = []
    for slug in slugs:
        if slug in bodies:
            target, mark, text = lang, "", label(slug, messages)
        else:
            target, mark, text = "en", ' lang="en" hreflang="en"', label(slug, site["en"][0])
        if slug == current:
            mark = ' aria-current="page"'
        rows.append(f'          <li><a href="{route(slug, target)}"{mark}>{escape(text)}</a></li>')
    return "\n".join(rows)


def header_label(slug, messages):
    return messages[f"nav.{slug}"]


def title_label(slug, messages):
    return messages["nav.index" if slug == "index" else f"{slug}.title"]


def language_parts(slug, lang, site, language_script):
    """Return the alternates, header menu, footer list and script of one page."""
    offered = [code for code in site if slug in site[code][1]]
    messages = site[lang][0]
    if len(site) == 1:
        return dict(alternates="", language_menu="", language_list="", script="", script_source="'none'")
    alternates, menu, listed = [], [], []
    for code in offered:
        own = site[code][0]
        name, address = LANGUAGES[code][0], route(slug, code)
        alternates.append(f'  <link rel="alternate" hreflang="{code}" href="{SITE_URL}{address}">\n')
        attributes = f'href="{address}" lang="{code}" hreflang="{code}"'
        if code == lang:
            entry = f'<a {attributes} aria-current="true"><span aria-hidden="true">✓\u00a0</span>{name}</a>'
            menu.append(entry)
        else:
            entry = f"<a {attributes}>{name}</a>"
            # Without its own text a language is not suggested; the script skips it.
            if code == "en" or own["language.offer"] != site["en"][0]["language.offer"]:
                attributes += (
                    f' data-offer="{escape(own["language.offer"])}" data-close="{escape(own["language.close"])}"'
                    f' data-label="{escape(own["language.heading"])}"'
                )
            menu.append(f"<a {attributes}>{name}</a>")
        listed.append(f"        {entry}\n")
    alternates.append(f'  <link rel="alternate" hreflang="x-default" href="{SITE_URL}{route(slug)}">\n')
    heading = escape(messages["language.heading"])
    items = "".join(f"                <li>{entry}</li>\n" for entry in menu)
    return dict(
        alternates="".join(alternates),
        language_menu=(
            '\n          <li class="language-menu">\n            <details>\n'
            f'              <summary><span class="visually-hidden">{heading}: </span>{LANGUAGES[lang][0]}</summary>\n'
            f"              <ul>\n{items}              </ul>\n            </details>\n          </li>"
        ),
        language_list=(
            f'\n      <div id="languages">\n        <h2>{heading}</h2>\n{"".join(listed)}'
            f'        <p>{escape(messages["translation.method"])}</p>\n      </div>'
        ),
        script=f'\n  <script src="{language_script}" defer></script>',
        script_source="'self'",
    )


DESIGNS = {
    "index": ("nu-test", "test.caption"),
    "privacy": ("delen", "sharing.caption"),
    "hardware": ("apparaat", "device.caption"),
    "how-it-works": ("nu-test", "test.caption"),
    "research": ("resultaat", "result.caption"),
}


def illustration(slug, messages, *, first=True):
    if slug == "evidence":
        # Seconds to first word. A stopped trial has no response time.
        rows = []
        for number, (a, b) in enumerate(((6, 4), (5, 7), (6, None)), 1):
            attempt = f'{escape(messages["sample.attempt"])} {number}'
            second = f"{b} s" if b is not None else escape(messages["sample.stopped"])
            rows.append(f'<tr><th scope="row">{attempt}</th><td>{a} s</td><td>{second}</td></tr>')
        return (
            '<div class="comparison">'
            f'<div class="choice" hidden><button type="button">{escape(messages["sample.first"])}</button>'
            f'<button type="button">{escape(messages["sample.all"])}</button></div><table>'
            f'<caption>{escape(messages["sample.caption"])}</caption>'
            '<thead><tr><td></td><th scope="col">A</th><th scope="col">B</th></tr></thead>'
            f'<tbody>{"".join(rows)}</tbody></table>'
            f'<p class="verdict" aria-live="polite" data-first="{escape(messages["sample.hint"])}">'
            f'{escape(messages["sample.result"])}</p></div>'
        )
    if slug in DESIGNS:
        name, caption = DESIGNS[slug]
        priority = 'fetchpriority="high"' if first else 'loading="lazy"'
        return (
            f'<figure><figcaption>{escape(messages["design.label"])}. {escape(messages[caption])}</figcaption>'
            f'<picture data-scene="{name}">'
            f'<source media="(max-width: 760px) and (prefers-color-scheme: dark)" '
            f'srcset="/assets/{name}-390-donker.png" width="780" height="1688">'
            f'<source media="(max-width: 760px)" srcset="/assets/{name}-390-licht.png" '
            'width="780" height="1688">'
            f'<source media="(prefers-color-scheme: dark)" srcset="/assets/{name}-1366-donker.png">'
            f'<img {priority} src="/assets/{name}-1366-licht.png" width="1366" height="900" alt=""></picture>'
            f'<button type="button" class="enlarge" aria-haspopup="dialog" hidden>{escape(messages["design.enlarge"])}</button>'
            f'<dialog class="design-viewer" aria-labelledby="{name}-label">'
            f'<button type="button">{escape(messages["language.close"])}</button>'
            f'<p id="{name}-label">{escape(messages["design.label"])}. {escape(messages[caption])}</p>'
            f'<p id="{name}-help">{escape(messages["design.scroll"])}</p>'
            f'<div class="design-scroll" role="region" aria-labelledby="{name}-help" tabindex="0"></div>'
            '</dialog></figure>'
        )
    return ""


# Keep the answer and the next relevant task together before the technical record.
FOLLOW_UP = {
    "hardware": ("platform.summary", ("use", "how-it-works")),
    "how-it-works": ("how-it-works.intro", ("evidence",)),
    "use": ("use.intro", ("hardware", "privacy", "evidence")),
    "faq": ("faq.intro", ("hardware", "use", "evidence")),
    "research": ("research.intro", ("evidence", "how-it-works")),
    "evidence": ("sample.question", ("how-it-works", "hardware")),
    "privacy": ("privacy.intro", ("faq",)),
    "baryonos": ("index.intro", ("hardware",)),
}


def home_sections(body, messages, lang, bodies):
    schedule, end, rest = body.partition("</section>")
    if not end or not schedule.startswith('<section class="schedule">'):
        raise ValueError(f"{lang}: expected the measurement example before the project description")

    def jump(slug, key=None):
        target = lang if slug in bodies else "en"
        label = messages[key or f"{slug}.title"]
        return f'<a href="{route(slug, target)}">{escape(label)}</a>'

    compare = (
        '<section class="wrap chapter paired" id="results"><div>'
        f'<h2>{escape(messages["sample.question"])}</h2>'
        f'{jump("evidence")}</div>'
        f'{illustration("evidence", messages)}</section>'
    )
    limits = (
        '<div class="sky"><div class="wrap chapter">'
        + schedule.replace('<section ', '<section id="budgettime" ', 1).replace('<dl class="time-limits">', (
            f'<h3>{escape(messages["measurement.choice"])}</h3><dl class="time-limits">'
        ))
        + jump("use") + end + '</div></div>'
    )
    sharing = (
        '<section class="wrap chapter paired" id="sharing"><div>'
        f'<h2>{escape(messages["sharing.question"])}</h2>'
        f'<p>{escape(messages["sharing.intro"])}</p>{jump("privacy")}</div>'
        f'{illustration("privacy", messages, first=False)}</section>'
    )
    onward = (
        '<div class="sky"><div class="wrap chapter">'
        f'<h2>{escape(messages["index.next"])}</h2><div class="guide-links">'
        + "".join(jump(slug) for slug in ("how-it-works", "research", "faq", "baryonos"))
        + "</div></div></div>"
    )
    return jump("hardware", "index.platform"), compare + limits + sharing + onward, rest


def render(notices=None):
    notices = [] if notices is None else notices
    layout = Template((SOURCE / "layout.html").read_text(encoding="utf-8"))
    catalogue = load_catalogue()
    known = set(LANGUAGES) - {"en"} | {f"{lang}.json" for lang in LANGUAGES}
    for path in sorted((SOURCE / "locales").iterdir()):
        if path.name not in known:
            raise ValueError(f"locales/{path.name}: this language is not in LANGUAGES")
    site = {}
    for lang in LANGUAGES:
        messages, bodies = load_messages(lang, catalogue, notices), load_bodies(lang, notices)
        if "index" in bodies:
            site[lang] = messages, bodies
    outputs, addresses = {}, []

    def asset(name):
        text = (SOURCE / name).read_text(encoding="utf-8")
        outputs[PUBLIC / "assets" / name] = text
        return f"/assets/{name}?v={digest(text)}"

    for name, _ in sorted(set(DESIGNS.values())):
        for width in (390, 1366):
            for tone in ("licht", "donker"):
                filename = f"{name}-{width}-{tone}.png"
                outputs[PUBLIC / "assets" / filename] = (SOURCE / "horizon" / filename).read_bytes()

    stylesheet = asset("site.css")
    language_script = asset("language.js") if len(site) > 1 else ""

    for lang, (messages, bodies) in site.items():
        texts = {key.replace(".", "_"): escape(text) for key, text in messages.items()}
        for slug, body in bodies.items():
            heading = "Autoference" if slug == "index" else messages[f"{slug}.title"]
            address = route(slug, lang)
            addresses.append(address)
            # Links in a translated body keep the English address.
            body = re.sub(
                r'href="/(?:([a-z-]+)/)?"',
                lambda match: f'href="{route(match[1] or "index", lang if (match[1] or "index") in bodies else "en")}"',
                body,
            )
            visual = illustration(slug, messages)
            sections = ""
            if slug == "index":
                intro = "index.intro"
                action, sections, body = home_sections(body, messages, lang, bodies)
            else:
                intro, follow_up = FOLLOW_UP[slug]
                choices = links(follow_up, slug, lang, site, title_label)
                action = f'<ul class="guide-links follow-up">{choices}</ul>'
            outputs[PUBLIC / address.strip("/") / "index.html"] = layout.substitute(
                texts,
                lang=lang,
                og_locale=LANGUAGES[lang][1],
                home=route("index", lang),
                title=escape(heading if slug == "index" else f"{heading} · Autoference"),
                heading=escape(heading),
                action=action,
                sections=sections,
                question=escape(messages[f"{slug}.question"]),
                composition=" paired" if visual else "",
                illustration=f"\n        {visual}" if visual else "",
                intro=escape(messages[intro]),
                description=escape(messages[f"{slug}.description"]),
                canonical=SITE_URL + address,
                primary=links(PAGES[:PRIMARY], slug, lang, site, header_label),
                pages=links(PAGES, slug, lang, site, title_label),
                os_home="https://baryonos.org" + route("index", lang),
                stylesheet=stylesheet,
                body=indent(body.strip().replace(
                    'href="https://baryonos.org/"',
                    f'href="https://baryonos.org{route("autoference", lang)}"',
                ), "        "),
                **language_parts(slug, lang, site, language_script),
            )
    urls = "\n".join(f"  <url><loc>{SITE_URL}{address}</loc></url>" for address in addresses)
    outputs[PUBLIC / "sitemap.xml"] = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        f'<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n{urls}\n</urlset>\n'
    )
    outputs[PUBLIC / "robots.txt"] = f"User-agent: *\nAllow: /\n\nSitemap: {SITE_URL}/sitemap.xml\n"
    outputs[PUBLIC / "CNAME"] = HOST + "\n"
    outputs[PUBLIC / ".nojekyll"] = ""
    return outputs


def encoded(content):
    return content if isinstance(content, bytes) else content.encode("utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="compare the committed pages with the sources")
    args = parser.parse_args()
    notices = []
    try:
        outputs = render(notices)
    except (ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"Invalid website source: {error}", file=sys.stderr)
        return 1
    for notice in notices:
        print(f"notice: {notice}")
    if args.check:
        expected = set(outputs)
        present = {path for path in PUBLIC.rglob("*") if path.is_file()}
        stale = sorted(
            path for path in expected | present
            if path not in expected or not path.is_file() or path.read_bytes() != encoded(outputs[path])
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
            path.write_bytes(encoded(content))
    pages = sum(path.suffix == ".html" for path in outputs)
    print(f"{pages} website pages {'match the sources' if args.check else 'rendered'}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
