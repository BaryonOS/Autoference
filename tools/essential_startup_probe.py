"""Linux/Xvfb smoke test of actual webview IPC and offline app storage."""
from contextlib import suppress
import json
import os
import pathlib
import signal
import subprocess
import sys
import tempfile
import time


LOG_CHUNK_BYTES = 64 * 1024


def cpu_seconds(pid):
    fields = pathlib.Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def rss_kib(pid):
    lines = pathlib.Path(f"/proc/{pid}/status").read_text().splitlines()
    return int(next(line.split()[1] for line in lines if line.startswith("VmRSS:")))


def probe(binary, env, fixture_state, *, sample=False, outbox_state=None, crash=False):
    markers = (
        b"essential-runtime-ipc:desktop_path_only",
        b"essential-knowledge-ipc:stored_unverified",
        b"essential-hardware-ipc:desktop_native_partial",
        f"essential-offline-collective-ipc:{fixture_state}".encode(),
    )
    if outbox_state is not None:
        markers += (f"essential-offline-outbox-ipc:{outbox_state}".encode(),)
    remaining = set(markers)
    overlap = max(map(len, markers)) - 1
    offset = 0
    tail = b""
    with tempfile.TemporaryFile() as log:
        fd = log.fileno()

        def scan_log():
            nonlocal offset, tail, remaining
            end = os.fstat(fd).st_size
            while remaining and offset < end:
                chunk = os.pread(fd, min(LOG_CHUNK_BYTES, end - offset), offset)
                if not chunk:
                    break
                offset += len(chunk)
                data = tail + chunk
                remaining = {marker for marker in remaining if marker not in data}
                tail = data[-overlap:]

        started = time.monotonic()
        process = subprocess.Popen([str(binary)], env=env, stdout=log,
                                   stderr=subprocess.STDOUT, start_new_session=True)
        try:
            while True:
                scan_log()
                if (exit_code := process.poll()) is not None:
                    scan_log()
                    stage = "before" if remaining else "after"
                    raise RuntimeError(f"Essential exited {stage} native IPC (exit {exit_code})")
                if not remaining:
                    break
                time_left = started + 45 - time.monotonic()
                if time_left <= 0:
                    raise RuntimeError(f"Webview IPC startup timed out awaiting {fixture_state}")
                time.sleep(min(.1, time_left))
            if sample:
                elapsed = time.monotonic() - started
                cpu_before = cpu_seconds(process.pid)
                sample_start = time.monotonic()
                time.sleep(2)
                cpu = (cpu_seconds(process.pid) - cpu_before) / (time.monotonic() - sample_start) * 100
                print(f"Native webview IPC reached: {elapsed:.3f} s")
                print(f"Essential main process RSS: {rss_kib(process.pid)} KiB")
                print(f"Essential main process CPU over 2 s (one-core percent): {cpu:.2f}%")
                print(f"Debug executable size: {binary.stat().st_size} bytes")
                print("WebView child processes and installer size are not measured.")
        except BaseException:
            end = os.fstat(fd).st_size
            offset = max(0, end - LOG_CHUNK_BYTES)
            if offset:
                print(f"Essential log tail (starting at byte {offset}):", file=sys.stderr)
            print(os.pread(fd, LOG_CHUNK_BYTES, offset).decode(errors="replace"), file=sys.stderr)
            raise
        finally:
            # The process group was created by this fixture-only probe.
            with suppress(ProcessLookupError):
                os.killpg(process.pid, signal.SIGKILL if crash else signal.SIGTERM)
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                with suppress(ProcessLookupError):
                    os.killpg(process.pid, signal.SIGKILL)
                process.wait(timeout=5)
        if crash and process.returncode != -signal.SIGKILL:
            raise RuntimeError(f"Essential crash probe exited with {process.returncode}")


