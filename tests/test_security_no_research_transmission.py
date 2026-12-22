"""The checked-in product code has no path that sends research data.

A source regression, not a network trace or an audit. The renderer's connection
policy is covered by test_security_desktop_authority and the disabled server by
test_security_inert_staging_contract. Opening a transmission path needs its own
reviewed decision: do not make it pass by extending these sets.
"""
from pathlib import Path
import re
import subprocess
import unittest

ROOT = Path(__file__).resolve().parents[1]
SOURCES = ("native/*/src/*.rs", "essential/src-tauri/src/*.rs")
NETWORK = re.compile(r"reqwest|std::net|tokio::net|Tcp(?:Stream|Listener)|UdpSocket|UnixStream|ToSocketAddrs")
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
UPLOAD = re.compile(r"\.(?:post|put|patch|request|multipart|body)\(|Method::(?:POST|PUT|PATCH)")
RESEARCH = re.compile(r"anonymous_contribution|collective_outbox|offline_outbox|offline_collective|participation")
CLIENT_DEPENDENCY = re.compile(r"^\s*(?:reqwest|ureq|hyper|curl|isahc|attohttpc|tungstenite)\b", re.M)


def tracked(*patterns):
    names = subprocess.run(["git", "ls-files", "-z", "--", *patterns], cwd=ROOT,
                           check=True, capture_output=True, text=True).stdout
    return {name: (ROOT / name).read_text(encoding="utf-8") for name in names.split("\0") if name}


def violations(sources, manifests):
    found = [f"{name}: unreviewed network code" for name, text in sources.items()
             if NETWORK.search(text) and name not in NETWORK_FILES]
    found += [f"{name}: request that can carry data out" for name, text in sources.items()
              if name.startswith(CLIENT_CRATE) and UPLOAD.search(text)]
    found += [f"{name}: network code uses research records" for name, text in sources.items()
              if name in NETWORK_FILES and RESEARCH.search(text)]
    found += [f"{name}: network client dependency" for name, text in manifests.items()
              if CLIENT_DEPENDENCY.search(text) and not name.startswith(CLIENT_CRATE)]
    return found


class NoResearchTransmissionTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.sources = tracked(*SOURCES)
        cls.manifests = tracked("native/*Cargo.toml", "essential/src-tauri/Cargo.toml")

    def test_product_source_has_no_research_transmission(self):
        self.assertTrue(NETWORK_FILES <= self.sources.keys())
        self.assertIn("native/models/Cargo.toml", self.manifests)
        self.assertEqual(violations(self.sources, self.manifests), [])

    def test_a_new_path_is_refused(self):
        outbox = "native/storage/src/collective_outbox.rs"
        client = "native/models/src/catalogue_https.rs"
        cases = [
            (outbox, "use std::net::TcpStream;"),
            ("native/core/src/upload.rs", "reqwest::blocking::Client::new()"),
            (client, "client.post(url).send()"),
            (client, "use autoference_core::anonymous_contribution;"),
        ]
        for name, text in cases:
            with self.subTest(name=name, text=text):
                changed = {**self.sources, name: self.sources.get(name, "") + "\n" + text}
                self.assertEqual(len(violations(changed, self.manifests)), 1)
        manifest = {**self.manifests, "native/storage/Cargo.toml": '[dependencies]\nureq = "3"\n'}
        self.assertEqual(len(violations(self.sources, manifest)), 1)


if __name__ == "__main__":
    unittest.main()
