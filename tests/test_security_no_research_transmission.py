"""The Rust product source has no ordinary path that sends research data.

A source regression against accidents and unreviewed changes, not a network
trace, an audit or a proof: data in a URL or header, raw system calls and a
remote address in a listed loopback file are not recognized. The renderer's
connection policy is covered by test_security_desktop_authority, the disabled
server by test_security_inert_staging_contract. Extend these sets only for a
reviewed reason that sends no research data; a transmission path needs its own
decision (ADR-011 section 7).
"""
from pathlib import Path
import re
import subprocess
import unittest

try:
    import tomllib
except ImportError:  # Python 3.10
    tomllib = None

ROOT = Path(__file__).resolve().parents[1]
SOURCES = ("native/*/src/*.rs", "essential/src-tauri/src/*.rs")
COMMENT = re.compile(r"(?<!:)//[^\n]*")
NETWORK = re.compile(r"reqwest|(?:std|tokio|rustix)::net::(?!Ip|SocketAddr|\{(?:\s*(?:Ip|SocketAddr)\w*\s*,?)+\})|Tcp(?:Stream|Listener)|UdpSocket"
                     r"|Unix(?:Stream|Datagram)|ToSocketAddrs|Command::new\(\"(?:[^\"]*/)?(?:curl|wget|nc)\"")
# Loopback to a local inference server, or public model discovery and download.
NETWORK_FILES = frozenset({
    "essential/src-tauri/src/selected_service.rs",
    "native/core/src/inference_measurement.rs",
    "native/core/src/runtime/loopback.rs",
    "native/core/src/runtime/owned_session.rs",
    "native/core/src/runtime/readiness.rs",
    "native/core/src/supervision/owned_listener.rs",
    "native/core/src/workload/io_fixture.rs",
    "native/models/src/catalogue_https.rs",
    "native/models/src/custom_discovery.rs",
    "native/models/src/hub_artifacts/transfer.rs",
    "native/models/src/hub_artifacts/transfer/journaled.rs",
    "native/models/src/hub_artifacts/transfer/tls_fixture.rs",
    "native/models/src/lib.rs",
    "native/storage/src/runtime_journal/controlled/linux/cpu.rs",
})
# Only this crate may reach another computer, and it only reads.
CLIENT_CRATE = "native/models/"
UPLOAD = re.compile(r"(?:\.|::)(?:post|put|patch|request|multipart|body|json|form|execute)\(|Method::(?:POST|PUT|PATCH|from_bytes)")
RESEARCH = re.compile(r"anonymous_contribution|collective_empirical|collective_outbox|offline_outbox|offline_collective"
                      r"|(?:::|[{,])\s*(?:participation|contribution)\b|\b(?:participation|contribution)::")
# Every direct dependency, so that a new one is looked at first.
DEPENDENCIES = frozenset({
    "autoference-contracts", "autoference-core", "autoference-models", "autoference-storage",
    "autoference-windows-fs", "base64", "getrandom", "gtk", "openssl", "rusqlite", "rustix", "serde",
    "serde_json", "sha2", "sysinfo", "tauri", "tauri-build", "windows-sys",
})
CLIENT_DEPENDENCIES = frozenset({"reqwest", "tokio"})


def tracked(*patterns):
    names = subprocess.run(["git", "ls-files", "-z", "--", *patterns], cwd=ROOT,
                           check=True, capture_output=True, text=True).stdout
    return {name: (ROOT / name).read_text(encoding="utf-8") for name in names.split("\0") if name}


def dependencies(table):
    for key, value in table.items():
        if key.endswith("dependencies") and isinstance(value, dict):
            for name, spec in value.items():
                yield (spec.get("package", name) if isinstance(spec, dict) else name), spec
        elif isinstance(value, dict):
            yield from dependencies(value)


def violations(sources, manifests):
    sources = {name: COMMENT.sub("", text) for name, text in sources.items()}
    found = [f"{name}: unreviewed network code" for name, text in sources.items()
             if NETWORK.search(text) and name not in NETWORK_FILES]
    found += [f"{name}: request that can carry data out" for name, text in sources.items()
              if name.startswith(CLIENT_CRATE) and UPLOAD.search(text)]
    found += [f"{name}: network code uses research records" for name, text in sources.items()
              if name in NETWORK_FILES and RESEARCH.search(text)]
    found += [f"{name}: unreviewed dependency {dependency}" for name, text in manifests.items()
              for dependency, spec in dependencies(tomllib.loads(text)) if dependency not in DEPENDENCIES
              and not (name == "native/core/Cargo.toml" and dependency == "autoference-parameter-domain"
                       and spec == {"path": "../parameter-domain"})
              and not (name == "native/core/Cargo.toml" and dependency == "autoference-cpu-reserve"
                       and spec == {"path": "../cpu-reserve"})
              # Only checks signatures; test_essential_release_verifier lists the one call.
              and not (name == "native/release-trust/Cargo.toml" and dependency == "aws-lc-rs")
              and not (name.startswith(CLIENT_CRATE) and dependency in CLIENT_DEPENDENCIES)]
    return found


