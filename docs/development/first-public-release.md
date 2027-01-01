# First public release: what is still needed

Plan of 31 December 2026, no approval to release. Nothing has been released.
The [roadmap](../ROADMAP.md) (P02, S02.2, S03, U04.2) stays the acceptance text;
this page orders the work for the desktop app and lists what only the maintainer
can do. A [test version](public-test-version.md) can come earlier; that page has
its own conditions.

## The research programme

[ADR-011](../architecture/adr-011-reciprocal-research-programme.md) is unchanged:
there is no official edition without the programme. Until its conditions are
met, the app explains the programme, keeps a choice to join on the device and
sends nothing. The first official release therefore still needs the approved
terms and privacy notice (S03.2), or a new decision by the maintainer.

## Work that needs no decision

| Part | State | Done when |
|---|---|---|
| First use on Windows | Walked on a hosted computer with trial builds that count threads as cores: with a 68 KB model ([run](https://github.com/BaryonOS/Autoference/actions/runs/52941504109)) and with a real one of 639 MB ([measured](https://github.com/BaryonOS/Autoference/actions/runs/53123579775), [compared](https://github.com/BaryonOS/Autoference/actions/runs/53124781074)) | A normal build measures and compares a real model on a person's own computer with at least three cores |
| Signature of a release | The [ML-DSA-65 verifier](../architecture/essential-release-trust.md#production-signatures-need-ml-dsa) checks test signatures in `native/release-trust` | Independent review of the [release rules](../architecture/essential-release-contract.md), key selection, a signed release and verification in the app |
| Update and return | No updater, and no network path for one. A person installs a newer package. Tried on hosted Windows with [two version numbers](https://github.com/BaryonOS/Autoference/actions/runs/52948085702), back and forth and over an open app: the choice, the trust and the copied files stayed, and a measurement worked after the update. The package with the separate runtime files [does this too](https://github.com/BaryonOS/Autoference/actions/runs/53139865338), tried without saved choices. No data format has changed yet; the app says so when a newer version wrote data that it cannot use, and leaves that data alone | Installing the next version over this one, and this one over the next, keeps choices, trust and measurements, or refuses with a clear reason |
| Removal | Debian package only: installed and removed on a clean Ubuntu system; keeping other files is tested in isolation with made-up files. Windows: the package was removed on a hosted computer and the app's own files stayed. Its uninstaller has no step for them. The [text for users](public-test-version.md#what-users-must-know) names the folders that stay | Removing the package on Windows and Linux leaves the person's own files and says what stays |
| Licence texts | Each package carries the texts of everything that is compiled into the app; the build stops when one is missing. Settings names the files. Seen in the installed app on hosted [Windows](https://github.com/BaryonOS/Autoference/actions/runs/53054860437), and [Linux and macOS](https://github.com/BaryonOS/Autoference/actions/runs/53058205004) | Done |
| Visual C++ runtime in the Windows package | Two [runtime files](#visual-c-runtime) at version 14.52.37029.0, installed beside the program | A legal answer whether our licence meets Microsoft's conditions |
| Accessibility and languages | 24 languages, checked by a model | A person has used the app with a screen reader (U04.2) |

An automatic updater is a new network path and a new trust boundary. It is not
part of this plan unless the maintainer asks for it.

### Trial with a real model on Windows

One short trial on a person's own computer closes the first row. Nothing is
installed or downloaded there before the maintainer agrees.

- Computer: 64-bit Windows 11, at least three processor cores, 8 GB of memory,
  3 GB free on the disk, connected to mains power. No graphics card is needed.
- Files: the Windows package of a normal build from main, `llama.cpp` release
  b13069 for Windows (`llama-b13069-bin-win-cpu-x64.zip`), and one small public
  model: `Qwen3-0.6B-Q8_0.gguf` from `Qwen/Qwen3-0.6B-GGUF`, 639 MB, Apache-2.0.
  The person downloads the last two; the app does not do that.
- Steps: install, copy and trust the runtime, choose the model, measure once,
  close and open the app, compare settings, remove the app.
- Time: about half an hour. On a hosted computer with two cores the standard time
  was too short to compare this model; the app proposed 17 minutes and needed 13. The app itself never measures longer than two
  minutes at a time and rests at least as long.
- Written down: whether each step worked, the speeds, the size of the memory and
  the number of cores. No names, serial numbers or file paths.
- Passed when the measurement and the comparison finish or refuse with a clear
  reason, the result is still there after opening again, and removal leaves the
  model and the runtime of the person untouched.

## Only the maintainer

- Keep the private release key. It must never be on GitHub or on a build computer.
- Choose and pay for a certificate for Windows, if wanted.
- Have an independent person review the security (S02.2).
- Approve the terms, the supported scope and the release itself.

### Certificate for Windows

Prices and terms were read on 31 December 2026. Nobody was contacted.

| Route | Cost | What it means |
|---|---|---|
| None | 0 | Windows shows "Windows protected your PC"; a person must choose to run it anyway |
| [SignPath Foundation](https://signpath.org/terms.html) | Free for open source | Needs an OSI licence for every part, an earlier release in the form to be signed, a signing policy on the home page and two-step sign-in. The foundation is shown as publisher |
| [Certum Open Source](https://shop.certum.eu/open-source-code-signing.html) | From EUR 69 with card and reader, EUR 49 in the cloud | For a private person. The name appears after "Open Source Developer". No renewal price was found |
| [Azure Artifact Signing](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart) | From USD 9.99 a month | In the EU only for organisations, not for a private person |

A certificate does not remove the warning at once: Windows
[keeps warning](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation)
until enough people have used the signed app, but it does show the publisher.

Advice: apply for the free route once there is a first test release, because it
asks for one. The signature above stays necessary in every case.

### Independent security review

| Route | Cost | What it means |
|---|---|---|
| Full audit | [USD 30,000 to 200,000](https://ostif.org/get-an-audit/) for a first audit, according to OSTIF | A funder can pay for it, but applicants must show wide use, which a new app does not have |
| Small review of a fixed part | No public price found | A qualified person reads only the paths that handle files, start other programs and check signatures |
| None | 0 | S02.2 is not met, so there is no official release |

No route that is certainly free was found. Automated review does not replace this.
Advice: ask for the small review. The [list of files and
questions](security-review-brief.md) is ready, so that a quotation or a volunteer
needs little time.

## Visual C++ runtime

The Windows program needs two small files of Microsoft's C++ runtime. Read on 31 December 2026:

- [Terms of Visual Studio Community 2026](https://visualstudio.microsoft.com/license-terms/vs2026-ga-community/), section 8: what is on the list may be distributed as object code. The application must add significant functionality of its own, users and distributors must agree to terms that protect these parts, and we would have to protect Microsoft against claims about our application. These parts may not come under a licence that requires their source code or lets others change them. The app contains packages under MPL-2.0, which works per file; we expect no conflict, but it belongs to the same legal question. Our packages are built with the Enterprise edition of the hosted computers; its terms were not read.
- [The list for 2026](https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution): the installation modules, and any unchanged file in the folder `VC\redist`, except the debug files. We did not find the libraries that are linked into a program (`VC\Tools\MSVC\...\lib`) on it. That is our reading and not a legal answer.

A [trial](https://github.com/BaryonOS/Autoference/actions/runs/53042082216) built the package in each way:

| Choice | On Microsoft's list | Windows package | For the person | For us |
|---|---|---|---|---|
| Linked in, as before | not found | 6,467,584 bytes | nothing to do | a legal answer about this form first |
| Two separate files beside the program: `vcruntime140.dll`, `vcruntime140_1.dll` | yes, folder `VC\redist` | 6,557,696 bytes, 90 KB more | nothing to do | a build step that copies them from the compiler; when Microsoft repairs them, a new version of the app, as for the linked form |
| The runtime from the system | not needed | 6,447,104 bytes | without it the app does not start; then a separate installation of 18.9 MB, with administrator rights | an explanation on the download page, or a check in the installer |

On a hosted Windows whose own copies of the runtime were [set aside](https://github.com/BaryonOS/Autoference/actions/runs/53043743860), the app opened its window and loaded both files from its own folder. Without the two files no window came. A Windows on which the runtime was never installed was not tried.

**Chosen:** the two separate files. That removes the question about the linked form for almost no cost. The conditions of section 8 still apply to them, so whether our own licence is enough for those stays a legal question. The package installs for the whole computer, by default in Program Files, where an ordinary user can change neither the program nor these files. A person who chooses another folder in the installer has to look after that. The [package script](../../essential/windows-runtime.ps1) checks both pinned hashes and Microsoft signatures before copying either file. It checks each copy against its pinned hash and stops the build on a mismatch. A different version requires review. The package check compares both files with the copies that script made, starts the program and refuses when it loads the runtime from elsewhere.
