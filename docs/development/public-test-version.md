# Public test version

Nothing has been published. This page says what a first public test version would
be, what must be true first, and what its users must know. Publishing needs the
explicit approval of the maintainer.

## Scope

One Debian package for Ubuntu 24.04 on x86-64, called a test version everywhere.
The Windows and macOS packages stay out: their installation and start have never
been tested.

## Before it is published

- [ ] The package comes from a workflow run on `main`, and the person who installs it can check that.
- [ ] Installed, started, used from start to finish and removed on a clean computer, with the same file that is published.
- [ ] No data leaves the computer. The application has no switch to turn sending on.
- [ ] The text below is in the release description.
- [ ] The maintainer approved this exact file.

## Where the package comes from

The workflow **Essential unsigned development packages** can record, for a run on
`main`, that a package with this exact content was built from this repository and
commit. It needs no key that can leak and costs nothing. The record is public and
cannot be removed, so the choice `attest` is off and is used only after approval.
Anyone can then check a download:

```bash
gh attestation verify <package>.deb --repo BaryonOS/Autoference
```

This proves the origin. It does not prove that the application is free of faults,
and the package installer of the system does not check it.

## What users must know

- It is a test version. Settings may be lost with a later version, and there are no automatic updates.
- Autoference brings no AI software or model. You need a `llama-server` program (tested with llama.cpp revision `aace1f594`) and a model file that you already have.
- Autoference starts that program only when you ask for a measurement, after you chose and trusted it.
- It compares a few settings of the processor. It can also find that the standard setting is already the best.
- Close other programs first. On a busy computer the result can differ.
- A measurement uses the processor fully for some time. It stops when the computer becomes too warm or too busy, or when you stop it.
- It changes no other program. You copy the options yourself.
- If your home folder can be changed by a group, Autoference keeps nothing in it and offers temporary storage instead.
- The texts in languages other than English were checked by a model and not by a person.
- Nothing is sent. Contributing results is not possible yet.
