import json
import pathlib
import re
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))

import localisation


class LocalisationTest(unittest.TestCase):
    def load(self, entry, english="Save {name}", tag="de", **source_fields):
        """Load an English catalogue with one message and one translation of it."""
        source = english if isinstance(english, dict) and "text" in english else {"text": english}
        with tempfile.TemporaryDirectory() as folder:
            for locale, messages in (("en", {"save": source | source_fields}), (tag, entry)):
                pathlib.Path(folder, f"{locale}.json").write_text(
                    json.dumps({"locale": locale, "name": locale, "messages": messages}), encoding="utf-8")
            return localisation.load(pathlib.Path(folder))

    def assert_error(self, expected, errors):
        self.assertTrue(any(expected in error for error in errors), (expected, errors))

    @staticmethod
    def entry(text, english="Save {name}", status="machine-translated"):
        return {"text": text, "source": localisation.digest(english), "status": status}

    def test_repository_resources_and_generated_module_are_valid(self):
        catalogues, errors = localisation.load(localisation.LOCALES)
        self.assertEqual(errors, [])
        self.assertEqual(localisation.unsupported(catalogues), [])
        self.assertEqual(localisation.OUTPUT.read_text(encoding="utf-8"), localisation.render(catalogues))

    def test_every_key_in_the_page_has_an_english_message(self):
        page = (ROOT / "essential/frontend/index.html").read_text(encoding="utf-8")
        english = json.loads((localisation.LOCALES / "en.json").read_text(encoding="utf-8"))["messages"]
        keys = set(re.findall(r'data-i18n="([^"]+)"', page))
        self.assertTrue(keys)
        self.assertEqual(keys - set(english), set())

    def test_broken_translations_are_rejected(self):
        cases = (
            ("{nam} speichern", "placeholders differ"),
            ("Speichern", "placeholders differ"),
            ("{name speichern", "malformed placeholder"),
            ("", "empty or non-text"),
            (3, "empty or non-text"),
            ("a\u0308 {name}", "not NFC"),
            ("\ufffd {name}", "replacement character"),
            ("\u202e{name} speichern", "invisible"),
        )
        for text, expected in cases:
            with self.subTest(text=text):
                self.assert_error(expected, self.load({"save": self.entry(text)})[1])
        good = "{name} speichern"
        self.assert_error("unknown status", self.load({"save": self.entry(good, status="reviewed")})[1])
        self.assert_error("only the Dutch", self.load({"save": self.entry(good, status="imported")})[1])
        self.assert_error("needs exactly", self.load({"save": {"text": good}})[1])
        self.assert_error("eight hexadecimal", self.load(
            {"save": {"text": good, "source": 12345678, "status": "machine-translated"}})[1])
        self.assert_error("de.save: longer than max", self.load({"save": self.entry(good)}, max=12)[1])

    def test_broken_source_entries_are_rejected(self):
        for fields, expected in (({"critical": "yes"}, "critical is either true or absent"),
                                 ({"critical": False}, "critical is either true or absent"),
                                 ({"note": "x"}, "unknown field"),
                                 ({"context": ""}, "context must be text"),
                                 ({"max": 0}, "max must be a positive whole number"),
                                 ({"max": 4}, "en.save: longer than max")):
            with self.subTest(fields=fields):
                self.assert_error(expected, self.load({}, **fields)[1])
        self.assertEqual(self.load({}, critical=True, context="Button", max=20)[1], [])

    def test_duplicate_keys_and_unknown_locales_are_rejected(self):
        with tempfile.TemporaryDirectory() as folder:
            pathlib.Path(folder, "en.json").write_text(
                '{"locale":"en","name":"English","messages":{"a":{"text":"A"},"a":{"text":"B"}}}', encoding="utf-8")
            pathlib.Path(folder, "xx.json").write_text('{"locale":"xx","name":"X","messages":{}}', encoding="utf-8")
            errors = localisation.load(pathlib.Path(folder))[1]
        self.assert_error("duplicate key", errors)
        self.assert_error("xx: unsupported or mismatched locale", errors)

    def test_plural_forms_follow_the_language(self):
        english = {"one": "{n} file", "other": "{n} files"}
        forms = {"one": "{n} plik", "few": "{n} pliki", "many": "{n} plików", "other": "{n} pliku"}
        self.assertEqual(self.load({"save": self.entry(forms, english)}, english, "pl")[1], [])
        self.assert_error("plural forms must be", self.load({"save": self.entry(english, english)}, english, "pl")[1])
        self.assert_error("plural structure differs", self.load({"save": self.entry("{n} Dateien", english)}, english)[1])

    def test_stale_and_obsolete_translations_are_allowed_but_not_shipped(self):
        english = {"one": "{n} file", "other": "{n} files"}
        for text, source in (("Sichern", "Save"), ("Sichern", english)):
            with self.subTest(source=source):
                catalogues, errors = self.load({"save": self.entry(text, "Store"),
                                                "gone": self.entry("Weg", "Gone")}, source)
                self.assertEqual(errors, [])
                self.assertEqual(localisation.current(catalogues, "de"), {})
                self.assertIn("0/1 current, 1 stale, 0 missing, 1 obsolete", localisation.report(catalogues))
                self.assertIn('offeredLanguages: readonly Language[] = ["en"]', localisation.render(catalogues))

    def test_language_is_offered_only_when_complete_and_critical_text_is_approved(self):
        def is_offered(status, tag="de", **source_fields):
            catalogues, errors = self.load({"save": self.entry("Sichern", "Save", status)}, "Save", tag, **source_fields)
            self.assertEqual(errors, [])
            return localisation.offered(catalogues, tag)

        self.assertTrue(is_offered("machine-translated"))
        self.assertFalse(is_offered("machine-translated", critical=True))
        self.assertFalse(is_offered("linguistically-reviewed", critical=True))
        self.assertTrue(is_offered("independently-reviewed", critical=True))
        self.assertTrue(is_offered("imported", "nl", critical=True))
        catalogues, _ = self.load({}, "Save")
        self.assertFalse(localisation.offered(catalogues, "de"))

    def test_messages_the_interface_cannot_show_yet_are_named(self):
        self.assertEqual(localisation.unsupported(self.load({})[0]), ["save"])
        self.assertEqual(localisation.unsupported(self.load({}, {"one": "a file", "other": "files"})[0]), ["save"])
        self.assertEqual(localisation.unsupported(self.load({}, "Save")[0]), [])


if __name__ == "__main__":
    unittest.main()
