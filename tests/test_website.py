"""Checks for the generated Autoference website."""

import contextlib
import importlib.util
import io
import json
import shutil
import tempfile
import unittest
import unittest.mock
from html import escape
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BUILDER = ROOT / "tools" / "build_website.py"


def load_builder():
    spec = importlib.util.spec_from_file_location("autoference_website_builder", BUILDER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class Page(HTMLParser):
    def __init__(self):
        super().__init__()
        self.enlargements = []
        self.links, self.tags, self.meta, self.title, self.in_title = [], [], {}, "", False

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        self.tags.append(tag)
        if tag == "a" and attrs.get("class") == "enlarge":
            self.enlargements.append(attrs["href"])
        elif tag == "a":
            self.links.append(attrs.get("href", ""))
        if tag == "link" and attrs.get("rel") == "canonical":
            self.meta["canonical"] = attrs["href"]
        if tag == "meta" and "content" in attrs:
            self.meta[attrs.get("property") or attrs.get("name") or attrs.get("http-equiv")] = attrs["content"]
        self.in_title = tag == "title"

    def handle_data(self, data):
        if self.in_title:
            self.title += data

    def handle_endtag(self, tag):
        self.in_title = False


class WebsiteTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.builder = load_builder()
        cls.outputs = cls.builder.render()
        cls.pages = {path: text for path, text in cls.outputs.items() if path.suffix == ".html"}

    def test_committed_files_match_the_sources(self):
        public = self.builder.PUBLIC
        self.assertEqual({path for path in public.rglob("*") if path.is_file()}, set(self.outputs))
        for path, content in self.outputs.items():
            with self.subTest(path=path.relative_to(public)):
                self.assertEqual(path.read_bytes(), self.builder.encoded(content))

    def test_build_removes_files_it_no_longer_writes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            old = root / "public" / "old" / "index.html"
            old.parent.mkdir(parents=True)
            old.write_text("old", encoding="utf-8")
            with unittest.mock.patch.multiple(self.builder, ROOT=root, PUBLIC=root / "public"), \
                    contextlib.redirect_stdout(io.StringIO()):
                for arguments in (["build_website.py"], ["build_website.py", "--check"]):
                    with unittest.mock.patch("sys.argv", arguments):
                        self.assertEqual(self.builder.main(), 0)
            self.assertFalse(old.exists())

    def test_each_page_is_complete_and_inert(self):
        self.check_pages(self.builder.PUBLIC, self.pages, scripts=int(len(self.pages) > len(self.builder.PAGES)))

    def check_pages(self, public, pages, scripts):
        routes = {"/" + "".join(f"{part}/" for part in path.relative_to(public).parts[:-1]) for path in pages}
        blob = "https://github.com/BaryonOS/Autoference/blob/main/"
        for path, content in pages.items():
            route = "/" + "".join(f"{part}/" for part in path.relative_to(public).parts[:-1])
            with self.subTest(path=path.relative_to(public)):
                page = Page()
                page.feed(content)
                self.assertNotIn("$", content.replace("$HOME", ""))
                self.assertFalse({"form", "iframe", "style"} & set(page.tags))
                self.assertEqual(page.tags.count("script"), scripts)
                self.assertEqual(content.count('<script src="/assets/language.js?v='), scripts)
                self.assertIn('href="/assets/site.css?v=', content)
                self.assertNotIn("https://baryonos.org/assets/", content)
                self.assertIn("style-src 'self'", content)
                if scripts:
                    self.assertIn("script-src 'self'", content)
                self.assertEqual("script-src 'none'" in content, not scripts)
                self.assertNotRegex(content, r"\son[a-z]+=")
                self.assertIn('<main id="main"', content)
                self.assertIn(f'href="{route}" aria-current="page"', content)
                self.assertEqual(page.tags.count("h1"), 1)
                self.assertIn(content.count('aria-current="page"'), (1, 2))
                self.assertEqual(page.meta["og:title"], page.title)
                self.assertEqual(page.meta["og:description"], page.meta["description"])
                self.assertTrue(page.meta["canonical"].startswith(self.builder.SITE_URL + "/"))
                slug = path.parent.name if path.parent.name in self.builder.PAGES else "index"
                scenes = ["index", "evidence", "hardware", "privacy"] if slug == "index" else [slug]
                expected = [
                    f"/assets/{self.builder.DESIGNS[scene][0]}-1366-licht.png"
                    for scene in scenes if scene in self.builder.DESIGNS
                ]
                self.assertEqual(page.enlargements, expected)
                for image in expected:
                    self.assertIn(f'src="{image}"', content)
                    self.assertTrue((self.builder.SOURCE / "horizon" / Path(image).name).is_file())
                for href in page.links:
                    if href.startswith("/"):
                        self.assertIn(href, routes)
                    else:
                        self.assertTrue(href.startswith(("https://", "#")), href)
                    if href.startswith(blob):
                        self.assertTrue((ROOT / href[len(blob):]).is_file(), href)

    def test_navigation_targets(self):
        for path, content in self.pages.items():
            locale = path.relative_to(self.builder.PUBLIC).parts[0]
            prefix = f"{locale}/" if locale in self.builder.LANGUAGES else ""
            self.assertIn(f'href="https://baryonos.org/{prefix}"', content)
            if path.parent.name == "baryonos":
                self.assertIn(f'href="https://baryonos.org/{prefix}autoference/"', content)
            if path.parent.name == "hardware":
                lead = content.split('<p class="lead">', 1)[1].split('</p>', 1)[0]
                for platform in ("Linux", "Windows", "macOS"):
                    anchor = platform.lower()
                    self.assertIn(f'<a href="#{anchor}">{platform}</a>', lead)
                    self.assertEqual(content.count(f'id="{anchor}"'), 1)
                    self.assertIn(f'<h2 id="{anchor}">', content)
            for slug, anchor in (("use", "stop"), ("privacy", "participation")):
                if path.parent.name == slug:
                    self.assertEqual(content.count(f'id="{anchor}"'), 1)

    def test_privacy_limits_precede_the_sharing_design(self):
        for lang in self.builder.LANGUAGES:
            messages = self.builder.load_messages(lang, self.builder.load_catalogue(), [])
            path = self.builder.PUBLIC / self.builder.route("privacy", lang).strip("/") / "index.html"
            page = self.pages[path]
            lead = escape(messages["privacy.intro"])
            network = escape(messages["privacy.network"])
            with self.subTest(lang=lang):
                self.assertEqual(page.count(network), 1)
                self.assertLess(page.index(lead), page.index(network))
                self.assertLess(page.index(network), page.index('<ul class="guide-links follow-up">'))
                self.assertLess(page.index(network), page.index("<figure"))

    def test_studio_examples(self):
        for path, content in self.pages.items():
            slug = path.parent.name
            if slug in self.builder.DESIGNS:
                name, _ = self.builder.DESIGNS[slug]
                self.assertIn("<figcaption>Horizon 1.6", content)
                for width in (390, 1366):
                    for tone in ("licht", "donker"):
                        image = f"assets/{name}-{width}-{tone}.png"
                        self.assertIn(f'"/{image}"', content)
                        self.assertTrue(self.outputs[self.builder.PUBLIC / image].startswith(b"\x89PNG"))
            for control in ("<select", "aria-pressed=", "data-theme=", 'class="time-limits"'):
                self.assertNotIn(control, content)
            if path.parent == self.builder.PUBLIC or slug in self.builder.LANGUAGES:
                scenes = ("nu-test", "resultaat", "apparaat", "delen")
                positions = [content.index(f'data-scene="{name}"') for name in scenes]
                self.assertEqual(positions, sorted(positions))
                self.assertEqual(content.count('fetchpriority="high"'), 1)
                self.assertEqual(content.count('loading="lazy"'), 3)
                for name in scenes:
                    self.assertEqual(content.count(f'id="{name}-label"'), 1)
                    self.assertIn(f'srcset="/assets/{name}-390-donker.png"', content)
                    self.assertIn(f'srcset="/assets/{name}-1366-donker.png"', content)
                self.assertEqual(content.count('media="(prefers-color-scheme: dark)"'), 4)
                self.assertNotIn('<table>', content)

    def test_home_answers_platform_and_evidence_before_the_final_routes(self):
        for lang in self.builder.LANGUAGES:
            path = self.builder.PUBLIC / self.builder.route("index", lang).strip("/") / "index.html"
            with self.subTest(lang=lang):
                main = self.pages[path].split("<main", 1)[1].split("</main>", 1)[0]
                intro = main.split("</section>", 1)[0]
                platforms = main.split('id="budgettime"', 1)[1].split("</section>", 1)[0]
                linux, windows = platforms.split("</div>", 1)[0].split("<p>")[1:]
                self.assertIn("Linux", linux)
                self.assertIn("Windows", windows)
                self.assertLess(main.index('id="budgettime"'), main.index('id="sharing"'))
                # The answer to "Do I need Baryon OS?" is also visible before the platform link.
                relation = self.pages[path.parent / "baryonos/index.html"]
                answer = relation.split('<p class="lead">', 1)[1].split("</p>", 1)[0]
                self.assertIn(f"<p>{answer}</p>", intro.split('class="lead"', 1)[1].split("<a ", 1)[0])
                for slug in ("hardware", "evidence"):
                    self.assertIn(f'href="{self.builder.route(slug, lang)}"', intro)
                article = main.split("<article", 1)[1].split("</article>", 1)[0]
                self.assertEqual(main.count('class="guide-links"'), 1)
                detail, onward = article.split('class="guide-links"')
                self.assertIn("<h2>", detail)
                self.assertNotIn("<h2>", onward)
                for slug in ("hardware", "use", "how-it-works", "research", "faq", "baryonos"):
                    self.assertIn(f'href="{self.builder.route(slug, lang)}"', onward)

    def test_follow_up_links_stay_on_topic_in_the_current_language(self):
        for path, content in self.pages.items():
            slug = path.parent.name
            if slug not in self.builder.FOLLOW_UP:
                continue
            with self.subTest(page=path):
                actions = content.split('<ul class="guide-links follow-up">', 1)[1].split('</ul>', 1)[0]
                parsed = Page()
                parsed.feed(actions)
                prefix = path.relative_to(self.builder.PUBLIC).parts[0]
                lang = prefix if prefix in self.builder.LANGUAGES else "en"
                _, destinations = self.builder.FOLLOW_UP[slug]
                expected = []
                if slug == "baryonos":
                    expected.append("https://baryonos.org" + self.builder.route("index", lang))
                for target in destinations:
                    route = self.builder.route(target, lang)
                    if self.builder.PUBLIC / route.strip("/") / "index.html" not in self.pages:
                        route = self.builder.route(target)
                    expected.append(route)
                self.assertEqual(parsed.links, expected)
                self.assertNotIn(self.builder.route(slug, lang), parsed.links)

    def test_sitemap_lists_every_page(self):
        sitemap = self.outputs[self.builder.PUBLIC / "sitemap.xml"]
        for slug in self.builder.PAGES:
            self.assertIn(f"<loc>{self.builder.SITE_URL}{self.builder.route(slug)}</loc>", sitemap)

    def translated(self, change=None, status="ai-verified"):
        """Render a copy of the sources in which Dutch repeats the English text with a mark."""
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        source = shutil.copytree(self.builder.SOURCE, root / "src")
        for path in (source / "locales").iterdir():
            if path.is_dir():
                shutil.rmtree(path)
            elif path.name != "en.json":
                path.unlink()
        catalogue = json.loads((source / "locales" / "en.json").read_text(encoding="utf-8"))["messages"]
        messages = {
            key: {"text": "NL" + entry["text"][2:], "source": self.builder.digest(entry["text"]), "status": status}
            for key, entry in catalogue.items()
        }
        (source / "locales" / "nl").mkdir()
        for slug in self.builder.PAGES:
            english = (source / "pages" / f"{slug}.html").read_text(encoding="utf-8")
            mark = f"<!-- source: {self.builder.digest(english)} status: {status} -->\n"
            (source / "locales" / "nl" / f"{slug}.html").write_text(mark + english, encoding="utf-8")
        if change:
            change(source, messages)
        data = {"format": 1, "locale": "nl", "messages": messages}
        (source / "locales" / "nl.json").write_text(json.dumps(data), encoding="utf-8")
        notices = []
        with unittest.mock.patch.multiple(self.builder, SOURCE=source, PUBLIC=root / "public"):
            outputs = self.builder.render(notices)
        pages = {path: text for path, text in outputs.items() if path.suffix == ".html"}
        self.sitemap = outputs[root / "public" / "sitemap.xml"]
        return root / "public", pages, notices

    def test_a_verified_language_is_offered_on_every_page(self):
        public, pages, notices = self.translated()
        self.assertEqual(notices, [])
        self.assertEqual(len(pages), 2 * len(self.builder.PAGES))
        self.assertIn("<loc>https://autoference.baryonos.org/nl/faq/</loc>", self.sitemap)
        self.check_pages(public, pages, scripts=1)
        dutch, english = pages[public / "nl" / "faq" / "index.html"], pages[public / "faq" / "index.html"]
        self.assertIn('<html lang="nl">', dutch)
        self.assertIn("<title>NLestions and troubleshooting · Autoference</title>", dutch)
        self.assertIn('href="/nl/privacy/"', dutch)
        self.assertIn('<a class="brand brand-name" href="/nl/">', dutch)
        self.assertIn('content="nl_NL"', dutch)
        self.assertIn('<link rel="canonical" href="https://autoference.baryonos.org/nl/faq/">', dutch)
        article = pages[public / "nl" / "index.html"].split("<article")[1].split("</article>")[0]
        self.assertIn('href="/nl/research/"', article)
        self.assertNotIn('href="/research/"', article)
        self.assertIn('data-offer="NLew this page in English"', english)
        for page in (dutch, english):
            self.assertIn('hreflang="nl" href="https://autoference.baryonos.org/nl/faq/"', page)
            self.assertIn('hreflang="x-default" href="https://autoference.baryonos.org/faq/"', page)
            self.assertEqual(page.count('aria-current="true"'), 2)

    def test_unverified_text_is_not_shown(self):
        _, pages, notices = self.translated(status="machine-translated")
        self.assertEqual(len(pages), len(self.builder.PAGES))
        self.assertTrue(notices)
        self.assertFalse(any("language-menu" in text for text in pages.values()))

    def test_messages_are_escaped(self):
        def change(_, messages):
            for key in ("language.offer", "nav.label", "nav.faq", "faq.title", "footer.tagline"):
                messages[key]["text"] = 'a"b<c>&$x'

        public, pages, _ = self.translated(change)
        for page in (pages[public / "nl" / "faq" / "index.html"], pages[public / "faq" / "index.html"]):
            self.assertNotIn("b<c>", page)
            self.assertIn("a&quot;b&lt;c&gt;&amp;$x", page)

    def test_a_language_without_its_own_offer_is_not_suggested(self):
        public, pages, _ = self.translated(lambda _, messages: messages.pop("language.offer"))
        plain = '<a href="/nl/faq/" lang="nl" hreflang="nl">Nederlands</a>'
        self.assertEqual(pages[public / "faq" / "index.html"].count(plain), 2)  # menu and footer

    def test_an_old_page_with_an_unknown_link_is_withdrawn(self):
        def change(source, _):
            path = source / "locales" / "nl" / "faq.html"
            text = path.read_text(encoding="utf-8")
            path.write_text("<!-- source: 00000000" + text[21:] + '<a href="https://example.com/">x</a>', encoding="utf-8")

        public, pages, notices = self.translated(change)
        self.assertNotIn(public / "nl" / "faq" / "index.html", pages)
        self.assertEqual(len(notices), 2)  # withdrawn and older than the English page

    def test_problems_give_a_failing_exit_code(self):
        output = contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO())
        with tempfile.TemporaryDirectory() as directory, output[0], output[1]:
            root = Path(directory)
            with unittest.mock.patch.multiple(self.builder, ROOT=root, PUBLIC=root / "public"), \
                    unittest.mock.patch("sys.argv", ["build_website.py", "--check"]):
                self.assertEqual(self.builder.main(), 1)
                with unittest.mock.patch.object(self.builder, "render", side_effect=ValueError("wrong")):
                    self.assertEqual(self.builder.main(), 1)

    def test_changed_english_withdraws_only_critical_text(self):
        def change(source, messages):
            for slug in ("privacy", "faq"):
                with (source / "pages" / f"{slug}.html").open("a", encoding="utf-8") as page:
                    page.write("<p>New.</p>\n")
            for key in ("footer.licensing", "footer.source"):
                messages[key]["source"] = "00000000"

        public, pages, notices = self.translated(change)
        self.assertEqual(len(notices), 4)
        self.assertNotIn(public / "nl" / "privacy" / "index.html", pages)
        self.assertNotIn('hreflang="nl"', pages[public / "privacy" / "index.html"])
        dutch = pages[public / "nl" / "faq" / "index.html"]
        self.assertIn('<a href="/privacy/" lang="en" hreflang="en">Privacy and shared knowledge</a>', dutch)
        self.assertNotIn('href="/nl/privacy/"', dutch)
        self.assertIn(">Licensing</a>", dutch)
        self.assertIn(">NLurce code</a>", dutch)

    def test_invalid_translations_are_refused(self):
        def edit(name, old, new):
            def change(source, _):
                path = source / "locales" / "nl" / name
                text = path.read_text(encoding="utf-8")
                self.assertIn(old, text)
                path.write_text(text.replace(old, new, 1), encoding="utf-8")
            return change

        def old_and_unfinished(source, _):
            path = source / "locales" / "nl" / "faq.html"
            path.write_text('<!-- source: 00000000 status: ai-verified -->\n<p>x</p><a href="/" ', encoding="utf-8")

        changes = {
            "link": edit("use.html", "NOTICE.md", "OTHER.md"),
            "element": edit("faq.html", "<p>", "<p><script></script>"),
            "handler": edit("faq.html", "<p>", '<p onclick="x()">'),
            "unfinished tag": edit("faq.html", "<p>", '<p><a href="https://example.com/" '),
            "declaration": edit("faq.html", "<p>", "<p><![CDATA[ > x ]]>"),
            "old and unfinished": old_and_unfinished,
            "added title": edit("faq.html", "<p>", '<p title="x">'),
            "status": edit("faq.html", "ai-verified", "checked"),
            "mark": edit("faq.html", "<!-- source", "<!-- origin"),
            "length": lambda _, messages: messages["nav.use"].update(text="x" * 40),
            "page": lambda source, _: (source / "locales" / "nl" / "other.html").write_text("x", encoding="utf-8"),
            "language": lambda source, _: (source / "locales" / "xx.json").write_text("{}", encoding="utf-8"),
        }
        for name, change in changes.items():
            with self.subTest(name), self.assertRaises(ValueError):
                self.translated(change)


if __name__ == "__main__":
    unittest.main()
