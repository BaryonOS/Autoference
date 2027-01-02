#!/usr/bin/env python3
"""Check translation resources and generate the module that the interface loads.

Source: locales/en.json. Every other <language code>.json file translates it. An
entry records the hash of the English text it was translated from, so an edited
source marks its translations stale without a separate register.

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
LOCALES = ROOT / "locales"
OUTPUT = ROOT / "essential/frontend-src/messages.ts"
NATIVE_OUTPUT = ROOT / "essential/src-tauri/src/native_text.rs"
# Keys with this prefix are texts of native dialogs. Only copy outcomes also appear in the status area.
NATIVE = "native_"
COPY_RESULTS = (
    "native_deleted_message", "native_reselect_message", "native_records_message",
    "native_copy_io_message", "native_not_deleted_message", "native_finish_done", "native_finish_failed",
)
SOURCE = "en"
# A critical message is shown in a language only with one of these statuses.
# "ai-verified" text went through the procedure in docs/development/localisation.md; no person read it.
# Each holds only for texts listed in its file, so an edited text loses it.
LISTED = {status: f"{status}.txt" for status in ("human-reviewed", "ai-verified")}
# A status describes who checked the wording; it never follows from passing this script.
STATUSES = ("machine-translated", *LISTED)
FORMAT = 1
TAGS = frozenset("bg cs da de el en es et fi fr ga hr hu it lt lv mt nl pl pt ro sk sl sv".split())
KEY = re.compile(r"[a-z][a-z0-9_-]*")
VALUE = re.compile(r"\{[a-z]+\}")
ACCESS_KEY = re.compile(r"_\w")


def digest(text: str) -> str:
    return hashlib.sha256(text.encode()).hexdigest()[:8]


def unique(pairs: list[tuple[str, object]]) -> dict[str, object]:
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("duplicate key")
    return result


def text_errors(text: object) -> list[str]:
    if not isinstance(text, str) or not text:
        return ["empty or non-text message"]
    errors = []
    if text != text.strip():
        errors.append("white space at the start or end")
    if text != unicodedata.normalize("NFC", text):
        errors.append("text is not NFC")
    if any(unicodedata.category(c) in ("Cc", "Cf", "Cs", "Co", "Cn", "Zl", "Zp") and c not in "\u00ad\n"
           or c == "\ufffd" for c in text):
        errors.append("control, invisible, unassigned or replacement character")
    if re.search(r"[{}]", VALUE.sub("", text)):
        errors.append("braces are reserved for values such as {count}")
    return errors


def text_digest(tag: str, key: str, message: dict, text: str) -> str:
    # A message that becomes critical later needs the stricter procedure, so its pins lapse.
    return digest(json.dumps([tag, key, message["text"], message.get("critical", False), text], ensure_ascii=False))


def entry_errors(tag: str, entry: object) -> list[str]:
    """Errors in one entry's own fields, whatever the English says."""
    if not isinstance(entry, dict):
        return ["entry must be an object"]
    errors = text_errors(entry.get("text"))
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
        if not isinstance(entry.get("source"), str) or not re.fullmatch(r"[0-9a-f]{8}", entry["source"]):
            errors.append("source must be eight hexadecimal digits")
    return errors


def is_current(source: dict, key: str, entry: dict) -> bool:
    """Whether the entry translates the English text as it is now."""
    return key in source and entry["source"] == digest(source[key]["text"])


def load(folder: Path) -> tuple[dict[str, dict], list[str]]:
    catalogues, errors = {}, []
    listed = {status: set((folder / name).read_text(encoding="utf-8").split()) if (folder / name).is_file() else set()
              for status, name in LISTED.items()}
    for path in sorted(folder.glob("*.json")):
        tag = path.stem
        try:
            data = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)
        except ValueError as error:  # includes JSON and UTF-8 decoding errors
            errors.append(f"{tag}: {error}")
            continue
        if tag not in TAGS or not isinstance(data, dict) or data.get("locale") != tag:
            errors.append(f"{tag}: unsupported or mismatched locale")
        elif type(data.get("format")) is not int or data["format"] != FORMAT:
            errors.append(f"{tag}: format must be {FORMAT}")
        elif set(data) != {"format", "locale", "name", "messages"} or not isinstance(data["messages"], dict):
            errors.append(f"{tag}: needs exactly format, locale, name and messages")
        elif text_errors(data["name"]) or len(data["name"]) > 40:
            errors.append(f"{tag}: name must be text of at most 40 characters")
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
                if len(entry["text"]) > entry.get("max", len(entry["text"])):
                    errors.append(f"{where}: longer than max")
                continue
            # Obsolete and stale entries are not shipped (see current()), so only
            # a translation of the present English text must agree with it.
            if not is_current(source, key, entry):
                continue
            status = entry["status"]
            if status in LISTED and text_digest(
                    tag, key, source[key], entry["text"]) not in listed[status]:
                errors.append(f"{where}: {status} is only for a text listed in {LISTED[status]}")
            errors += [f"{where}: {error}" for error in value_errors(key, source[key]["text"], entry["text"])]
            if len(entry["text"]) > source[key].get("max", len(entry["text"])):
                errors.append(f"{where}: longer than max")
    return catalogues, errors


