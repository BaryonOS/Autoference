"""Exercise the package script with synthetic inputs and a stand-in signature provider."""
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "essential/windows-runtime.ps1"
NAMES = ("vcruntime140.dll", "vcruntime140_1.dll")


class RuntimePair(unittest.TestCase):
    def test_validate_both_before_copying(self):
        shell = shutil.which("pwsh")
        if not shell or subprocess.run([shell, "-Version"], capture_output=True, timeout=15).returncode:
            if os.getenv("GITHUB_ACTIONS") == "true" and os.getenv("RUNNER_OS") == "Linux":
                self.fail("PowerShell Core is required on the Linux CI runner")
            self.skipTest("PowerShell Core is not available")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "VC/Redist/MSVC/1/x64/Microsoft.VC1.CRT"
            source.mkdir(parents=True)
            target = root / "src-tauri/gen/vcruntime"
            target.mkdir(parents=True)
            script = SCRIPT.read_text(encoding="utf-8")
            for name in NAMES:
                data = name.encode("ascii")
                (source / name).write_bytes(data)
                (target / name).write_bytes(b"previous")
                digest = hashlib.sha256(data).hexdigest()
                script, count = re.subn(rf"('{re.escape(name)}'\s*=\s*')[a-f0-9]{{64}}'", rf"\g<1>{digest}'", script)
                self.assertEqual(count, 1)
            script, count = re.subn(r"(?m)^\$vs = & .+$", "$vs = $PSScriptRoot", script)
            self.assertEqual(count, 1)
            trial = root / "trial.ps1"
            trial.write_text(r"""
function Get-AuthenticodeSignature($LiteralPath) {
  $status = 'Valid'
  if ($mode -eq 'refuse' -and $LiteralPath.EndsWith('_1.dll')) { $status = 'NotSigned' }
  if ($mode -eq 'changed' -and $LiteralPath.EndsWith('_1.dll')) {
    Set-Content -LiteralPath $LiteralPath -Value 'changed'
  }
  [pscustomobject]@{Status=$status; SignerCertificate=@{Subject='O=Microsoft Corporation'}}
}
$mode = $args[0]
""" + script, encoding="utf-8")

            def run(mode):
                return subprocess.run([shell, "-NoProfile", "-NonInteractive", "-File", str(trial), mode],
                                      env={**os.environ, "NO_COLOR": "1"}, capture_output=True, text=True, timeout=30)

            refused = run("refuse")
            self.assertNotEqual(refused.returncode, 0)
            self.assertIn("vcruntime140_1.dll is not signed", refused.stderr)
            for name in NAMES:
                self.assertEqual((target / name).read_bytes(), b"previous")
            accepted = run("accept")
            self.assertEqual(accepted.returncode, 0, accepted.stderr)
            for name in NAMES:
                self.assertEqual((target / name).read_bytes(), name.encode("ascii"))
            for name in NAMES:
                (target / name).write_bytes(b"previous")
            changed = run("changed")
            self.assertNotEqual(changed.returncode, 0)
            self.assertIn("vcruntime140_1.dll changed during staging", changed.stderr)
            for name in NAMES:
                self.assertEqual((target / name).read_bytes(), b"previous")
            self.assertEqual(list(target.parent.iterdir()), [target])

            (target / "unrelated").write_bytes(b"keep")
            (source / NAMES[1]).write_bytes(NAMES[1].encode("ascii"))
            unexpected = run("accept")
            self.assertNotEqual(unexpected.returncode, 0)
            self.assertIn("Unexpected runtime folder contents", unexpected.stderr)
            self.assertEqual((target / "unrelated").read_bytes(), b"keep")
            self.assertEqual(list(target.parent.iterdir()), [target])
