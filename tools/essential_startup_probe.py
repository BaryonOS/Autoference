"""Linux/Xvfb CI smoke test; no user database, runtime or model execution."""
import os
import pathlib
import signal
import subprocess
import sys
import tempfile
import time
from essential_contract_fixture import create_fixture


def cpu_seconds(pid):
    fields = pathlib.Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def rss_kib(pid):
    lines = pathlib.Path(f"/proc/{pid}/status").read_text().splitlines()
    return int(next(line.split()[1] for line in lines if line.startswith("VmRSS:")))


def main():
    binary = pathlib.Path(sys.argv[1]).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="essential-fixture-") as directory:
        root = pathlib.Path(directory)
        home = root / "home"
        create_fixture(home / "ai/autotuner-results/experiments.sqlite3")
        env = dict(os.environ, HOME=str(home), AUTOFERENCE_STARTUP_PROBE="1")
        for variable in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"):
            path = root / variable
            path.mkdir()
            env[variable] = str(path)
        # Exclude inherited host runtime hints. No executable is launched by
        # the discovery command; the probe itself launches only Essential.
        env["PATH"] = "/usr/bin:/bin"
        with tempfile.TemporaryFile() as log:
            started = time.monotonic()
            process = subprocess.Popen([str(binary)], env=env, stdout=log,
                                       stderr=subprocess.STDOUT, start_new_session=True)
            try:
                while time.monotonic() - started < 45:
                    data = os.pread(log.fileno(), 1024 * 1024, 0)
                    if process.poll() is not None:
                        raise RuntimeError("Essential exited before native IPC")
                    if (b"essential-runtime-ipc:desktop_path_only" in data and b"essential-knowledge-ipc:stored_unverified" in data
                            and b"essential-hardware-ipc:desktop_native_partial" in data):
                        break
                    time.sleep(.1)
                else:
                    raise RuntimeError("Webview IPC startup timed out")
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
                print(os.pread(log.fileno(), 1024 * 1024, 0).decode(errors="replace"), file=sys.stderr)
                raise
            finally:
                # The process group was created by this fixture-only probe.
                try:
                    os.killpg(process.pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    os.killpg(process.pid, signal.SIGKILL)
                    process.wait(timeout=5)


if __name__ == "__main__":
    main()
