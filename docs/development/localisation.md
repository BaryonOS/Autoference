# Translating Autoference

Autoference is written in British English and is to support all 24 official languages of the European Union. This page describes how interface text is stored, translated and checked. Engineering documentation stays in English and is not translated.

## Files

The folder `locales/` at the root of the repository is the only catalogue of interface text. It serves every front end: the desktop application, the planned Rust terminal interface and the part inside BaryonOS. A front end reads these files or a module generated from them; it does not keep a copy of its own. The desktop application does not meet this rule completely yet; see the list below.

`locales/en.json` holds the English source. Every other language has one file, named after its two-letter language code, such as `locales/de.json`. Only the 24 official languages of the European Union are accepted; regional variants such as `pt-PT` are not supported yet.

`tools/localisation.py --write` generates `essential/frontend-src/messages.ts` for the desktop application. The application therefore needs no parser, network request or Python runtime to load a language, and every language works offline.

### Texts outside the catalogue

These parts of the desktop application still hold their own English and Dutch texts. The steps under "Changing text" do not reach them, and in every other language they appear in English:

| Part | File in `essential/` |
|---|---|
| Status and buttons of the chat | `frontend-src/chat-presentation.ts` |
| Model advice | `frontend-src/model-advice-presentation.ts` |
| Transfer records | `frontend-src/model-transfer-presentation.ts` |
| Transfer failures | `frontend-src/model-transfer-failure-presentation.ts` |
| Publication records | `frontend-src/model-publication-presentation.ts` |
| Dialogs of the native application | `src-tauri/src/`, selected with a `dutch` argument |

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
| `context` | Optional text, not blank. Where the text appears, when the text alone is ambiguous |
| `critical` | Optional, `true`. The text concerns consent, privacy, trust, data loss or recovery |
| `max` | Optional whole number above zero. The largest number of characters (Unicode code points) that fits, for text that cannot wrap |

A translated entry contains exactly:

| Field | Meaning |
|---|---|
| `text` | The translation |
| `source` | The hash of the English text that was translated |
| `status` | `machine-translated`, `ai-verified` or `human-reviewed`; `imported` for the Dutch text that predates this format |

The hash is the SHA-256 of the UTF-8 bytes of the English `text`, without quotes, escapes or a final line break, written as its first eight hexadecimal digits in lower case. For `Save` it is `1509f561`.

Every text and language name is one non-empty line in Unicode NFC, without white space at the start or end and without control, invisible, unassigned or replacement characters; only the soft hyphen is allowed. Unknown fields and duplicate keys are errors.

`locales/imported.txt` pins the Dutch texts that may carry `imported`. A new or changed Dutch text needs another status; do not add lines to that file. A line is the same kind of hash, taken of the JSON array `[key, English text, Dutch text]` as Python's `json.dumps` writes it with `ensure_ascii=False`. `locales/ai-verified.txt` pins the texts that may carry `ai-verified` in the same way, with the array `[language code, key, English text, translated text]`. Only the check needs these files; a front end does not.

### Reserved: values and plural forms

The characters `{` and `}` and a `text` that is an object are reserved for values and plural forms. Their meaning is not specified: which value selects the plural, how a literal brace is written and what a plural entry hashes are open. The check refuses both, so format 1 contains plain text only. Specify and implement them together with the first message that needs them.

Do not build a sentence from separate messages: word order and inflection differ between languages.

## Changing text

1. Change or add the message in `en.json`. Keep the key when the meaning is the same; use a new key when the meaning changes.
2. Run `python3 tools/localisation.py --write`.
3. Commit the source and the generated module together.

Translations may follow in a later pull request:

- After a change to the English text, the stored hash no longer matches. The old translation counts as stale and the application shows the English text, because an outdated warning is worse than an untranslated one.
- A message without a translation is also shown in English.
- A translation whose key no longer exists in `en.json` is obsolete. It is ignored and reported, and can be removed later.

A new or changed English message that is not `critical` makes every language incomplete, Dutch included. An incomplete language leaves the language menu until its translation follows, so update the Dutch text in the same pull request where possible. The report of `tools/localisation.py --check` shows per language whether it is still offered.

A message that falls back to English is marked as English, so that a screen reader pronounces it correctly. In scripts, write messages that may be `critical` with `show()` or `showParts()`, which set the mark; `t()` returns plain text without it. Text that comes from the native application is not marked yet.

## What users see

A message is shown in the chosen language only when its translation is current. A `critical` message also needs the status `ai-verified`, `human-reviewed` or `imported`. Without it the application shows that one message in English.

The language menu offers a language when every message that is not `critical` is shown in it. A critical message whose meaning is disputed appears in English and does not hold the language back. Approval by a person is not a condition for offering a language.

The menu carries no label about the translation method. The Settings page explains it once for all languages (`translations_method`). Change that text when it is no longer true for every language, for example after a review by a person.

In every language other than English and Dutch, the chat view, model advice, transfer and publication records, and the dialogs of the native application are still in English. They keep their own English and Dutch texts and do not read these files yet.

The Dutch text that predates this format is pinned in `imported.txt` and stays available, also where it has not been verified.

A language that is not offered remains selectable for a user who had already chosen it, so that the choice can be changed.

## Checks

`python3 tools/localisation.py --check` runs in the verification workflow. It fails on:

- a file that does not follow the structure above, or an unsupported language code;
- reserved characters and structures;
- a current translation longer than `max`, or an English text longer than its own `max`;
- text that breaks the text rules above;
- a current text marked `imported` or `ai-verified` that is not pinned;
- a generated module that is out of date.

It reports missing, stale and obsolete translations without failing, so a new or changed English message never blocks unrelated work.

A passing check says nothing about the quality of a translation, and does not show that text fits on a screen.

## Verification

`machine-translated` marks text produced by a language model without a further check. `imported` marks the Dutch text that existed before this format. Neither may be described as verified or reviewed.

`ai-verified` marks text that a language model other than the author of its final wording has assessed against the English, in a separate run that did not see how the translation was made. A critical text also goes through these steps:

1. The assessment covers lost or added meaning, ambiguity, safety implications, negations, numbers, units, conditions, warnings and consistent terms.
2. A separate run translates the text back into English without seeing the source, the key or the assessment.
3. A third run compares the back-translation with the source and weighs the assessment. A back-translation that agrees is no proof by itself.
4. A script compares numbers, product names and characters, and the interface is checked for text that does not fit.
5. A corrected text goes through steps 1 to 4 again. A text whose meaning remains disputed does not receive the status.

Models of one family can share an error, so `ai-verified` is not evidence of legal or linguistic equivalence, and never stands for a review by a person. Texts that are legally binding keep the requirements that the law sets for them.

Set `human-reviewed` only after a qualified person who did not write the translation has approved it. No text has this status yet. Before the first one receives it, pin it in the same way as `ai-verified`.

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

Dutch, German and Finnish address the user informally. Greek and Bulgarian use the polite plural, which is customary in software. A native speaker has not reviewed these choices.
