# Translating Autoference

Autoference is written in British English and is to support all 24 official languages of the European Union. This page describes how interface text is stored, translated and checked. Engineering documentation stays in English and is not translated.

## Files

The folder `locales/` at the root of the repository is the only catalogue of interface text. It serves every front end: the desktop application, the planned Rust terminal interface and the part inside BaryonOS. A front end reads these files or a module generated from them; it does not keep a copy of its own.

`locales/en.json` holds the English source. Every other language has one file, named after its two-letter language code, such as `locales/de.json`. Only the 24 official languages of the European Union are accepted; regional variants such as `pt-PT` are not supported yet.

`tools/localisation.py --write` generates `essential/frontend-src/messages.ts` for the desktop application. The application therefore needs no parser, network request or Python runtime to load a language, and every language works offline.

### Structure, format 1

Every file is a JSON object in UTF-8 with exactly these fields:

| Field | Meaning |
|---|---|
| `format` | The number `1`. A reader refuses any other value |
| `locale` | The language code; equal to the file name without `.json` |
| `name` | The name of the language in that language, at most 40 characters |
| `messages` | An object with one entry per key. A key starts with a lower-case letter and contains only `a` to `z`, digits, `_` and `-` |

A source entry in `en.json` contains:

| Field | Meaning |
|---|---|
| `text` | The English text |
| `context` | Optional. Where the text appears, when the text alone is ambiguous |
| `critical` | Optional, `true`. The text concerns consent, privacy, trust, data loss or recovery |
| `max` | Optional. The largest number of characters (Unicode code points) that fits, for text that cannot wrap |

A translated entry contains exactly:

| Field | Meaning |
|---|---|
| `text` | The translation |
| `source` | The hash of the English text that was translated |
| `status` | `machine-translated`, `linguistically-reviewed` or `independently-reviewed`; `imported` for the Dutch text that predates this format |

The hash is the SHA-256 of the UTF-8 bytes of the English `text`, without quotes, escapes or a final line break, written as its first eight hexadecimal digits in lower case. For `Save` it is `1509f561`.

Every text and language name is one non-empty line in Unicode NFC, without white space at the start or end and without control, invisible, unassigned or replacement characters; only the soft hyphen is allowed. Unknown fields and duplicate keys are errors.

`locales/imported.txt` pins the Dutch texts that may carry `imported`. A new or changed Dutch text needs another status; do not add lines to that file.

### Reserved: values and plural forms

The characters `{` and `}` and a `text` that is an object are reserved for values and plural forms. Their meaning is not specified: which value selects the plural, how a literal brace is written and what a plural entry hashes are open. The check refuses both, so format 1 contains plain text only. Specify and implement them together with the first message that needs them.

Do not build a sentence from separate messages: word order and inflection differ between languages.

### Values and plural forms

The format has a notation for values, `{name}`, and for plural forms, one text per CLDR plural category. The tool validates both: a translation must use the same value names as the English text and the plural categories of its own language.

The application cannot show such messages yet. It neither fills in values nor chooses a plural form, and no message uses them. The check fails when the first one is added to `en.json`, so that this support is written and tested in `app.ts` together with that message.

## Changing text

1. Change or add the message in `en.json`. Keep the key when the meaning is the same; use a new key when the meaning changes.
2. Run `python3 tools/localisation.py --write`.
3. Commit the source and the generated module together.

Translations may follow in a later pull request:

- After a change to the English text, the stored hash no longer matches. The old translation counts as stale and the application shows the English text, because an outdated warning is worse than an untranslated one.
- A message without a translation is also shown in English.
- A translation whose key no longer exists in `en.json` is obsolete. It is ignored and reported, and can be removed later.

A new or changed English message makes every language incomplete, Dutch included. An incomplete language leaves the language menu until its translation follows, so update the Dutch text in the same pull request where possible. The report of `tools/localisation.py --check` shows per language whether it is still offered.

Static elements that show English in another language are marked as English, so that a screen reader pronounces them correctly. Text that scripts write into the page, and text that comes from the native application, is not marked yet.

## What users see

A message is shown in the chosen language only when its translation is current. A `critical` message needs more: a person who did not write the translation must have approved it (`independently-reviewed`). Until then the application shows that message in English, whatever language is chosen.

The language menu offers a language only when every message is shown in it. A language is therefore not offered while a translation is missing or stale, or while a critical message awaits approval.

Dutch is the one exception to the approval rule. Its text predates this format, is pinned in `imported.txt` and stays available; no review of it is recorded, and its critical messages await the same review as those of every other language.

A language that is not offered remains selectable for a user who had already chosen it, so that the choice can be changed.

## Checks

`python3 tools/localisation.py --check` runs in the verification workflow. It fails on:

- a file that does not follow the structure above, or an unsupported language code;
- reserved characters and structures;
- text longer than `max`;
- text that breaks the text rules above;
- a Dutch text marked `imported` that is not pinned;
- a generated module that is out of date.

It reports missing, stale and obsolete translations without failing, so a new or changed English message never blocks unrelated work.

A passing check says nothing about the quality of a translation, and does not show that text fits on a screen.

## Review status

`machine-translated` marks text produced by a language model. `imported` marks the Dutch text that existed before this format. Neither may be described as reviewed. A model that checks its own translation does not change the status.

Set `linguistically-reviewed` after a separate linguistic review, and say in the pull request who or what performed it. Set `independently-reviewed` only after a qualified person who did not write the translation has approved it. The status is one word in the entry, so a later edit of the text would keep it. Before the first entry receives it, a separate record must bind the approval to the approved text.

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
