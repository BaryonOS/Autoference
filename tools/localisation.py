#!/usr/bin/env python3
"""Check translation resources and generate the module that the interface loads.

Source: essential/locales/en.json. Every other <language code>.json file
translates it. An entry records the hash of the English text it was translated from, so an
edited source marks its translations stale without a separate register.

Broken resources fail. Missing, stale and obsolete translations are only counted:
each falls back to English or is dropped, and none may block unrelated work.

Usage: localisation.py --check | --write
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import unicodedata
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LOCALES = ROOT / "essential/locales"
OUTPUT = ROOT / "essential/frontend-src/messages.ts"
SOURCE = "en"
# A critical message is shown in a language only with one of these statuses.
# `imported` is the Dutch text that predates these files; the list below pins it.
APPROVED = ("independently-reviewed", "imported")
IMPORTED = "imported.txt"
# "imported" predates this format and has no recorded review. A status describes
# who checked the wording; it never follows from passing this script.
STATUSES = ("imported", "machine-translated", "linguistically-reviewed", "independently-reviewed")
# CLDR cardinal categories for the 24 official EU languages.
PLURALS = {
    **dict.fromkeys("bg da de el en et fi hu nl sv".split(), {"one", "other"}),
    **dict.fromkeys("es fr it pt".split(), {"one", "many", "other"}),
    **dict.fromkeys("cs lt sk".split(), {"one", "few", "many", "other"}),
    **dict.fromkeys("hr ro".split(), {"one", "few", "other"}),
    "ga": {"one", "two", "few", "many", "other"},
    "lv": {"zero", "one", "other"},
    "mt": {"one", "two", "few", "many", "other"},
    "pl": {"one", "few", "many", "other"},
    "sl": {"one", "two", "few", "other"},
}
KEY = re.compile(r"[a-z][a-z0-9_-]*")
PLACEHOLDER = re.compile(r"\{([a-z][a-z0-9_]*)\}")


def digest(text: str | dict[str, str]) -> str:
    raw = text if isinstance(text, str) else json.dumps(text, ensure_ascii=False, sort_keys=True)
    return hashlib.sha256(raw.encode()).hexdigest()[:8]


def unique(pairs: list[tuple[str, object]]) -> dict[str, object]:
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("duplicate key")
    return result


def text_errors(tag: str, text: object) -> list[str]:
    if isinstance(text, dict):
        if set(text) != PLURALS[tag]:
            return [f"plural forms must be {sorted(PLURALS[tag])}"]
        forms = list(text.values())
    else:
        forms = [text]
    errors = []
    for form in forms:
        if not isinstance(form, str) or not form.strip():
            errors.append("empty or non-text message")
        elif form != unicodedata.normalize("NFC", form):
            errors.append("text is not NFC")
        elif any(unicodedata.category(c) in ("Cc", "Cf", "Cs", "Co", "Cn", "Zl", "Zp") and c != "\u00ad"
                 or c == "\ufffd" for c in form):
            errors.append("control, invisible, unassigned or replacement character")
        elif re.search(r"[{}]", PLACEHOLDER.sub("", form)):
            errors.append("malformed placeholder")
    return errors


def import_digest(key: str, english: object, text: object) -> str:
    return digest(json.dumps([key, english, text], ensure_ascii=False))


def names(text: str | dict[str, str]) -> set[str]:
    return set(PLACEHOLDER.findall(text if isinstance(text, str) else " ".join(text.values())))


def entry_errors(tag: str, entry: object) -> list[str]:
    """Errors in one entry's own fields, whatever the English says."""
    if not isinstance(entry, dict):
        return ["entry must be an object"]
    errors = text_errors(tag, entry.get("text"))
    if tag == SOURCE:
        if not set(entry) <= {"text", "context", "critical", "max"}:
            errors.append("unknown field")
        if "context" in entry and not (isinstance(entry["context"], str) and entry["context"].strip()):
            errors.append("context must be text")
        if entry.get("critical", True) is not True:
            errors.append("critical is either true or absent")
        if "max" in entry and not (type(entry["max"]) is int and entry["max"] > 0):
            errors.append("max must be a positive whole number")
    else:
        if set(entry) != {"text", "source", "status"}:
            errors.append("needs exactly text, source and status")
        if entry.get("status") not in STATUSES:
            errors.append("unknown status")
        elif entry["status"] == "imported" and tag != "nl":
            errors.append("only the Dutch text that predates this format is imported")
        if not isinstance(entry.get("source"), str) or not re.fullmatch(r"[0-9a-f]{8}", entry["source"]):
            errors.append("source must be eight hexadecimal digits")
    return errors


def too_long(text: str | dict[str, str], limit: int | None) -> bool:
    forms = [text] if isinstance(text, str) else text.values()
    return limit is not None and any(len(form) > limit for form in forms)


def is_current(source: dict, key: str, entry: dict) -> bool:
    """Whether the entry translates the English text as it is now."""
    return key in source and entry["source"] == digest(source[key]["text"])


