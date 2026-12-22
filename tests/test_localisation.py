import contextlib
import io
import json
import pathlib
import re
import subprocess
import sys
import tempfile
import unittest
import unittest.mock

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))

import localisation


class LocalisationTest(unittest.TestCase):
    def load(self, entry, english="Save", tag="de", listed=None, top=None, **source_fields):
        """Load an English catalogue with one message and one translation of it."""
        with tempfile.TemporaryDirectory() as folder:
            for locale, messages in (("en", {"save": {"text": english} | source_fields}), (tag, entry)):
                data = {"format": 1, "locale": locale, "name": locale, "messages": messages}
                pathlib.Path(folder, f"{locale}.json").write_text(
                    json.dumps({k: v for k, v in (data | (top or {})).items() if v is not None} if locale == tag else data), encoding="utf-8")
            for status, pins in (listed or {}).items():
                pathlib.Path(folder, localisation.LISTED[status]).write_text("\n".join(pins), encoding="utf-8")
            return localisation.load(pathlib.Path(folder))

    def assert_error(self, expected, errors):
        self.assertTrue(any(expected in error for error in errors), (expected, errors))

    @staticmethod
    def entry(text, english="Save", status="machine-translated"):
        return {"text": text, "source": localisation.digest(english), "status": status}

    def test_repository_resources_and_generated_module_are_valid(self):
        catalogues, errors = localisation.load(localisation.LOCALES)
        self.assertEqual(errors, [])
        self.assertEqual(localisation.OUTPUT.read_text(encoding="utf-8"), localisation.render(catalogues))
        self.assertEqual(localisation.NATIVE_OUTPUT.read_text(encoding="utf-8"), localisation.render_native(catalogues))

    def test_every_key_in_the_page_has_an_english_message(self):
        page = (ROOT / "essential/frontend/index.html").read_text(encoding="utf-8")
        english = json.loads((localisation.LOCALES / "en.json").read_text(encoding="utf-8"))["messages"]
        keys = set(re.findall(r'data-i18n="([^"]+)"', page))
        self.assertTrue(keys)
        self.assertEqual(keys - set(english), set())

    def test_broken_translations_are_rejected(self):
        cases = (
            ("{Name} speichern", "braces are reserved"),
            ("{name} speichern", "same {values}"),
            ("Spei\nchern", "line break"),
            ("Speichern}", "braces are reserved"),
            ("{Speichern", "braces are reserved"),
            ("", "empty or non-text"),
            (3, "empty or non-text"),
            ({"one": "Datei", "other": "Dateien"}, "empty or non-text"),
            ("Speichern ", "white space"),
            ("\n Speichern", "white space"),
            ("Spa\u0308ter", "not NFC"),
            ("\ufffd Speichern", "replacement character"),
            ("\u202eSpeichern", "invisible"),
            ("Jetzt\u2028speichern", "invisible"),
            ("Jetzt\x07 speichern", "invisible"),
        )
        for text, expected in cases:
            with self.subTest(text=text):
                self.assert_error(expected, self.load({"save": self.entry(text)})[1])
        good = "Speichern"
        self.assertEqual(self.load({"save": self.entry("Spei\u00adchern")})[1], [])  # a soft hyphen is allowed
        self.assert_error("invalid key", self.load({"Save": self.entry(good)})[1])
        self.assert_error("eight hexadecimal", self.load(
            {"save": {"text": good, "source": "ABCDEF12", "status": "machine-translated"}})[1])
        self.assert_error("unknown status", self.load({"save": self.entry(good, status="reviewed")})[1])
        self.assert_error("needs exactly", self.load({"save": {"text": good}})[1])
        self.assert_error("eight hexadecimal", self.load(
            {"save": {"text": good, "source": 12345678, "status": "machine-translated"}})[1])
        self.assert_error("de.save: longer than max", self.load({"save": self.entry(good)}, max=8)[1])

    def test_broken_source_entries_are_rejected(self):
        for fields, expected in (({"critical": "yes"}, "critical is either true or absent"),
                                 ({"critical": False}, "critical is either true or absent"),
                                 ({"note": "x"}, "unknown field"),
                                 ({"context": ""}, "context must be text"),
                                 ({"max": 0}, "max must be a positive whole number"),
                                 ({"max": 3}, "en.save: longer than max")):
            with self.subTest(fields=fields):
                self.assert_error(expected, self.load({}, **fields)[1])
        self.assertEqual(self.load({}, critical=True, context="Button", max=20)[1], [])

    def test_duplicate_keys_and_unknown_locales_are_rejected(self):
        with tempfile.TemporaryDirectory() as folder:
            pathlib.Path(folder, "en.json").write_text(
                '{"format":1,"locale":"en","name":"English","messages":{"a":{"text":"A"},"a":{"text":"B"}}}', encoding="utf-8")
            pathlib.Path(folder, "xx.json").write_text('{"format":1,"locale":"xx","name":"X","messages":{}}', encoding="utf-8")
            errors = localisation.load(pathlib.Path(folder))[1]
        self.assert_error("duplicate key", errors)
        self.assert_error("xx: unsupported or mismatched locale", errors)

    def test_file_structure_is_strict(self):
        cases = (({"format": 2}, "format must be 1"), ({"format": True}, "format must be 1"),
                 ({"format": None}, "format must be 1"), ({"note": "x"}, "needs exactly"), ({"messages": []}, "needs exactly"),
                 ({"name": ""}, "name must be"), ({"name": "x" * 41}, "name must be"), ({"name": "\u202ex"}, "name must be"))
        for top, expected in cases:
            with self.subTest(top=top):
                self.assert_error(expected, self.load({}, top=top)[1])

    def test_source_hash_is_the_documented_one(self):
        # First eight digits of the SHA-256 of the UTF-8 bytes; another reader must reproduce these.
        self.assertEqual(localisation.digest("Save"), "1509f561")
        self.assertEqual(localisation.digest("Größe"), "aedc3f80")

    def test_stale_and_obsolete_translations_are_allowed_but_not_shipped(self):
        catalogues, errors = self.load({"save": self.entry("Sichern", "Store"), "gone": self.entry("Weg", "Gone")})
        self.assertEqual(errors, [])
        self.assertEqual(localisation.current(catalogues, "de"), {})
        self.assertIn("0/1 current, 1 stale, 0 missing, 1 obsolete", localisation.report(catalogues))
        self.assertIn('offeredLanguages: readonly Language[] = ["en"]', localisation.render(catalogues))

    def test_a_language_with_one_of_two_messages_is_not_offered(self):
        catalogues, _ = self.load({"save": self.entry("Sichern")})
        self.assertTrue(localisation.offered(catalogues, "de"))
        catalogues["en"]["messages"]["open"] = {"text": "Open"}
        self.assertEqual(localisation.current(catalogues, "de"), {"save": "Sichern"})
        self.assertFalse(localisation.offered(catalogues, "de"))

    def test_critical_text_is_shown_only_after_verification_and_never_blocks_a_language(self):
        def shown(status, tag="de", **fields):
            catalogues, errors = self.load({"save": self.entry("Sichern", "Save", status)}, "Save", tag, **fields)
            self.assertEqual(errors, [])
            self.assertTrue(localisation.offered(catalogues, tag))
            return "Sichern" in localisation.render(catalogues)

        def listed(status, tag="de"):
            return {status: [localisation.text_digest(tag, "save", {"text": "Save", "critical": True}, "Sichern")]}

        self.assertTrue(shown("machine-translated"))
        self.assertFalse(shown("machine-translated", critical=True))
        self.assertTrue(shown("ai-verified", critical=True, listed=listed("ai-verified")))
        self.assertTrue(shown("human-reviewed", critical=True, listed=listed("human-reviewed")))

    def test_a_status_holds_only_for_the_exact_text_that_was_listed(self):
        for status, tag in (("ai-verified", "nl"), ("human-reviewed", "de")):
            new = {"save": self.entry("Bewaren", "Save", status)}
            self.assert_error("is only for a text listed", self.load(new, "Save", tag)[1])
            pins = {status: [localisation.text_digest(tag, "save", {"text": "Save"}, "Opslaan")]}
            self.assert_error("is only for a text listed", self.load(new, "Save", tag, listed=pins)[1])
            pins = {status: [localisation.text_digest(tag, "save", {"text": "Save"}, "Bewaren")]}
            self.assertEqual(self.load(new, "Save", tag, listed=pins)[1], [])
            became_critical = self.load(new, "Save", tag, listed=pins, critical=True)[1]
            self.assert_error("is only for a text listed", became_critical)

    def test_check_passes_on_the_repository_and_fails_on_a_stale_module(self):
        tool = [sys.executable, str(ROOT / "tools/localisation.py")]
        self.assertEqual(subprocess.run(tool + ["--check"], capture_output=True).returncode, 0)
        for output in ("OUTPUT", "NATIVE_OUTPUT"):
            with self.subTest(output=output), tempfile.TemporaryDirectory() as folder, \
                    unittest.mock.patch.object(localisation, output, pathlib.Path(folder, "missing")), \
                    unittest.mock.patch.object(sys, "argv", ["x", "--check"]), \
                    contextlib.redirect_stderr(io.StringIO()) as stderr:
                self.assertEqual(localisation.main(), 1)
                self.assertIn("out of date", stderr.getvalue())

    def test_native_labels_need_usable_access_keys(self):
        for text in ("_Datei", "D_atei"):
            self.assertEqual(localisation.value_errors("native_x", "_File", text), [])
        for text in ("Datei", "Datei_", "_ Datei", "_Da_tei"):
            self.assertTrue(localisation.value_errors("native_x", "_File", text), text)
        self.assertEqual(localisation.value_errors("native_x", "_File _Path", "_Datei _datei"), ["uses one access key twice"])

    def test_the_program_fills_every_native_value(self):
        source = "".join(path.read_text(encoding="utf-8") for path in (ROOT / "essential/src-tauri/src").rglob("*.rs")
                         if path.name != "native_text.rs")
        english = json.loads((ROOT / "locales/en.json").read_text(encoding="utf-8"))["messages"]
        for key, message in english.items():
            if key.startswith(localisation.NATIVE):
                for value in localisation.VALUE.findall(message["text"]):
                    self.assertIn(f'"{value}"', source, key)


if __name__ == "__main__":
    unittest.main()
