# Signed releases of the app: proposed rules

P02.1, 31 December 2026. **This is a proposal.** No key exists, no release is signed and nothing in the app
checks one. Code follows only after an independent reading and the owner's choice of who keeps the keys. The
algorithm and the verifier are in [release trust](essential-release-trust.md#production-signatures-need-ml-dsa).

## What the check is for

A person downloads a newer version from our page and gives the file to the app that is already installed. The app
says whether we made that file. It does not download, install or start anything.

| Danger | Does this help? |
|---|---|
| Our page or a mirror offers a changed file | Yes, for a person who already has the app and uses the check |
| A real but old version with a known fault is offered as new | Yes: the app says that it is older, and refuses it below the lowest safe number that it knows |
| A changed first download | No. The person has no app yet. The signature that Windows and macOS check, and the checksum on our page, are for that |
| Somebody hides that a newer version exists | No. The app does not look for one, so it cannot know |
| Malware that already runs as this person | No. It can change the app itself |
| Installing any file without the check | No. The operating system decides that, not the app |

## What is signed

One small file per package, of at most 4,096 bytes, in canonical JSON. ML-DSA-65 signs its exact bytes under the
domain `autoference:essential:release:v1`. The app refuses a file whose bytes differ from what `canonical_json` in
`native/contracts` writes for it, or with another set of fields.

| Field | Rule |
|---|---|
| `format` | `1` |
| `product`, `target`, `package` | exactly the app, processor, system and kind of package that is checking |
| `version` | three numbers, only to show |
| `number` | rises by at least one with every release, also for a repair; the only thing that decides newer or older |
| `lowest_safe` | the lowest `number` that we still consider safe; never above `number` |
| `source_commit` | the full commit, to show |
| `size`, `sha256` | of the package; the app reads at most `size` bytes and one more |
| `released` | the date, only to show |

The app checks the signature before it reads any field, and the package after the fields. It checks an open file and
says which file it checked. That a person later opens the same, unchanged file is not something it can promise.

## Keys

- The app contains two public keys: the **working key** and the **spare key**. A valid signature by one of them is
  enough. The two private keys are never in the same place, and neither is ever on a hosted build computer.
- The keys sign only this file, always with the domain in front. They sign no result bundles, catalogues, messages
  or trial releases. Trial releases get their own keys and domain, which a public version does not contain.
- **Replacing a key:** a new version contains the new pair and is signed by a key that the previous version knows.
  Somebody who skipped versions may have to install by hand once.
- **A stolen key:** the next version, signed by the other key, no longer contains it. A version that is already
  installed keeps accepting the stolen key until the person updates. Our page must say so at once.
- **A lost key:** the other one signs a version with a new pair.
- **Both lost or stolen:** the check is worth nothing any more. People install by hand once, and our page says why.

A separate main key with a signed list of keys, as BaryonOS uses, would withdraw a key without a new version. But an
app without a connection receives that list only together with a new version, so it adds a third key and a second
format for nothing. This changes when the app looks for updates itself; that needs a new design.

## Time

The app does not know the real time, only what the computer says. Therefore no release expires and no date decides
anything. An expiry date would refuse a good download on a computer with a wrong clock, and it would not stop an
attacker who can set that clock.

## Going back to an older version

- Each build contains its own `number` and `lowest_safe`. The app compares with those. It stores no highest number
  that was ever seen, so there is no such record to damage, reset or protect.
- An older release from `lowest_safe` upwards: the app says that it is genuine and older, and that newer data stays
  unchanged but may not be readable by it ([rules for saved data](essential-saved-data-formats.md)).
- Below `lowest_safe`: the app refuses it and says that it has a known fault.
- After somebody went back, the older app knows only its own, lower `lowest_safe`. That is a real limit.

## What a person sees

One of five answers, in words and without technical detail first: made by us and newer; made by us and the same;
made by us and older; made by us but no longer safe; not proven to be ours. A missing or unreadable signature
always gives the last answer, never a question whether to go on.

## Before this is used

1. The owner chooses who keeps each private key, where, and who may sign. This proposal advises the working key on
   a device that never gives the key out, and the spare key offline in another place. Whether an affordable device
   does ML-DSA-65 is not established yet.
2. The [list before using the verifier](essential-release-trust.md#verifier), and an independent reading of these
   rules and of the code.
3. Tests that refuse: every changed field and byte, both keys mixed up, a trial signature, another product, system
   or kind of package, a longer or shorter package, a `number` below `lowest_safe`, and unknown or double fields.
4. A trial of the whole way with throw-away keys on Windows, Linux and macOS, with the texts in every language of
   the app.
