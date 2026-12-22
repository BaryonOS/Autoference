# Translating Autoference

Autoference is written in British English and is to support all 24 official languages of the European Union. This page describes how interface text is stored, translated and checked. Engineering documentation stays in English and is not translated.

## Files

`essential/locales/en.json` holds the English source. Every other language has one file, named after its two-letter language code, such as `essential/locales/de.json`. Only the 24 official languages of the European Union are accepted; regional variants such as `pt-PT` are not supported yet.

`tools/localisation.py --write` generates `essential/frontend-src/messages.ts` from these files. The application therefore needs no parser, network request or Python runtime to load a language, and every language works offline.

A source entry contains:

| Field | Meaning |
|---|---|
| `text` | The English text |
| `context` | Optional. Where the text appears, when the text alone is ambiguous |
| `critical` | Optional, `true`. The text concerns consent, privacy, trust, data loss or recovery |
| `max` | Optional. The largest number of characters that fits, for text that cannot wrap |

A translated entry contains exactly:

| Field | Meaning |
|---|---|
| `text` | The translation |
| `source` | The first eight hexadecimal digits of the SHA-256 of the English text that was translated |
| `status` | `machine-translated`, `linguistically-reviewed` or `independently-reviewed`; `imported` for the Dutch text that predates this format |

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

Static elements that show English in another language are marked as English, so that a screen reader pronounces them correctly. Text that scripts write into the page, and text that comes from the native application, is not marked yet.

## Which languages users can choose

The language menu offers a language only when both conditions hold:

1. Every message is translated and current.
2. A person who did not write the translation has approved every `critical` message (`independently-reviewed`).

Dutch is the one exception to the second condition. Its text predates this format, is unchanged and stays available; no review of it is recorded, and its critical messages await the same review as those of every other language.

A language that is no longer offered remains in the menu of a user who had already chosen it, so that the choice can be changed.

## Checks

`python3 tools/localisation.py --check` runs in the verification workflow. It fails on:

- malformed files, duplicate keys, unknown fields and unsupported language codes;
- a current translation whose value names or plural structure differ from the English text;
- wrong plural categories for the language;
- text longer than `max`;
- empty text, text that is not in Unicode NFC, and control, invisible or replacement characters;
- a generated module that is out of date.

It reports missing, stale and obsolete translations without failing, so a new or changed English message never blocks unrelated work.

A passing check says nothing about the quality of a translation, and does not show that text fits on a screen.

## Review status

`machine-translated` marks text produced by a language model. `imported` marks the Dutch text that existed before this format. Neither may be described as reviewed. A model that checks its own translation does not change the status.

Set `linguistically-reviewed` after a separate linguistic review, and say in the pull request who or what performed it. Set `independently-reviewed` only after a qualified person who did not write the translation has approved it.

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