def load(folder: Path) -> tuple[dict[str, dict], list[str]]:
    catalogues, errors = {}, []
    listed = folder / IMPORTED
    imported = set(listed.read_text(encoding="utf-8").split()) if listed.is_file() else set()
    for path in sorted(folder.glob("*.json")):
        tag = path.stem
        try:
            data = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)
        except ValueError as error:  # includes JSON and UTF-8 decoding errors
            errors.append(f"{tag}: {error}")
            continue
        if tag not in PLURALS or not isinstance(data, dict) or data.get("locale") != tag:
            errors.append(f"{tag}: unsupported or mismatched locale")
        elif (not isinstance(data.get("name"), str) or not data["name"].strip()
              or not isinstance(data.get("messages"), dict)):
            errors.append(f"{tag}: name and messages are required")
        else:
            catalogues[tag] = data
    if SOURCE not in catalogues:
        return catalogues, errors + ["en: no usable source catalogue"]
    source = catalogues[SOURCE]["messages"]
    broken = {key for key, entry in source.items() if entry_errors(SOURCE, entry)}
    for tag, data in catalogues.items():
        for key, entry in data["messages"].items():
            where = f"{tag}.{key}"
            if not KEY.fullmatch(key):
                errors.append(f"{where}: invalid key")
                continue
            found = entry_errors(tag, entry)
            errors += [f"{where}: {error}" for error in found]
            if found or key in broken:
                continue
            if tag == SOURCE:
                if too_long(entry["text"], entry.get("max")):
                    errors.append(f"{where}: longer than max")
                continue
            # Obsolete and stale entries are not shipped (see current()), so only
            # a translation of the present English text must agree with it.
            if not is_current(source, key, entry):
                continue
            english = source[key]["text"]
            if entry["status"] == "imported" and import_digest(key, english, entry["text"]) not in imported:
                errors.append(f"{where}: imported is only for the Dutch text listed in {IMPORTED}")
            if isinstance(english, dict) != isinstance(entry["text"], dict):
                errors.append(f"{where}: plural structure differs from English")
            elif names(english) != names(entry["text"]):
                errors.append(f"{where}: placeholders differ from English")
            elif too_long(entry["text"], source[key].get("max")):
                errors.append(f"{where}: longer than max")
    return catalogues, errors


def current(catalogues: dict[str, dict], tag: str) -> dict[str, str | dict[str, str]]:
    """Messages safe to show. The others fall back to English: a stale one,
    because an outdated warning is worse than an untranslated one, and a
    critical one that no person has approved."""
    source = catalogues[SOURCE]["messages"]
    return {
        key: entry["text"]
        for key, entry in catalogues[tag]["messages"].items()
        if tag == SOURCE or is_current(source, key, entry)
        and (not source[key].get("critical") or entry["status"] in APPROVED)
    }


def offered(catalogues: dict[str, dict], tag: str) -> bool:
    """Whether users may choose the language: every message is shown in it."""
    return len(current(catalogues, tag)) == len(catalogues[SOURCE]["messages"])


def unsupported(catalogues: dict[str, dict]) -> list[str]:
    """English messages the interface cannot show yet: app.ts neither fills in
    values nor chooses a plural form. Add that there together with the message."""
    return [key for key, entry in catalogues[SOURCE]["messages"].items()
            if isinstance(entry["text"], dict) or names(entry["text"])]


def render(catalogues: dict[str, dict]) -> str:
    def js(value: object) -> str:
        return json.dumps(value, ensure_ascii=False, indent=2)

    tags = [SOURCE] + sorted(set(catalogues) - {SOURCE})
    texts = {tag: current(catalogues, tag) for tag in tags}
    return (
        "// Generated by tools/localisation.py from essential/locales. Do not edit.\n"
        f"export type Language = {' | '.join(json.dumps(tag) for tag in tags)};\n"
        f"export const languageNames: Record<Language, string> = {js({t: catalogues[t]['name'] for t in tags})};\n"
        "// Languages users may choose; see offered() in tools/localisation.py.\n"
        "export const offeredLanguages: readonly Language[] = "
        f"{json.dumps([tag for tag in tags if offered(catalogues, tag)])};\n"
        f"export const messages: Record<Language, Record<string, string>> = {js(texts)};\n"
    )


def report(catalogues: dict[str, dict]) -> str:
    source = catalogues[SOURCE]["messages"]
    critical = {key for key, entry in source.items() if entry.get("critical")}
    lines = [f"{SOURCE}: {len(source)} messages, {len(critical)} critical"]
    for tag in sorted(set(catalogues) - {SOURCE}):
        entries = catalogues[tag]["messages"]
        fresh = {key for key, entry in entries.items() if is_current(source, key, entry)}
        known = set(entries) & set(source)
        lines.append(
            f"{tag}: {len(fresh)}/{len(source)} current, {len(known) - len(fresh)} stale, "
            f"{len(source) - len(known)} missing, {len(entries) - len(known)} obsolete; "
            f"critical shown {len(critical & set(current(catalogues, tag)))}/{len(critical)}, independently reviewed "
            f"{sum(entries[key]['status'] == 'independently-reviewed' for key in critical & fresh)}; "
            f"{'offered' if offered(catalogues, tag) else 'not offered'}"
        )
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--write", action="store_true")
    write = parser.parse_args().write
    catalogues, errors = load(LOCALES)
    if not errors:
        errors = [f"en.{key}: app.ts cannot yet fill in values or choose plural forms"
                  for key in unsupported(catalogues)]
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    output = render(catalogues)
    if write:
        OUTPUT.write_text(output, encoding="utf-8", newline="\n")
    elif not OUTPUT.is_file() or OUTPUT.read_text(encoding="utf-8") != output:
        print(f"{OUTPUT.name} is out of date; run tools/localisation.py --write", file=sys.stderr)
        return 1
    print(report(catalogues))
    return 0


if __name__ == "__main__":
    sys.exit(main())
