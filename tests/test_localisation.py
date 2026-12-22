import json
import pathlib
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))

import localisation


class LocalisationTest(unittest.TestCase):
    def errors(self, entry, english="Save {name}", tag="de"):
        with tempfile.TemporaryDirectory() as folder:
            for locale, messages in (("en", {"save": {"text": english}}), (tag, {"save": entry})):
                pathlib.Path(folder, f"{locale}.json").write_text(
                    json.dumps({"locale": locale, "name": locale, "messages": messages}), encoding="utf-8")
            return localisation.load(pathlib.Path(folder))

    @staticmethod
    def entry(text, english="Save {name}", status="machine-translated"):
        return {"text": text, "source": localisation.digest(english), "status": status}

    def test_repository_resources_and_generated_module_are_valid(self):
        catalogues, errors = localisation.load(localisation.LOCALES)
        self.assertEqual(errors, [])
        self.assertEqual(localisation.OUTPUT.read_text(encoding="utf-8"), localisation.render(catalogues))

    def test_broken_translations_are_rejected(self):
        for text in ("{nam} speichern", "Speichern", "{name speichern", "", "a\u0308 {name}", "\ufffd {name}", 3):
            with self.subTest(text=text):
                self.assertTrue(self.errors(self.entry(text))[1])
        self.assertTrue(self.errors(self.entry("{name} speichern", status="reviewed"))[1])
        self.assertTrue(self.errors({"text": "{name} speichern"})[1])

    def test_duplicate_keys_and_unknown_locales_are_rejected(self):
        with tempfile.TemporaryDirectory() as folder:
            pathlib.Path(folder, "en.json").write_text(
                '{"locale":"en","name":"English","messages":{"a":{"text":"A"},"a":{"text":"B"}}}', encoding="utf-8")
            pathlib.Path(folder, "xx.json").write_text('{"locale":"xx","name":"X","messages":{}}', encoding="utf-8")
            errors = localisation.load(pathlib.Path(folder))[1]
        self.assertTrue(any("duplicate key" in error for error in errors))
        self.assertTrue(any(error.startswith("xx:") for error in errors))

    def test_plural_forms_follow_the_language(self):
        english = {"one": "{n} file", "other": "{n} files"}
        forms = {"one": "{n} plik", "few": "{n} pliki", "many": "{n} plików", "other": "{n} pliku"}
        self.assertEqual(self.errors(self.entry(forms, english), english, "pl")[1], [])
        self.assertTrue(self.errors(self.entry(english, english), english, "pl")[1])

    def test_stale_translation_is_allowed_but_not_shipped(self):
        catalogues, errors = self.errors(self.entry("Sichern", "Save"))
        self.assertEqual(errors, [])
        self.assertEqual(localisation.current(catalogues, "de"), {})
        self.assertIn("1 stale", localisation.report(catalogues))


if __name__ == "__main__":
    unittest.main()
