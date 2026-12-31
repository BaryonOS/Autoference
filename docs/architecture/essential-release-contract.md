# Signed releases of the app: proposed rules

P02.1, 31 December 2026. **This is a proposal.** No key exists, no release is signed and nothing in the app
checks one. Code follows only after an independent reading and the owner's choice of who keeps the keys. The
algorithm and the verifier are in [release trust](essential-release-trust.md#production-signatures-need-ml-dsa).

## What the check is for

A person downloads a newer version from our page and gives it to the app that is already installed. The app says
whether we made it. It does not download, install or start anything.

| Danger | Does this help? |
|---|---|
| Our page or a mirror offers a changed file | Yes, for a person who already has the app and uses the check |
| A real but old version is offered as new | Yes: the app says that it is older than the installed one |
| A real version with a known fault is offered | Only when the installed version knows about the fault. It never knows whether a still newer version repairs something |
| A changed first download | No. The person has no app yet. The signature that Windows and macOS check, and the checksum on our page, are for that |
| Somebody hides that a newer version exists | No. The app does not look for one |
| The package was changed before we signed it, for example on the computer that built it | No. Building it again elsewhere and comparing is for that, so far only for Linux |
| Malware that already runs as this person | No. It can change the app itself |
| Installing a file without the check, or against its advice | No. The operating system decides that, not the app |

## What is signed

One release file beside each package. It holds a description in canonical JSON of at most 4,096 bytes and the
signature over exactly those bytes, under the domain `autoference:essential:release:v1`. The app refuses a
description whose bytes differ from what `canonical_json` in `native/contracts` writes for it, or that has another
set of fields. It checks the size and the ranges itself, because `canonical_json` does not. For this form, what
`canonical_json` writes may never change: installed versions keep the old behaviour. One fixed example with its
exact bytes stays in the tests to guard that.

| Field | Rule |
|---|---|
| `product`, `target`, `package` | the app, the processor and system, and the kind of package. A value that this version does not know is no error: it means another product, system or kind |
| `version` | three numbers, at most 255, 255 and 65535, which is what [Windows Installer](https://learn.microsoft.com/en-us/windows/win32/msi/productversion) allows; to show, and rises together with `number` |
| `number` | from 1 to 2^53 - 1, so that every part of the app reads it exactly; the same as in the app inside the package. The only thing that decides newer or older |
| `source_commit`, `released` | the full commit and the date, only to show |
| `size`, `sha256` | of the package file. The app reads at most `size` bytes and one more |

There is one line of releases. Each `number` is used once, also after a failed release, and a repair gets the next
one. We sign last, after any signature that Windows or macOS needs, because that one changes the file. On macOS the
package must be one file; today we build only a folder there. Another form of this file gets another domain, and a
release file in this first form stays beside every later release, so that old versions can still check.

The app checks the signature before it uses any field, and the package after that. It says which file it checked.
It cannot promise that a person later opens that same, unchanged file.

## Keys

- The app contains two public keys: the **working key** and the **spare key**. A valid signature by one of them is
  enough. The two private keys are never in the same place, and neither is ever on a hosted build computer.
- The keys sign only this file, always with the domain in front: no result bundles, catalogues, messages or trial
  releases. Trial releases get their own keys and domain, which a public version does not contain.
- **We replace one key at a time.** The key that stays signs every release until the next replacement. So a version
  that knows only the old pair can still check all of them. Whoever skips two replacements may have to install by
  hand once.
- **A stolen key:** the next version no longer contains it and is signed by the other key. An installed version
  keeps accepting the stolen key until the person updates, so our page must say so at once. A forged version that
  was installed can only be removed by hand.
- **A lost key:** the same, without the hurry.
- **The roles change.** After the first replacement the former spare key signs every release, so it no longer lies
  offline, and the new key becomes the spare. "Offline" belongs to the role and not to one key for ever.
- **One algorithm.** Both keys use ML-DSA-65. The spare key helps against theft and loss, not against a break of
  the algorithm. That counts as both keys lost. For a check by hand this is acceptable.
- **Both lost or stolen:** the check is worth nothing any more. People install by hand once, and our page says why.

A separate main key with a signed list of keys, as BaryonOS uses, would withdraw a key without a new version. But an
app that never looks for updates receives that list only together with a new version, so it adds a third key and a
second format for nothing. This changes when the app looks for updates itself; that needs a new design.

## Time

The app does not know the real time, only what the computer says. Therefore no release expires and no date decides
anything. An expiry date would refuse a good download on a computer with a wrong clock, and it would not stop an
attacker who can set that clock.

## Going back to an older version

- Each build contains its own `number` and the lowest number that we considered safe when we made it. The app
  compares with those two. It stores no highest number that was ever seen, so there is no such record to damage,
  reset or protect.
- After somebody went back, the older app knows only its own two numbers. That is a real limit.
- After a theft, the lowest safe number becomes that of the first version without the stolen key. Older releases
  that only the removed key signed are then no longer proven to be ours, also when they are real.

## What a person sees

First, in words, one of these answers. "Not proven" never comes with a question whether to go on.

| Answer | When |
|---|---|
| Made by us, and newer than your version | Always with: the app cannot know whether a still newer version repairs a fault |
| Made by us, the same version | |
| Made by us, but older | With: your data stays unchanged, but the older version may not be able to read it ([rules](essential-saved-data-formats.md)) |
| Made by us, but we advise against it | Below the lowest safe number: it has a known fault |
| Made by us, but for another product, system or kind of package | The description is genuine and names another one, also one that this version does not know |
| The download is incomplete or changed | The description is genuine, the package does not match it |
| The release file is missing | Nothing was checked. The app says where to get it |
| Not proven to be ours | Every other case |

## Before this is used

An installed version keeps its rules until the person updates it. What a first release with this check gets wrong
in the fields, limits, bytes or answers cannot be repaired from outside. A first public release may also go out
without this check; the first version that contains it is then installed by hand, like every version now.

1. The owner chooses who keeps each private key, where, who may sign, and how often we sign a release. This proposal advises the working key on
   a device that never gives the key out, and the spare key offline in another place. Whether an affordable device
   does ML-DSA-65 is not established yet.
2. The [list before using the verifier](essential-release-trust.md#verifier), and an independent reading of these
   rules and of the code.
3. Tests for each answer above, and refusals: every changed field and byte, a removed key, a trial signature,
   a longer or shorter package, a number of 0, below 0 or from 2^53, a description over 4,096 bytes, unknown and double fields. Also
   an unknown system with a good signature, the fixed example, and a key replacement after skipped versions.
4. A trial of the whole way with throw-away keys on Windows, Linux and macOS, with the texts in every language of
   the app.
