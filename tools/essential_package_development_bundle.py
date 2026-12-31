"""Collect allowlisted unsigned desktop build outputs for manual workflow downloads.

This developer tool handles trusted build outputs, not untrusted packages. Its
receipt and checksums identify bytes; they are not signatures or release approval.
It does not install, execute, publish a release or enable application features.
"""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tarfile


RELEASE = Path("essential/src-tauri/target/release")
PLATFORMS = ("Linux", "Windows", "macOS")
TARGETS = {
    "Linux": ("x86_64-unknown-linux-gnu",),
    "Windows": ("x86_64-pc-windows-msvc",),
    "macOS": ("aarch64-apple-darwin", "x86_64-apple-darwin"),
}
SCHEMA = "autoference-essential-development-download-v1"


class DirtyCheckoutError(ValueError):
    """The source index or working tree contains uncommitted changes."""


def require_clean_checkout(root: Path, source_commit: str) -> None:
    """Check source state; ignored build outputs are not artifact provenance."""
    head = subprocess.run(
        ["git", "-C", str(root), "rev-parse", "--verify", "HEAD"],
        check=True, capture_output=True, text=True, timeout=10,
    ).stdout.strip()
    if head != source_commit:
        raise ValueError("Source commit does not match the checkout HEAD")
    status = subprocess.run(
        ["git", "-C", str(root), "status", "--porcelain=v1", "-z",
         "--untracked-files=all", "--ignore-submodules=none"],
        check=True, capture_output=True, timeout=10,
    ).stdout
    if status:
        raise DirtyCheckoutError("Development bundle requires a clean index and working tree")


def file_record(path: Path) -> dict:
    if not stat.S_ISREG(path.lstat().st_mode):
        raise ValueError("Expected a regular build output")
    digest = hashlib.sha256()
    size = 0
    with path.open("rb") as stream:
        while chunk := stream.read(1024 * 1024):
            digest.update(chunk)
            size += len(chunk)
    if size == 0 or path.stat().st_size != size:
        raise ValueError("Empty or changed build output")
    return {"name": path.name, "sha256": digest.hexdigest(), "size_bytes": size}


def checked_path(root: Path, path: Path) -> None:
    """Refuse links/special entries in the selected trusted output tree."""
    current = root
    for part in path.relative_to(root).parts:
        if re.fullmatch(r"[A-Za-z0-9._+ -]{1,200}", part) is None:
            raise ValueError("Unsupported build output name")
        current = current / part
        try:
            mode = current.lstat().st_mode
        except FileNotFoundError:
            raise ValueError("Missing required build output") from None
        if not (stat.S_ISDIR(mode) or stat.S_ISREG(mode)) or mode & 0o7000:
            raise ValueError("Links, special entries and privileged modes are not allowed")


def one_output(root: Path, directory: Path, pattern: str) -> Path:
    checked_path(root, directory)
    matches = sorted(directory.glob(pattern))
    if len(matches) != 1:
        raise ValueError("Expected exactly one platform package")
    checked_path(root, matches[0])
    return matches[0]


def copy_checked(source: Path, destination: Path) -> None:
    expected = file_record(source)
    shutil.copyfile(source, destination)
    if file_record(destination) != expected or file_record(source) != expected:
        raise ValueError("Copied artifact does not match the observed build output")


def archive_app(root: Path, app: Path, destination: Path) -> None:
    executable = app / "Contents/MacOS/autoference-essential"
    checked_path(root, executable)
    file_record(executable)
    if not executable.stat().st_mode & 0o111:
        raise ValueError("macOS application executable lacks executable permissions")
    members = sorted([app, *app.rglob("*")])
    with destination.open("xb") as output:
        with gzip.GzipFile(filename="", fileobj=output, mode="wb", mtime=0) as compressed:
            with tarfile.open(fileobj=compressed, mode="w", format=tarfile.PAX_FORMAT) as archive:
                for member in members:
                    checked_path(root, member)
                    info = archive.gettarinfo(str(member), str(member.relative_to(app.parent)))
                    info.uid = info.gid = 0
                    info.uname = info.gname = ""
                    info.mtime = 0
                    info.pax_headers = {}
                    if info.isdir():
                        archive.addfile(info)
                    else:
                        with member.open("rb") as stream:
                            archive.addfile(info, stream)


