# Translating Autoference

Autoference is written in British English and will support all 24 official languages of the European Union. This page describes how interface text is stored, translated and checked. Engineering documentation stays in English and is not translated.

## Files

`essential/locales/en.json` holds the English source. Every other language has one file, named after its BCP 47 tag, such as `essential/locales/de.json`. `tools/localisation.py --write` generates `essential/frontend-src/messages.ts` from these files. The application therefore needs no parser, network request or Python runtime to load a language, and every language works offline.

A source entry contains:

| Field | Meaning |
|---|---|
| `text` | The English text, or one text per CLDR plural category |
| `context` | Where the text appears, when the text alone is ambiguous, and any length limit |
| `critical` | The text concerns consent, privacy, trust, data loss or recovery |

A translated entry contains:

| Field | Meaning |
|---|---|
| `text` | The translation, with the same placeholders as the source |
| `source` | The first eight hexadecimal digits of the SHA-256 of the English text that was translated |
| `status` | `imported`, `machine-translated`, `linguistically-reviewed` or `independently-reviewed` |

Placeholders are written as `{name}`. Do not build a sentence from separate messages: word order and inflection differ between languages.

## Changing text

1. Change or add the message in `en.json`. Keep the key when the meaning is the same; use a new key when the meaning changes.
2. Run `python3 tools/localisation.py --write`.
3. Commit the source and the generated module together.

Translations may follow in a later pull request. After a change to the English text, the stored hash no longer matches. The old translation then counts as stale and the application shows the English text, because an outdated warning is worse than an untranslated one. A missing translation also falls back to English, and the element is marked as English for screen readers.

The language menu offers a language only when every message is translated and current.

## Checks

`python3 tools/localisation.py --check` fails on malformed files, duplicate or unknown keys, unsupported locale tags, differing placeholders, wrong plural categories, invalid Unicode and an outdated generated module. It reports missing and stale translations without failing, so a new English message never blocks unrelated work.

A passing check says nothing about the quality of a translation.

## Review status

`imported` marks the Dutch text that existed before this format; no review of it is recorded. `machine-translated` marks text produced by a language model. Neither status may be described as reviewed. A model that checks its own translation does not change the status. Set `linguistically-reviewed` only after a separate linguistic review, and `independently-reviewed` only after a qualified person who did not write the translation has approved it.

Messages marked `critical` need independent human review in each language before a public release claims support for that language.

## Terminology

`Autoference`, `BaryonOS`, `GGUF`, `SHA-256`, `RAM`, `CPU` and the names of runtimes and libraries are not translated.

| English | Dutch | German | Greek | Bulgarian | Finnish |
|---|---|---|---|---|---|
| local AI | lokale AI | lokale KI | τοπική ΤΝ | локален ИИ | paikallinen tekoäly |
| inference | inferentie | Inferenz | εκτέλεση μοντέλων | изпълнение на модели | päättely |
| device | apparaat | Gerät | συσκευή | устройство | laite |
| preferences | voorkeuren | Präferenzen | προτιμήσεις | предпочитания | valinnat |
| settings | instellingen | Einstellungen | ρυθμίσεις | настройки | asetukset |
| research data | onderzoeksgegevens | Forschungsdaten | ερευνητικά δεδομένα | изследователски данни | tutkimustiedot |

Dutch, German and Finnish address the user informally. Greek and Bulgarian use the polite plural, which is customary in software. These choices, like the translations, are provisional until a native speaker has reviewed them.
