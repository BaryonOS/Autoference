"""Software-only startup of the extracted unsigned Linux development package."""
import os
import pathlib
import signal
import subprocess
import sys
import tempfile
import time

from essential_contract_fixture import create_fixture


def descendants(pid):
    result = set()
    todo = [pid]
    while todo:
        current = todo.pop()
        if current in result:
            continue
        result.add(current)
        try:
            tasks = pathlib.Path(f"/proc/{current}/task")
            for task in tasks.iterdir():
                todo.extend(int(x) for x in (task / "children").read_text().split())
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            pass
    return result


def snapshot(pid):
    records = {}
    for child in descendants(pid):
        try:
            stat = pathlib.Path(f"/proc/{child}/stat").read_text().rsplit(")", 1)[1].split()
            cpu = (int(stat[11]) + int(stat[12])) / os.sysconf("SC_CLK_TCK")
            status = pathlib.Path(f"/proc/{child}/status").read_text().splitlines()
            rss = next(int(line.split()[1]) for line in status if line.startswith("VmRSS:"))
            pss = None
            try:
                rollup = pathlib.Path(f"/proc/{child}/smaps_rollup").read_text().splitlines()
                pss = next(int(line.split()[1]) for line in rollup if line.startswith("Pss:"))
            except (OSError, StopIteration):
                pass
            records[child] = (cpu, rss, pss)
        except (OSError, StopIteration, IndexError, ValueError):
            continue
    return records


def main():
    package = pathlib.Path(sys.argv[1]).resolve(strict=True)
    subprocess.run(["dpkg-deb", "--info", str(package)], check=True, timeout=15)
    with tempfile.TemporaryDirectory(prefix="essential-package-fixture-") as directory:
        root = pathlib.Path(directory)
        extracted = root / "extracted"
        subprocess.run(["dpkg-deb", "--extract", str(package), str(extracted)], check=True, timeout=30)
        binary = extracted / "usr/bin/autoference-essential"
        if not binary.is_file():
            raise RuntimeError("Expected executable missing from package")
        home = root / "home"
        create_fixture(home / "ai/autotuner-results/experiments.sqlite3")
        env = dict(os.environ, HOME=str(home), PATH="/usr/bin:/bin")
        for variable in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"):
            path = root / variable
            path.mkdir()
            env[variable] = str(path)
        with tempfile.TemporaryFile() as log:
            started = time.monotonic()
            process = subprocess.Popen([str(binary)], env=env, stdout=log,
                                       stderr=subprocess.STDOUT, start_new_session=True)
            try:
                while time.monotonic() - started < 45:
                    if process.poll() is not None:
                        raise RuntimeError("Packaged application exited before mapping a window")
                    found = subprocess.run(["xdotool", "search", "--onlyvisible", "--name",
                                            "^Autoference Essential$"], capture_output=True, timeout=3)
                    if found.returncode == 0 and found.stdout.strip():
                        break
                    time.sleep(.15)
                else:
                    raise RuntimeError("Packaged application window not found")
                elapsed = time.monotonic() - started
                time.sleep(1)
                before = snapshot(process.pid)
                sample_start = time.monotonic()
                time.sleep(2)
                after = snapshot(process.pid)
                interval = time.monotonic() - sample_start
                if process.poll() is not None or process.pid not in after:
                    raise RuntimeError("Packaged application failed during idle sample")
                common = before.keys() & after.keys()
                cpu = sum(max(0, after[p][0] - before[p][0]) for p in common) / interval * 100
                rss = sum(record[1] for record in after.values())
                pss = sum(record[2] for record in after.values()) if all(record[2] is not None for record in after.values()) else None
                print(f"Extracted release package visible window: {elapsed:.3f} s")
                print(f"Observed process tree: {len(after)} processes")
                print(f"Observed process tree RSS (shared pages may be counted twice): {rss} KiB")
                print(f"Observed process tree PSS: {pss if pss is not None else 'unavailable'} KiB")
                print(f"CPU of surviving observed processes over {interval:.3f} s (one-core percent): {cpu:.2f}%")
                print(f"Release executable: {binary.stat().st_size} bytes")
                print(f"Debian development package: {package.stat().st_size} bytes")
                print("Window mapping only; IPC, rendering acceptance and physical inference are not established by this package test.")
            except BaseException:
                print(os.pread(log.fileno(), 1024 * 1024, 0).decode(errors="replace"), file=sys.stderr)
                raise
            finally:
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
