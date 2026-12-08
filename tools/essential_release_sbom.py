"""Generate a deterministic CycloneDX lockfile-scope SBOM for development CI.

Requires Python 3.11+ for the standard TOML parser. No application/runtime
dependency, network lookup, package installation or licence clearance.
"""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import re
from urllib.parse import quote

CARGO_LOCKS = ("essential/src-tauri/Cargo.lock", "native/Cargo.lock")
NPM_LOCK = "essential/package-lock.json"
CARGO_REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
VERSION = re.compile(r"[0-9][A-Za-z0-9.+-]{0,80}")


def property_(name, value):
    return {"name": "autoference:" + name, "value": value}


def version_of(row):
    version = row.get("version")
    if not isinstance(version, str) or not VERSION.fullmatch(version):
        raise ValueError("Invalid locked package version")
    return version


def cargo_component(row):
    name = row.get("name")
    if not isinstance(name, str) or not re.fullmatch(r"[A-Za-z0-9_-]+", name):
        raise ValueError("Invalid Cargo package name")
    version = version_of(row)
    result = {"type": "library", "name": name, "version": version}
    if row.get("source") == CARGO_REGISTRY:
        checksum = row.get("checksum", "")
        if not isinstance(checksum, str) or not re.fullmatch(r"[0-9a-f]{64}", checksum):
            raise ValueError("Missing or invalid crates.io archive checksum")
        ref = f"pkg:cargo/{quote(name)}@{quote(version, safe='')}"
        result.update({"bom-ref": ref, "purl": ref,
                       "hashes": [{"alg": "SHA-256", "content": checksum}]})
    elif "source" not in row and "checksum" not in row and name.startswith("autoference-"):
        result["bom-ref"] = f"urn:autoference:local:cargo:{name}@{version}"
        if name == "autoference-essential":
            result["type"] = "application"
    else:
        raise ValueError("Unsupported Cargo package origin")
    return result


def npm_component(path, row):
    if not path.startswith("node_modules/"):
        raise ValueError("Unexpected npm lockfile package path")
    name = path.rsplit("node_modules/", 1)[-1]
    if not re.fullmatch(r"(?:@[a-z0-9._-]+/)?[a-z0-9._-]+", name):
        raise ValueError("Invalid npm package name")
    if row.get("name", name) != name or row.get("link"):
        raise ValueError("Unsupported npm alias or link")
    version = version_of(row)
    if not isinstance(row.get("resolved"), str) or not row["resolved"].startswith("https://registry.npmjs.org/"):
        raise ValueError("Unsupported npm registry origin")
    integrity = row.get("integrity", "")
    if not isinstance(integrity, str) or not integrity.startswith("sha512-"):
        raise ValueError("Missing npm SHA-512 archive integrity")
    digest = base64.b64decode(integrity.removeprefix("sha512-"), validate=True)
    if len(digest) != 64:
        raise ValueError("Invalid npm SHA-512 archive integrity")
    ref = f"pkg:npm/{quote(name, safe='/')}@{quote(version, safe='')}"
    return {"type": "library", "name": name, "version": version,
            "bom-ref": ref, "purl": ref,
            "hashes": [{"alg": "SHA-512", "content": digest.hex()}]}


def build_sbom(root: Path, source_commit: str):
    try:
        import tomllib
    except ImportError as exc:
        raise ValueError("Build-input SBOM tooling requires Python 3.11+") from exc
    if not re.fullmatch(r"[0-9a-f]{40}", source_commit):
        raise ValueError("Expected a complete lowercase source commit SHA")
    components = {}
    origins = {}
    metadata = [
        property_("scope", "locked-build-inputs-all-platforms"),
        property_("source-commit", source_commit),
        property_("hash-scope", "registry-distribution-archives-not-installed-files"),
        property_("limitations", "No target dependency graph, system libraries, installed inventory or licence clearance"),
    ]

    def read_lock(relative):
        raw = (root / relative).read_bytes()
        metadata.append(property_("lock-sha256:" + relative, hashlib.sha256(raw).hexdigest()))
        return raw

    def add(component, relative):
        ref = component["bom-ref"]
        if ref in components and components[ref] != component:
            raise ValueError("Conflicting locked identity or archive integrity")
        components[ref] = component
        origins.setdefault(ref, set()).add(relative)

    root_refs = set()
    for relative in CARGO_LOCKS:
        lock = tomllib.loads(read_lock(relative).decode("utf-8"))
        if lock.get("version") != 4 or not isinstance(lock.get("package"), list) or not lock["package"]:
            raise ValueError("Expected a nonempty Cargo v4 lockfile")
        for row in lock["package"]:
            component = cargo_component(row)
            add(component, relative)
            if (relative == CARGO_LOCKS[0] and component["name"] == "autoference-essential"
                    and component["type"] == "application"):
                root_refs.add(component["bom-ref"])
    if len(root_refs) != 1:
        raise ValueError("Expected one local Essential application identity")

    npm = json.loads(read_lock(NPM_LOCK))
    if npm.get("lockfileVersion") != 3 or not isinstance(npm.get("packages"), dict):
        raise ValueError("Expected npm v3 packages lockfile")
    ui = npm["packages"].get("", {})
    if ui.get("name") != "autoference-essential-ui":
        raise ValueError("Unexpected npm workspace root")
    ui_version = version_of(ui)
    add({"type": "application", "name": ui["name"], "version": ui_version,
         "bom-ref": f"urn:autoference:local:npm:{ui['name']}@{ui_version}"}, NPM_LOCK)
    for path, row in npm["packages"].items():
        if path:
            add(npm_component(path, row), NPM_LOCK)
    if len(npm["packages"]) < 2:
        raise ValueError("Missing npm locked build inputs")

    for ref, component in components.items():
        component["properties"] = [property_("lockfile", relative)
                                   for relative in sorted(origins[ref])]
    root_component = components.pop(root_refs.pop())
    return {
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "version": 1,
        "metadata": {"component": root_component, "properties": metadata},
        "components": [components[ref] for ref in sorted(components)],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--source-commit", required=True)
    args = parser.parse_args()
    try:
        bom = build_sbom(args.root, args.source_commit)
        print(json.dumps(bom, sort_keys=True, indent=2, ensure_ascii=True))
    except (OSError, ValueError, TypeError, KeyError) as error:
        parser.exit(1, f"Build-input SBOM failed: {error}\n")


if __name__ == "__main__":
    main()
