"""Checks for the generated Autoference website."""

import contextlib
import importlib.util
import io
import tempfile
import unittest
import unittest.mock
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
        self.links, self.tags, self.meta, self.title, self.in_title = [], [], {}, "", False

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        self.tags.append(tag)
        if tag == "a":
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
                self.assertEqual(path.read_text(encoding="utf-8"), content)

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
        routes = {self.builder.route(slug) for slug, _, _ in self.builder.PAGES}
        blob = "https://github.com/BaryonOS/Autoference/blob/main/"
        for path, content in self.pages.items():
            route = "/" + "/".join(path.relative_to(self.builder.PUBLIC).parts[:-1]) + "/"
            route = route.replace("//", "/")
            with self.subTest(path=path.relative_to(self.builder.PUBLIC)):
                page = Page()
                page.feed(content)
                self.assertNotIn("$", content.replace("$HOME", ""))
                self.assertFalse({"script", "form", "iframe", "style"} & set(page.tags))
                self.assertNotRegex(content, r"\son[a-z]+=")
                self.assertIn('<main id="main"', content)
                self.assertIn(f'href="{route}" aria-current="page"', content)
                self.assertEqual(page.tags.count("h1"), 1)
                self.assertIn(content.count('aria-current="page"'), (1, 2))
                self.assertEqual(page.meta["og:title"], page.title)
                self.assertEqual(page.meta["og:description"], page.meta["description"])
                self.assertTrue(page.meta["canonical"].startswith(self.builder.SITE_URL + "/"))
                for href in page.links:
                    if href.startswith("/"):
                        self.assertIn(href, routes)
                    else:
                        self.assertTrue(href.startswith(("https://", "#")), href)
                    if href.startswith(blob):
                        self.assertTrue((ROOT / href[len(blob):]).is_file(), href)

    def test_sitemap_lists_every_page(self):
        sitemap = self.outputs[self.builder.PUBLIC / "sitemap.xml"]
        for slug, _, _ in self.builder.PAGES:
            self.assertIn(f"<loc>{self.builder.SITE_URL}{self.builder.route(slug)}</loc>", sitemap)


if __name__ == "__main__":
    unittest.main()