def readme(platform: str, source_commit: str, target: str, package_version: str) -> str:
    usage = {
        "Linux": "Open the .deb with the distribution's package installer. The build targets Ubuntu 24.04 x86-64 and requires its WebKitGTK 4.1 desktop dependencies.",
        "Windows": "Use the .msi for installation. The application is unsigned; Windows WebView2 must be available.",
        "macOS": "Extract the .app.tar.gz archive to preserve executable permissions. The application is unsigned and is not notarized. macOS may prevent it from opening.",
    }[platform]
    return (
        "Autoference Essential - unsigned test version\n\n"
        f"Platform: {platform}\nCompiler host target: {target}\n"
        f"Application version: {package_version}\nSource commit: {source_commit}\n\n"
        f"{usage}\n\n"
        "Implemented application functions include onboarding in 24 languages, saved local preferences, "
        "CPU/RAM/GPU and runtime/cache inventory, explicit local-service model metadata inspection, "
        "read-only research inventory and native learning/evaluation over a completed local research "
        "session. Model shortlists are unverified hypotheses.\n\n"
        "On Linux and Windows x86-64 this test version runs a local model only when the person starts a "
        "measurement, with the model and the runtime they chose and trusted. On macOS "
        "it starts no model. It does not install models, change other programs or transmit "
        "research contributions. Internal contracts and software "
        "fixtures do not establish those operational capabilities. No Python runtime is required "
        "by the installed application.\n\n"
        "Linux package verification includes an extracted-application window probe, and "
        "Windows verification a start of the unpacked program, not its installation. "
        "macOS verification covers package structure only, not installation or startup. "
        "No physical inference, safety qualification, reproducible release, production signing "
        "or universal platform support is claimed.\n\n"
        "SHA256SUMS identifies every supplied file except itself. development-build.json records "
        "the package hashes and clean checkout commit. The collector does not establish that "
        "preexisting binaries were built from that commit; source-to-build provenance relies on "
        "the clean CI checkout and its preceding build steps. These are unsigned development "
        "receipts, not authenticated update metadata.\n"
    )


def build_bundle(root: Path, output: Path, platform: str, source_commit: str, target: str) -> dict:
    if platform not in PLATFORMS:
        raise ValueError("Unsupported development platform")
    if target not in TARGETS[platform]:
        raise ValueError("Unsupported compiler host target for the selected platform")
    if re.fullmatch(r"[0-9a-f]{40}", source_commit) is None:
        raise ValueError("Expected a complete lowercase source commit SHA")
    root = root.resolve(strict=True)
    output = output.parent.resolve(strict=True) / output.name
    if output.is_relative_to(root):
        raise ValueError("Development download must be outside the source checkout")
    require_clean_checkout(root, source_commit)
    config = json.loads((root / "essential/src-tauri/tauri.conf.json").read_text(encoding="utf-8"))
    package_version = config.get("version") if isinstance(config, dict) else None
    if not isinstance(package_version, str) or re.fullmatch(
        r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)", package_version
    ) is None:
        raise ValueError("Expected a numeric application version in the Tauri configuration")
    if platform == "Linux":
        sources = [one_output(root, root / RELEASE / "bundle/deb", "*.deb")]
    elif platform == "Windows":
        # Not the program alone: it does not start without the runtime files in the package.
        sources = [one_output(root, root / RELEASE / "bundle/msi", "*.msi")]
    else:
        sources = [one_output(root, root / RELEASE / "bundle/macos", "*.app")]
    for source in sources:
        checked_path(root, source)
        if platform != "macOS":
            file_record(source)

    # A new dedicated directory prevents unrelated target-tree files from being uploaded.
    output.mkdir()
    try:
        for source in sources:
            if platform == "macOS":
                archive_app(root, source, output / f"{source.name}.tar.gz")
            else:
                copy_checked(source, output / source.name)
        require_clean_checkout(root, source_commit)
        receipt = {
            "schema": SCHEMA,
            "channel": "unsigned-development",
            "source_commit": source_commit,
            "platform": platform,
            "target": target,
            "package_version": package_version,
            "artifacts": [file_record(path) for path in sorted(output.iterdir())],
        }
        (output / "development-build.json").write_text(
            json.dumps(receipt, sort_keys=True, indent=2) + "\n", encoding="ascii")
        (output / "SOURCE_COMMIT.txt").write_text(source_commit + "\n", encoding="ascii")
        (output / "README.txt").write_text(
            readme(platform, source_commit, target, package_version), encoding="ascii")
        records = [file_record(path) for path in sorted(output.iterdir())]
        (output / "SHA256SUMS").write_text(
            "".join(f'{record["sha256"]}  {record["name"]}\n' for record in records),
            encoding="ascii")
        return receipt
    except BaseException:
        shutil.rmtree(output)
        raise


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--platform", choices=PLATFORMS, required=True)
    parser.add_argument("--source-commit", required=True)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    try:
        receipt = build_bundle(args.root, args.output, args.platform, args.source_commit, args.target)
    except DirtyCheckoutError:
        parser.exit(1, "Development bundle failed: source_checkout_dirty.\n")
    except (OSError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Development bundle failed: missing, inconsistent or unsupported build inputs.\n")
    print(json.dumps(receipt, sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
