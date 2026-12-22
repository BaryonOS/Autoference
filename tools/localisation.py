#!/usr/bin/env python3
"""Check translation resources and generate the module that the interface loads.

Source: essential/locales/en.json. Every other <BCP 47 tag>.json file translates
it. An entry records the hash of the English text it was translated from, so an
edited source marks its translations stale without a separate register.

Broken resources fail. Missing and stale translations are only counted: a missing
one falls back to English per message, and neither may block unrelated work.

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
        elif any(unicodedata.category(c) in ("Cc", "Cs", "Co", "Cn") or c == "\ufffd" for c in form):
            errors.append("control, unassigned or replacement character")
        elif re.search(r"[{}]", PLACEHOLDER.sub("", form)):
            errors.append("malformed placeholder")
    return errors


def names(text: str | dict[str, str]) -> set[str]:
    return set(PLACEHOLDER.findall(text if isinstance(text, str) else " ".join(text.values())))


def load(folder: Path) -> tuple[dict[str, dict], list[str]]:
    catalogues, errors = {}, []
    for path in sorted(folder.glob("*.json")):
        tag = path.stem
        try:
            data = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)
        except ValueError as error:  # includes JSON and UTF-8 decoding errors
            errors.append(f"{tag}: {error}")
            continue
        if tag not in PLURALS or not isinstance(data, dict) or data.get("locale") != tag:
            errors.append(f"{tag}: unsupported or mismatched locale")
        elif not isinstance(data.get("name"), str) or not isinstance(data.get("messages"), dict):
            errors.append(f"{tag}: name and messages are required")
        else:
            catalogues[tag] = data
    if SOURCE not in catalogues:
        return catalogues, errors + ["en: no usable source catalogue"]
    source = catalogues[SOURCE]["messages"]
    for tag, data in catalogues.items():
        for key, entry in data["messages"].items():
            where = f"{tag}.{key}"
            if not KEY.fullmatch(key) or not isinstance(entry, dict):
                errors.append(f"{where}: invalid key or entry")
                continue
            found = text_errors(tag, entry.get("text"))
            errors += [f"{where}: {error}" for error in found]
            if tag == SOURCE:
                continue
            if key not in source:
                errors.append(f"{where}: not in the English source")
                continue
            if entry.get("status") not in STATUSES or not re.fullmatch(r"[0-9a-f]{8}", str(entry.get("source"))):
                errors.append(f"{where}: status or source hash is invalid")
            english = source[key].get("text") if isinstance(source[key], dict) else None
            if found or not english or text_errors(SOURCE, english):
                continue
            if isinstance(english, dict) != isinstance(entry["text"], dict):
                errors.append(f"{where}: plural structure differs from English")
            # A stale translation may keep an old placeholder until it is updated,
            # but it is not shipped (see current()).
            elif entry.get("source") == digest(english) and names(english) != names(entry["text"]):
                errors.append(f"{where}: placeholders differ from English")
    return catalogues, errors


def current(catalogues: dict[str, dict], tag: str) -> dict[str, str | dict[str, str]]:
    """Messages safe to show. A stale one falls back to English: showing an
    outdated warning is worse than showing it untranslated."""
    source = catalogues[SOURCE]["messages"]
    return {
        key: entry["text"]
        for key, entry in catalogues[tag]["messages"].items()
        if tag == SOURCE or entry["source"] == digest(source[key]["text"])
    }


def render(catalogues: dict[str, dict]) -> str:
    def js(value: object) -> str:
        return json.dumps(value, ensure_ascii=False, indent=2)

    tags = [SOURCE] + sorted(set(catalogues) - {SOURCE})
    texts = {tag: current(catalogues, tag) for tag in tags}
    complete = [tag for tag in tags if len(texts[tag]) == len(texts[SOURCE])]
    return (
        "// Generated by tools/localisation.py from essential/locales. Do not edit.\n"
        f"export type Language = {' | '.join(json.dumps(tag) for tag in tags)};\n"
        f"export const languageNames: Record<Language, string> = {js({t: catalogues[t]['name'] for t in tags})};\n"
        "// Languages offered to users: every message is translated and current.\n"
        f"export const completeLanguages: readonly Language[] = {json.dumps(complete)};\n"
        # shortcut: plain strings only, so the first plural message fails to compile;
        # add Intl.PluralRules selection in app.ts together with that message.
        f"export const messages: Record<Language, Record<string, string>> = {js(texts)};\n"
    )


def report(catalogues: dict[str, dict]) -> str:
    source = catalogues[SOURCE]["messages"]
    critical = {key for key, entry in source.items() if entry.get("critical")}
    lines = [f"{SOURCE}: {len(source)} messages, {len(critical)} critical"]
    for tag in sorted(set(catalogues) - {SOURCE}):
        entries, shown = catalogues[tag]["messages"], current(catalogues, tag)
        reviewed = sum(entries[k]["status"] == "independently-reviewed" for k in critical & set(shown))
        lines.append(
            f"{tag}: {len(shown)}/{len(source)} current, {len(entries) - len(shown)} stale, "
            f"{len(source) - len(entries)} missing; critical independently reviewed {reviewed}/{len(critical)}"
        )
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--write", action="store_true")
    write = parser.parse_args().write
    catalogues, errors = load(LOCALES)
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