def main():
    from essential_contract_fixture import create_fixture

    binary = pathlib.Path(sys.argv[1]).resolve(strict=True)
    tools = pathlib.Path(__file__).parent
    fixture = tools / "fixtures/essential-offline-collective-timed"
    pin, manifest, features, issued, expiry = (fixture / "policy.txt").read_text().splitlines()
    identifier = json.loads(
        (tools.parent / "essential/src-tauri/tauri.conf.json").read_text()
    )["identifier"]
    with tempfile.TemporaryDirectory(prefix="essential-fixture-") as directory:
        root = pathlib.Path(directory)
        home = root / "home"
        incumbent = home / "ai/autotuner-results/experiments.sqlite3"
        create_fixture(incumbent)
        incumbent_bytes = incumbent.read_bytes()
        env = {k: v for k, v in os.environ.items()
               if not k.startswith(("AUTOFERENCE_FIXTURE_CACHE_", "AUTOFERENCE_FIXTURE_OUTBOX_"))}
        env.update(HOME=str(home), AUTOFERENCE_STARTUP_PROBE="1", PATH="/usr/bin:/bin")
        for variable in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"):
            path = root / variable
            path.mkdir()
            env[variable] = str(path)

        cache = pathlib.Path(env["XDG_DATA_HOME"]) / identifier / "collective-fixture-v1.sqlite3"
        outbox = cache.with_name("collective-outbox-fixture-v1.sqlite3")
        probe(binary, env, "unconfigured", sample=True, outbox_state="unconfigured")
        if outbox.exists():
            raise RuntimeError("An unconfigured app created the fixture outbox")
        if cache.exists():
            raise RuntimeError("An unconfigured app created the fixture cache")

        policy = dict(env, AUTOFERENCE_FIXTURE_CACHE_PIN=pin,
                      AUTOFERENCE_FIXTURE_CACHE_MANIFEST=manifest,
                      AUTOFERENCE_FIXTURE_CACHE_REQUEST=json.dumps([float(x) for x in features.split()]),
                      AUTOFERENCE_FIXTURE_CACHE_CLOCK=issued)
        probe(binary, dict(policy,
                          AUTOFERENCE_FIXTURE_CACHE_RECOMMENDATION=(fixture / "recommendation.json").read_text(),
                          AUTOFERENCE_FIXTURE_CACHE_BUNDLE=(fixture / "bundle.json").read_text()),
              "fixture_match")
        if not cache.is_file():
            raise RuntimeError("The native app did not publish its offline fixture cache")

        probe(binary, policy, "fixture_match")
        probe(binary, dict(policy, AUTOFERENCE_FIXTURE_CACHE_CLOCK=expiry), "local_fallback")
        if incumbent.read_bytes() != incumbent_bytes:
            raise RuntimeError("The fixture cache changed the engine incumbent database")
        print("Offline collective fixture IPC passed: publication, restart, expiry and incumbent preservation.")

        def outbox_launch(step, expected, *, crash=False):
            probe(binary, dict(env, AUTOFERENCE_FIXTURE_OUTBOX_STEP=step), "unconfigured",
                  outbox_state=expected, crash=crash)

        outbox_launch("enqueue", "pending")
        outbox_launch("claim", "claimed", crash=True)
        outbox_launch("observe", "claimed")
        outbox_launch("resume", "receipt_deduplicated")
        outbox_launch("observe", "received")
        # A separate app data directory exercises withdrawal of an in-flight claim.
        withdrawal_data = root / "withdrawal-data"
        withdrawal_data.mkdir()
        env["XDG_DATA_HOME"] = str(withdrawal_data)
        outbox_launch("enqueue", "pending")
        outbox_launch("claim", "claimed")
        outbox_launch("withdraw", "withdrawn")
        outbox_launch("late_receipt", "late_receipt_refused")
        if incumbent.read_bytes() != incumbent_bytes:
            raise RuntimeError("The fixture outbox changed the engine incumbent database")
        print("Offline outbox IPC passed: SIGKILL recovery, duplicate receipt, withdrawal and late refusal.")


if __name__ == "__main__":
    main()
