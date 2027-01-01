# Public test version

Nothing has been published. This page says what a first public test version would
be, what must be true first, and what its users must know. Publishing needs the
explicit approval of the maintainer.

## Scope

One Debian package for Ubuntu 24.04 on x86-64, called a test version everywhere.
The Windows package stays out until a normal build was used on a person's own
computer; so far only a trial build was used on a hosted one. The macOS package
stays out: its installation and start have never been tested.

## Before it is published

- [ ] The application, the package and the release all call it a test version.
- [ ] The maintainer approved recording the origin, and a workflow run on `main` built the package and recorded it.
- [ ] That same file, not a later build, was installed, started, used from start to finish and removed on a clean computer.
  Every pull request to `main` that changes the application or its packaging already does part of this:
  the package is installed on an empty Ubuntu 24.04 system without a desktop, opens its window as a normal user, and is removed. That system measures nothing.
- [ ] No data leaves the computer. The application has no switch to turn sending on.
- [ ] The text below is in the release description.
- [ ] The maintainer approved publishing this exact file.

## Research participation

[ADR-011](../architecture/adr-011-reciprocal-research-programme.md) says that the official
application is meant for participants, that there is no separate official edition without
participation, and that joining and sending are no lock on its functions. A test version
that sends nothing fits this as an early state of that same application, not as a separate edition:

- Participation is explained in the application, and joining stays a separate choice from sending.
- Sending waits for the conditions in section 7 of that decision, for everyone.
- The release description says that joining will not lead to sending in this version, and that contributing is the purpose of the project.

This is a reading of the decision. The maintainer confirms or changes it with the approval to publish.

## Where the package comes from

The workflow **Essential unsigned development packages** can record, for a run on
`main`, that a package with this exact content was built from this repository and
commit. It needs no key that can leak and costs nothing. The record is public and
cannot be removed, so the choice `attest` is off and is used only after approval.
The maintainer must start that run from their own account; for anyone else the step is skipped.

The record names, among other things, the file and its checksum, the repository, the
workflow, the commit, the numbers of the repository and its owner, and the address of
the run. It does not name the account that started the run, but the public page of the
run does, and the workflow at that commit names the one account that may start it. Another account can start it only after
the check on the account in the workflow is changed. A public record of another project
with the same action was read to check this.

Anyone can then check a download:

```bash
gh attestation verify <package>.deb --repo BaryonOS/Autoference \
  --source-ref refs/heads/main \
  --signer-workflow BaryonOS/Autoference/.github/workflows/essential-package-verify.yml
```

The last two options matter: without them a package from another branch passes too.
Every run builds anew, so start a new run after a failure and keep the file of the
run that recorded it; the workflow holds it for seven days.

This proves the origin. It does not prove that the application is free of faults,
and the package installer of the system does not check it.

## What users must know

- It is a test version. Settings may be lost with a later version, and there are no automatic updates.
- Autoference brings no AI software or model. You need a `llama-server` program of llama.cpp release `b13069` (revision `aace1f594`) and a model file that you already have. Take [`llama-b13069-bin-ubuntu-vulkan-x64.tar.gz`](https://github.com/ggml-org/llama.cpp/releases/tag/b13069), which works with the processor and an AMD graphics card, or build that revision yourself. The package check starts that file from Autoference's copy on a clean Ubuntu, with a made-up model on the processor only. The Linux package asks for `libgomp1` because that file needs it. On a graphics card only a build with the same options was tested, not the file itself.
- Autoference starts that program only when you ask for a measurement, after you chose and trusted it.
- You need at least three processor cores, a processor temperature that can be read, and a normal desktop session with systemd. It usually does not work in a virtual machine.
- On Windows the app needs Microsoft's WebView2 Runtime, which is part of Windows 11. The package does not fetch it. Without it the app does not open and says what is missing.
- It compares a few settings of the processor and, if possible, one AMD graphics card. It can also find that the standard setting is already the best.
- Only AMD cards with the standard Linux driver can be used, and only one card has been tested. Cards of other makers are not used: their free memory is read in another way, and that is not built or tested.
- The graphics card needs a `llama-server` program with Vulkan and enough free memory on the card for the whole model. A fault in the driver of the card can disturb the screen or stop the computer.
- Close other programs first. On a busy computer the result can differ.
- A measurement uses most of the processor for some time. It stops when the computer becomes too warm or too busy, or when you stop it.
- It changes no other program. You copy the options yourself.
- Autoference can also run its own made-up tests. They are off until you allow and start them. Their records stay on this computer, and you can delete them.
- If a group can change your home folder, Autoference does not keep its copy of the AI software there. Choose another folder, or use temporary storage, which is lost when you sign out or restart.
- You can delete a saved copy of a model in the app: choose the copy and then "Delete this copy…". This cannot be undone. Files outside Autoference's storage stay, also the file that you chose first.
- Removing the package leaves everything that Autoference saved: your settings, test records, its copy of the AI software and saved copies of models, which can be many gigabytes. To delete these too, first remove the package and then delete these folders:
  - Linux: `~/.config/org.baryonos.autoference`, `~/.local/share/org.baryonos.autoference`, `~/.local/share/org.baryonos.autoference.models` and `~/.local/share/autoference`. If you set `XDG_CONFIG_HOME` or `XDG_DATA_HOME`, that folder takes the place of `~/.config` or `~/.local/share`. If you chose another folder for the AI software, delete the folder `autoference` in it. If `runtime-trust-v1.sqlite3` is in the chosen folder itself, Autoference uses that folder: check that it holds nothing of your own before you delete it. The app does not list a chosen folder, because it can hold other files.
  - Windows: `%APPDATA%\org.baryonos.autoference`, `%LOCALAPPDATA%\org.baryonos.autoference`, `%LOCALAPPDATA%\org.baryonos.autoference.models` and `%LOCALAPPDATA%\Autoference`.
- You can install an older version over a newer one. If the newer version saved data in a form that the older one does not know, the older one says so and leaves that data unchanged.
- The texts in languages other than English were checked by a model and not by a person.
- Autoference is a research project that lives from what participants contribute. In this version nothing is sent, also when you join. Contributing results is not possible yet.