@unittest.skipUnless(tomllib, "Reading the manifests needs Python 3.11 or later")
class NoResearchTransmissionTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.sources = tracked(*SOURCES)
        cls.manifests = tracked("native/*Cargo.toml", "essential/src-tauri/Cargo.toml")

    def test_product_source_has_no_research_transmission(self):
        self.assertLessEqual(NETWORK_FILES, self.sources.keys())
        self.assertIn("native/models/Cargo.toml", self.manifests)
        self.assertEqual(violations(self.sources, self.manifests), [])

    def test_parameter_domain_is_local_and_checked_for_network_use(self):
        source = "native/parameter-domain/src/lib.rs"
        self.assertIn(source, self.sources)
        self.assertIn("native/parameter-domain/Cargo.toml", self.manifests)
        changed = {**self.sources, source: "use std::net::TcpStream;"}
        self.assertEqual(len(violations(changed, self.manifests)), 1)
        external = '[dependencies]\nautoference-parameter-domain = "1"'
        self.assertEqual(len(violations(self.sources, {"native/core/Cargo.toml": external})), 1)

    def test_cpu_reserve_is_local_and_checked_for_network_use(self):
        source = "native/cpu-reserve/src/lib.rs"
        self.assertIn(source, self.sources)
        self.assertIn("native/cpu-reserve/Cargo.toml", self.manifests)
        changed = {**self.sources, source: "use std::net::TcpStream;"}
        self.assertEqual(len(violations(changed, self.manifests)), 1)
        for spec in ('"1"', '{ path = "../elsewhere" }', '{ path = "../cpu-reserve", version = "1" }'):
            external = '[dependencies]\nautoference-cpu-reserve = ' + spec
            self.assertEqual(len(violations(self.sources, {"native/core/Cargo.toml": external})), 1)

    def test_the_signature_library_is_only_for_the_release_check(self):
        source = "native/release-trust/src/lib.rs"
        self.assertIn(source, self.sources)
        self.assertIn("native/release-trust/Cargo.toml", self.manifests)
        changed = {**self.sources, source: "use std::net::TcpStream;"}
        self.assertEqual(len(violations(changed, self.manifests)), 1)
        for name in ("native/models/Cargo.toml", "native/storage/Cargo.toml", "essential/src-tauri/Cargo.toml"):
            self.assertEqual(len(violations(self.sources, {name: '[dependencies]\naws-lc-rs = "=1.20.0"'})), 1)

    def test_a_new_path_is_refused(self):
        outbox = "native/storage/src/collective_outbox.rs"
        client = "native/models/src/catalogue_https.rs"
        cases = [
            (outbox, "use std::net::TcpStream;"),
            ("native/core/src/upload.rs", "reqwest::blocking::Client::new()"),
            (client, "client.post(url).send()"),
            (client, "use autoference_core::anonymous_contribution;"),
            (client, "use autoference_contracts::collective_empirical;"),
            (client, "use autoference_storage::contribution;"),
            (client, "use autoference_storage::{preferences, contribution};"),
            (client, 'client.execute(request)'),
            (outbox, "std::os::unix::net::UnixDatagram::unbound()"),
            (outbox, 'Command::new("curl")'),
            (outbox, 'Command::new("/usr/bin/curl")'),
            (client, "ureq::post(url)"),
            (client, "builder.json(&record)"),
        ]
        for name, text in cases:
            with self.subTest(name=name, text=text):
                changed = {**self.sources, name: self.sources.get(name, "") + "\n" + text}
                self.assertEqual(len(violations(changed, self.manifests)), 1)
        for text in ('[dependencies]\nureq = "3"', '[dependencies.reqwest]\nversion = "1"',
                     '[dependencies]\nserde = { package = "minreq", version = "2" }',
                     '[target."cfg(unix)".dependencies]\n"surf" = "2"'):
            with self.subTest(manifest=text):
                manifest = {**self.manifests, "native/storage/Cargo.toml": text}
                self.assertEqual(len(violations(self.sources, manifest)), 1)

    def test_a_new_client_dependency_is_refused_in_the_client_crate_too(self):
        manifest = {**self.manifests, CLIENT_CRATE + "Cargo.toml": '[dependencies]\nureq = "3"'}
        self.assertEqual(len(violations(self.sources, manifest)), 1)

    def test_ordinary_code_is_accepted(self):
        outbox = "native/storage/src/collective_outbox.rs"
        loopback = "native/core/src/runtime/loopback.rs"
        for name, text in ((outbox, "// reqwest is not used here"), (outbox, "use std::net::IpAddr;"),
                           (outbox, "use std::net::{IpAddr, SocketAddr};"), (loopback, '"participation"'),
                           (loopback, "// independent of participation")):
            with self.subTest(name=name, text=text):
                changed = {**self.sources, name: self.sources[name] + "\n" + text}
                self.assertEqual(violations(changed, self.manifests), [])


if __name__ == "__main__":
    unittest.main()