def current(catalogues: dict[str, dict], tag: str) -> dict[str, str]:
    """Messages safe to show. The others fall back to English: a stale one,
    because an outdated warning is worse than an untranslated one, and a
    critical one that nobody has verified."""
    source = catalogues[SOURCE]["messages"]
    return {
        key: entry["text"]
        for key, entry in catalogues[tag]["messages"].items()
        if tag == SOURCE or is_current(source, key, entry)
        and (not source[key].get("critical") or entry["status"] in LISTED)
    }


def offered(catalogues: dict[str, dict], tag: str) -> bool:
    """Whether users may choose the language: every message is shown in it,
    except critical ones, so that a single disputed text does not hold a language back."""
    source = catalogues[SOURCE]["messages"]
    return {key for key, entry in source.items() if not entry.get("critical")} <= set(current(catalogues, tag))


def value_errors(key: str, english: str, text: str) -> list[str]:
    """What the program relies on in a translation: values, line breaks and the access key of a label."""
    errors = []
    if sorted(VALUE.findall(english)) != sorted(VALUE.findall(text)):
        errors.append("needs the same {values} as the English text")
    if "\n" in text and "\n" not in english:
        errors.append("has a line break that the English text does not have")
    keys = [found.casefold() for found in ACCESS_KEY.findall(text)]
    if key.startswith(NATIVE) and (len(keys), text.count("_")) != (len(ACCESS_KEY.findall(english)), english.count("_")):
        errors.append("needs as many access keys (_ before a letter) as the English text")
    elif key.startswith(NATIVE) and len(set(keys)) != len(keys):
        errors.append("uses one access key twice")
    return errors


def render_native(catalogues: dict[str, dict]) -> str:
    """A Rust struct, so that a missing or misspelt key does not compile."""
    def rust(text: str) -> str:
        return json.dumps(text, ensure_ascii=False)

    english = {key: entry["text"] for key, entry in catalogues[SOURCE]["messages"].items() if key.startswith(NATIVE)}
    tags = [SOURCE] + sorted(set(catalogues) - {SOURCE})
    out = ["// Generated by tools/localisation.py from locales. Do not edit.", "pub(crate) struct Texts {", "    pub language: &'static str,"]
    out += [f"    pub {key.removeprefix(NATIVE)}: &'static str," for key in english]
    out += ["}", "", "/// Texts in the chosen language; an unknown language gives English.",
            "pub(crate) fn texts(language: &str) -> &'static Texts {", "    match language {"]
    out += [f"        {rust(tag)} => &{tag.upper()}," for tag in tags if tag != SOURCE]
    out += [f"        _ => &{SOURCE.upper()},", "    }", "}"]
    for tag in tags:
        own = current(catalogues, tag)
        out += ["", f"static {tag.upper()}: Texts = Texts {{", f"    language: {rust(tag)},"]
        out += [f"    {key.removeprefix(NATIVE)}: {rust(own.get(key, text))}," for key, text in english.items()]
        out += ["};"]
    return "\n".join(out) + "\n"


def render(catalogues: dict[str, dict]) -> str:
    def js(value: object) -> str:
        return json.dumps(value, ensure_ascii=False, indent=2)

    tags = [SOURCE] + sorted(set(catalogues) - {SOURCE})
    texts = {tag: {key: text for key, text in current(catalogues, tag).items() if not key.startswith(NATIVE) or key in COPY_RESULTS} for tag in tags}
    return (
        "// Generated by tools/localisation.py from locales. Do not edit.\n"
        f"export type Language = {' | '.join(json.dumps(tag) for tag in tags)};\n"
        f"export const languageNames: Record<Language, string> = {js({t: catalogues[t]['name'] for t in tags})};\n"
        "// Languages users may choose; see offered() in tools/localisation.py.\n"
        "export const offeredLanguages: readonly Language[] = "
        f"{json.dumps([tag for tag in tags if offered(catalogues, tag)])};\n"
        f"export const copyResults: readonly string[] = {json.dumps(COPY_RESULTS)};\n"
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
            f"critical shown {len(critical & set(current(catalogues, tag)))}/{len(critical)}; "
            f"verified by a model {sum(entries[key]['status'] == 'ai-verified' for key in fresh)}, "
            f"reviewed by a person {sum(entries[key]['status'] == 'human-reviewed' for key in fresh)}; "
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
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    for path, output in ((OUTPUT, render(catalogues)), (NATIVE_OUTPUT, render_native(catalogues))):
        if write:
            path.write_text(output, encoding="utf-8", newline="\n")
        elif not path.is_file() or path.read_text(encoding="utf-8") != output:
            print(f"{path.name} is out of date; run tools/localisation.py --write", file=sys.stderr)
            return 1
    print(report(catalogues))
    return 0


if __name__ == "__main__":
    sys.exit(main())
