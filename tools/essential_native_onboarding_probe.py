"""Isolated Linux native WebView onboarding and accessibility probe.

Run only on a disposable software-test desktop (Xvfb and private D-Bus session).
One owned loopback fixture. No model load, inference, service scan, research data or actual user profile.
Requires python3-pyatspi, xdotool, xprop and a window manager in the test environment.
Optional failure screenshot: set U02_DIAGNOSTIC_IMAGE and install scrot.
"""
import contextlib
import hashlib
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
import pathlib
import signal
import sqlite3
import struct
import subprocess
import sys
import tempfile
import threading
import time

import pyatspi

if __package__:
    from .essential_split_fixture import split_fixture_part
else:
    from essential_split_fixture import split_fixture_part


TITLE = "Autoference Essential"
NEEDS = (
    ("Main use", 3, "coding"),
    ("Preferred AI language", 2, "nl"),
    ("Speed or quality", 2, "balanced"),
    ("Required input", 1, "text"),
    ("Model storage budget", 2, "15"),
    ("Device responsiveness", 1, "high"),
)


def command(*args, env=None, timeout=10):
    try:
        return subprocess.check_output(args, env=env, text=True, timeout=timeout,
                                       stderr=subprocess.DEVNULL).strip()
    except (subprocess.SubprocessError, OSError, UnicodeError):
        if args[:2] == ("xdotool", "type"):
            raise RuntimeError("Could not enter fixture text") from None
        raise


def wait_for(label, predicate, timeout=15):
    until = time.monotonic() + timeout
    while time.monotonic() < until:
        try:
            result = predicate()
            if result:
                return result
        except (RuntimeError, LookupError, subprocess.CalledProcessError):
            # Focus and accessibility nodes can disappear during dialog transitions. Retry until the original deadline.
            pass
        time.sleep(0.12)
    diagnostic()
    raise AssertionError("Timed out: " + label)


def nodes(root):
    pending = [root]
    for _ in range(1000):
        if not pending:
            return
        obj = pending.pop()
        if obj is None:
            continue
        try:
            if obj.getState().contains(pyatspi.STATE_DEFUNCT):
                continue
            children = [obj.getChildAtIndex(i) for i in range(obj.childCount)]
        except Exception:
            continue
        yield obj
        pending.extend(reversed(children))
    raise AssertionError("Accessibility tree exceeded fixture bound")


def root():
    desktop = pyatspi.Registry.getDesktop(0)
    for i in range(desktop.childCount):
        app = desktop.getChildAtIndex(i)
        if app and "autoference" in (app.name or "").lower():
            return app
    return None


def role(obj):
    return obj.getRoleName().lower()


def has_state(obj, state):
    return obj.getState().contains(state)


def content(obj):
    # WebKit may expose text in a paragraph's Text interface or in its name.
    parts = [obj.name or ""]
    try:
        interface = obj.queryText()
        count = min(interface.characterCount, 2000)
        parts.append(interface.getText(0, count))
    except NotImplementedError:
        pass
    return tuple(" ".join(part.split()) for part in parts if part)


def diagnostic():
    owned = root()
    if owned is None:
        print("Fixture accessibility root unavailable", flush=True)
        return
    # Even generated picker text can contain a local path.
    for i, obj in enumerate(nodes(owned)):
        if i >= 140:
            break
        try:
            kind = role(obj)
            if kind in {"heading", "push button", "button", "combo box", "link", "paragraph", "text", "static", "status bar", "list item", "label"}:
                print("AT-SPI", kind, "focused:", bool(has_state(obj, pyatspi.STATE_FOCUSED)), flush=True)
        except Exception:
            print("AT-SPI node unavailable", flush=True)


def find(name, roles=None, *, focused_exact=False):
    app = root()
    if app is None:
        return None
    for obj in nodes(app):
        try:
            if roles is None:
                if focused_exact:
                    if name in content(obj) and has_state(obj, pyatspi.STATE_FOCUSED):
                        return obj
                elif any(name in part for part in content(obj)):
                    return obj
            elif role(obj) in roles:
                names = content(obj)
                # WebKitGTK exposes HTML selects as "label selected-value".
                if name in names or (role(obj) in {"combo box", "list box"} and
                                     any(part.startswith(name + " ") for part in names)):
                    return obj
        except Exception:
            continue
    return None


def visible_text(name):
    return wait_for(name, lambda: find(name))


def file_status(label, status):
    def matches(value):
        return status in value.split(" · ")

    def observed():
        app = root()
        if app is None:
            return False
        # WebKit can report a stale parent after a details panel opens.
        # Walk the list's own children rather than the flattened tree.
        for group in nodes(app):
            if role(group) != "description list":
                continue
            previous_label = False
            for index in range(group.childCount):
                child = group.getChildAtIndex(index)
                kind = role(child) if child is not None else None
                if kind == "description term":
                    parts = content(child)
                    if any(part.startswith(label + " ") and matches(part[len(label) + 1:]) for part in parts):
                        return True
                    previous_label = label in parts
                else:
                    if previous_label and kind == "description value" and any(matches(p) for p in content(child)):
                        return True
                    previous_label = False
        return False

    wait_for(label + " / " + status, observed)


def key(*keys):
    command("xdotool", "key", "--clearmodifiers", *keys)


def focused(name, roles=None):
    if roles is None:
        return find(name, focused_exact=True) is not None
    obj = find(name, roles)
    return obj is not None and has_state(obj, pyatspi.STATE_FOCUSED)


def tab_to(name, roles=None):
    for _ in range(45):
        if focused(name, roles):
            return
        key("Tab")
        time.sleep(0.09)
    diagnostic()
    raise AssertionError("Keyboard focus did not reach: " + name)


def activate(name):
    tab_to(name, {"push button", "button"})
    key("Return")


def row_focused():
    app = root()
    return app is not None and any(
        role(obj) == "table cell" and has_state(obj, pyatspi.STATE_FOCUSED) for obj in nodes(app))


def select(name, index):
    combo = {"combo box", "list box"}
    tab_to(name, combo)
    # A list that opens below the pointer would select the row there.
    command("xdotool", "mousemove", "0", "0")
    # WebKit's native HTML select uses the actual keyboard, not injected DOM/IPC.
    # The page process opens the list, so keys sent before it is open are lost.
    key("space")
    wait_for(name + " list open", row_focused)
    key("Home", *(["Down"] * index), "Return")
    wait_for(name + " list closed", lambda: not row_focused() and focused(name, combo))


def close_owned(process, window):
    # Request a normal window-manager close (WM_DELETE_WINDOW), rather
    # than xdotool windowclose, which destroys the X window directly.
    # Retain the strict normal-exit assertion; never count kill/terminate
    # fallback or a vanished window as a successful application shutdown.
    assert process.poll() is None, "Application exited before close request"
    command("xdotool", "windowactivate", "--sync", window)
    assert command("xdotool", "getactivewindow") == window, "Owned window is not active"
    key("Alt+F4")
    process.wait(timeout=15)
    assert process.returncode == 0, f"Application did not close normally: {process.returncode}"


def window_activation_ready():
    try:
        supported = command("xprop", "-root", "_NET_SUPPORTED", timeout=2)
    except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
        return False
    return "_NET_ACTIVE_WINDOW" in supported.replace(",", " ").split()


def owned_window(process):
    deadline = time.monotonic() + 35
    diagnostic_seen = False
    timed_out = False
    while True:
        code = process.poll()
        if code is not None:
            raise AssertionError(f"Essential exited before window selection (exit {code})")
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            if timed_out:
                raise AssertionError("Essential still running, owned X11 window search timed out")
            if diagnostic_seen:
                raise AssertionError("Essential still running, X11 reported errors during window search")
            raise AssertionError("Essential still running without a visible owned window")
        try:
            result = subprocess.run(
                ["xdotool", "search", "--all", "--onlyvisible", "--pid", str(process.pid),
                 "--name", "^" + TITLE + "$"],
                capture_output=True, text=True, timeout=min(3, remaining),
            )
        except subprocess.TimeoutExpired:
            timed_out = True
            time.sleep(min(0.12, max(0, deadline - time.monotonic())))
            continue
        if result.returncode == 0:
            windows = result.stdout.splitlines()
            assert len(windows) == 1 and windows[0].isdecimal(), "Expected a single owned test window"
            return windows[0]
        # X11 can report transient errors while windows are being remapped.
        if result.returncode != 1 or result.stdout:
            raise AssertionError(f"X11 window search failed (exit {result.returncode})")
        diagnostic_seen |= bool(result.stderr)
        time.sleep(min(0.12, max(0, deadline - time.monotonic())))


@contextlib.contextmanager
def app(binary, env):
    log = tempfile.TemporaryFile()
    proc = subprocess.Popen([str(binary)], env=env, stdout=log,
                            stderr=subprocess.STDOUT, start_new_session=True)
    try:
        win = owned_window(proc)
        command("xdotool", "windowactivate", "--sync", win)
        wait_for("Autoference accessibility root", root, timeout=35)
        yield proc, win
    except BaseException:
        for line in os.pread(log.fileno(), 1024 * 1024, 0).decode(errors="replace").splitlines():
            if line.startswith(("essential-runtime-ipc:", "essential-knowledge-ipc:", "essential-hardware-ipc:")):
                print("Owned startup marker:", line.partition(":")[0], flush=True)
        # Capture only the one disposable test application's window.
        if (proc.poll() is None and "win" in locals()
                and os.environ.get("U02_DIAGNOSTIC_IMAGE")):
            with contextlib.suppress(OSError, subprocess.TimeoutExpired):
                subprocess.run(["scrot", "--window", win,
                                os.environ["U02_DIAGNOSTIC_IMAGE"]],
                               check=False, timeout=10)
        raise
    finally:
        if proc.poll() is None:
            os.killpg(proc.pid, signal.SIGTERM)
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                os.killpg(proc.pid, signal.SIGKILL)
                proc.wait(timeout=5)
        log.close()


def learning_fixture(root_dir, data):
    """Two disposable sessions without measurements, only the older one matches."""
    root = pathlib.Path(__file__).resolve().parents[1]
    sys.path[:0] = [str(root), str(root / "tests")]
    try:
        from research_campaign import measurement_identity
        from test_research_campaigns import manifest
    finally:
        del sys.path[:2]
    db = root_dir / "home/ai/autotuner-results/experiments.sqlite3"
    db.parent.mkdir(parents=True)
    shard = hashlib.sha256(data).hexdigest()
    model = hashlib.sha256(shard.encode("ascii")).hexdigest()
    with contextlib.closing(sqlite3.connect(db)) as conn, conn:
        conn.executescript("""PRAGMA user_version=1;
            CREATE TABLE runs(id TEXT PRIMARY KEY,signature TEXT,status TEXT,metadata TEXT,ended REAL);
            CREATE TABLE experiments(id INTEGER PRIMARY KEY,run_id TEXT,signature TEXT,
                phase TEXT,category TEXT,status TEXT,config_key TEXT,config TEXT,data TEXT);""")
        for ended, digest in enumerate((model, "e" * 64), 1):
            entry = manifest(str(ended) * 64)
            entry.update(session_id=f"fixture-{ended}", mode="adaptive", model={"sha256": digest},
                         search_space={"gpu_layers": [0], "threads": [1, 2]}, numeric_bounds={})
            entry["measurement_identity"] = measurement_identity(entry)
            conn.execute("INSERT INTO runs VALUES(?,?,'completed',?,?)",
                         (entry["session_id"], entry["signature"], json.dumps(entry), ended))
    return db


def probe_local_selection(root_dir, process):
    def text(value):
        return struct.pack("<Q", len(value)) + value

    def active_dialog(title):
        def active():
            win = command("xdotool", "getactivewindow")
            if command("xdotool", "getwindowpid", win) != str(process.pid):
                return False
            actual = command("xdotool", "getwindowname", win)
            if title in ("Local copy saved", "Local copy verified") and actual in (
                    "Check model storage", "Copy not confirmed"):
                raise AssertionError(actual)
            return actual == title
        wait_for(title, active)

    folder = root_dir / "custom"
    folder.mkdir()
    (folder / "direct.gguf").write_bytes(b"synthetic entry")
    (folder / "nested").mkdir()
    (folder / "nested" / "ignored.gguf").write_bytes(b"ignored")
    executable = folder / "llama-server"
    executable.write_bytes(b"synthetic runtime hint")
    executable.chmod(0o600)
    for button, title, path, result in (
        ("Check model folder", "Check a model folder", folder, "GGUF entries at inspection · 1 · Some entries were skipped."),
        ("Check runtime file", "Check a runtime file", executable, "Filename match · llama.cpp · No execute bit was set."),
    ):
        activate(button)
        active_dialog(title)
        command("xdotool", "type", "--clearmodifiers", "--delay", "8", str(path))
        if path == executable:
            key("Tab")
        key("Tab", "Tab", "Tab", "Return")  # The first one passes the button that opens the file window.
        active_dialog(TITLE)
        visible_text(result)
        wait_for("Focus returned to location inspection", lambda: focused(button, {"push button", "button"}))
    for digest, message in ((hashlib.sha256(executable.read_bytes()).hexdigest(), "The source remains unverified."),
                            ("0" * 64, "SHA-256 mismatch. Check the runtime file")):
        key("Return")
        active_dialog("Check a runtime file")
        command("xdotool", "type", "--clearmodifiers", "--delay", "8", str(executable))
        key("alt+s")
        command("xdotool", "type", "--clearmodifiers", "--delay", "4", digest)
        key("Tab", "Tab", "Return")
        active_dialog(TITLE)
        visible_text(message)
        wait_for("Runtime file focus", lambda: focused("Check runtime file", {"push button", "button"}))
    assert not find("The source remains unverified.")
    key("Return")
    active_dialog("Check a runtime file")
    command("xdotool", "type", "--clearmodifiers", "--delay", "8", str(executable))
    key("Return")
    visible_text("Inspection cancelled.")
    assert not find("Filename match · llama.cpp")
    print("Native WebView: selected folder, runtime metadata, checksum match, mismatch and default refusal passed.", flush=True)

    data = struct.pack("<4sIQQ", b"GGUF", 3, 1, 6)
    data += text(b"general.architecture") + struct.pack("<I", 8) + text(b"llama")
    for field, value in ((b"context_length", 9000), (b"block_count", 1), (b"embedding_length", 128),
                         (b"attention.head_count", 4), (b"attention.head_count_kv", 1)):
        data += text(b"llama." + field) + struct.pack("<II", 4, value)
    data += text(b"sample") + struct.pack("<IQIQ", 1, 32, 2, 0)
    data += bytes(-len(data) % 32 + 18)
    selected = root_dir / "synthetic.gguf"
    selected.write_bytes(data)
    def enter_checksum(value):
        if value:
            key("alt+s")
            command("xdotool", "type", "--clearmodifiers", "--delay", "4", value)

    def enter_path(checksum=None):
        active_dialog("Choose a local GGUF file")
        command("xdotool", "type", "--clearmodifiers", "--delay", "8", str(selected))
        enter_checksum(checksum)
        key("Return")
        active_dialog("Confirm model inspection")

    def restored():
        wait_for("Focus returned to model selection",
                 lambda: focused("Choose GGUF file", {"push button", "button"}))

    activate("Choose GGUF file")
    enter_path()
    buttons = {"push button", "button"}
    wait_for("Explicit private copy action", lambda: find("Keep a copy…", buttons))
    key("Tab", "Return")
    visible_text("File structure checked and SHA-256 computed.")
    file_status("Files checked", "1")
    file_status("Estimated Q8_0 KV cache at the reference minimum (bytes)", "557,056")
    file_status("Estimated peak RAM for CPU inference (bytes)", "5,369,333,401")
    visible_text("Flash Attention, batch 256 and microbatch 64")
    visible_text("RAM for CPU inference at inspection")
    visible_text("Memory and I/O pressure at inspection")
    wait_for("Closed pressure comparison", lambda: any(find(text) for text in (
        "Pressure exceeded the CPU limits.", "Both readings were within the CPU limits.",
        "Could not verify both pressure readings.")))
    wait_for("Closed memory comparison", lambda: any(find(text) for text in (
        "Too little RAM after the safety reserve.", "Process limits remain unverified.",
        "The estimated peak exceeds the CPU budget of 91%",
        "Could not check available RAM.")))
    visible_text("The cache estimate excludes model weights and working memory.")
    visible_text("The declared context meets the reference minimum.")
    visible_text("Runtime capacity and quality remain unverified.")
    visible_text("9,000")
    assert selected.read_bytes() == data
    restored()
    key("Return")
    enter_path(hashlib.sha256(data).hexdigest())
    key("Tab", "Return")
    visible_text("Each SHA-256 matches the value you entered.")
    restored()
    key("Return")
    enter_path("0" * 64)
    key("Tab", "Return")
    visible_text("SHA-256 mismatch.")
    assert not find("Files checked")
    assert not find("RAM for CPU inference at inspection")
    restored()
    key("Return")
    active_dialog("Choose a local GGUF file")
    key("Escape")
    visible_text("Inspection cancelled.")
    assert not find("9,000")
    restored()
    key("Return")
    enter_path()
    key("Return")  # The default native response must decline the content read.
    active_dialog(TITLE)
    visible_text("Inspection cancelled.")
    restored()
    # Below the usual 8,192 a model is still measurable at the smallest size.
    selected.write_bytes(data.replace(struct.pack("<II", 4, 9000), struct.pack("<II", 4, 8000)))
    key("Return")
    enter_path()
    key("Tab", "Return")
    visible_text("8,000")
    visible_text("meets the reference minimum")
    restored()
    selected.write_bytes(data.replace(struct.pack("<II", 4, 9000), struct.pack("<II", 4, 4000)))
    key("Return")
    enter_path()
    key("Tab", "Return")
    visible_text("The declared context is too short for the reference run.")
    visible_text("4,000")
    assert not find("RAM for CPU inference at inspection")
    assert not find("meets the reference minimum")
    assert not find("Estimated Q8_0 KV cache")
    restored()
    selected.write_bytes(b"invalid model")
    key("Return")
    enter_path()
    key("Tab", "Return")
    visible_text("Could not verify the file structure.")
    restored()
    print("Native WebView: selected synthetic GGUF, confirmed inspection and cancelled reselection.", flush=True)

    second = root_dir / "second.gguf"
    selected.write_bytes(split_fixture_part(0))
    second.write_bytes(split_fixture_part(1))
    total = selected.stat().st_size + second.stat().st_size

    def enter_pair(first, last, checksums=(None, None)):
        key("Return")
        active_dialog("Choose a local GGUF file")
        command("xdotool", "type", "--clearmodifiers", "--delay", "8", str(first))
        enter_checksum(checksums[0])
        key("alt+a")
        active_dialog("Choose GGUF part 2")
        command("xdotool", "type", "--clearmodifiers", "--delay", "8", str(last))
        enter_checksum(checksums[1])
        key("Return")
        if bool(checksums[0]) != bool(checksums[1]):
            active_dialog("Choose GGUF part 2")
            return
        if first == last:
            active_dialog(TITLE)
            return
        active_dialog("Confirm model inspection")
        visible_text(f"Files selected · 2 ({total} bytes total)")

    enter_pair(selected, second)
    key("Tab", "Return")
    file_status("Files checked", "2")
    file_status("Total size in bytes", str(total))
    assert not find("Estimated Q8_0 KV cache")
    visible_text("The declared context meets the reference minimum.")
    restored()
    hashes = tuple(hashlib.sha256(path.read_bytes()).hexdigest() for path in (selected, second))
    library = root_dir / "XDG_DATA_HOME" / "org.baryonos.autoference.models" / "local-models-v1"
    assert not library.exists(), "Inspection must never provision a private copy"

    def choose_copy(checksums):
        enter_pair(selected, second, checksums)
        key("Tab", "Tab", "Return")
        active_dialog("Confirm local copy")

    choose_copy(hashes)
    key("Return")
    visible_text("Inspection cancelled.")
    restored()
    assert not library.exists(), "Default refusal wrote a private copy"
    choose_copy(hashes[::-1])
    key("Tab", "Return")
    visible_text("SHA-256 mismatch.")
    restored()
    assert not library.exists(), "Mismatched selection wrote a private copy"
    for title in ("Local copy saved", "Local copy verified"):
        choose_copy(hashes)
        key("Tab", "Return")
        active_dialog(title)
        key("Return")
        file_status("Files checked", "2")
        restored()
        published, = (library / "model-quarantine-v1").glob("installed-*")
        assert sorted(path.name for path in published.iterdir()) == [
            "model-00001-of-00002.gguf", "model-00002-of-00002.gguf"]
        for i, original in enumerate((selected, second)):
            part = published / f"model-{i+1:05d}-of-00002.gguf"
            assert part.read_bytes() == original.read_bytes() == split_fixture_part(i)
            assert not part.samefile(original)
    print("Native WebView: explicit local model copy, mismatch, refusal and reuse passed.", flush=True)

    enter_pair(selected, second, hashes)
    key("Tab", "Return")
    file_status("Files checked", "2")
    visible_text("Each SHA-256 matches the value you entered.")
    restored()
    enter_pair(selected, second, hashes[::-1])
    key("Tab", "Return")
    visible_text("SHA-256 mismatch.")
    assert not find("Files checked")
    restored()
    enter_pair(selected, second, (hashes[0], None))
    visible_text("Enter exactly 64 hexadecimal characters")
    assert not find("Files checked")
    command("xdotool", "type", "--clearmodifiers", "--delay", "4", hashes[1])
    key("Return")
    active_dialog("Confirm model inspection")
    visible_text(f"Files selected · 2 ({total} bytes total)")
    key("Tab", "Return")
    file_status("Files checked", "2")
    visible_text("Each SHA-256 matches the value you entered.")
    restored()
    enter_pair(selected, second, (None, hashes[1]))
    visible_text("Leave this blank. The first part has no checksum.")
    key("Escape")
    visible_text("Inspection cancelled.")
    restored()
    enter_pair(selected, second)
    key("Return")
    visible_text("Inspection cancelled.")
    assert not find("Files checked")
    restored()
    enter_pair(selected, selected)
    visible_text("Check the GGUF parts.")
    restored()
    enter_pair(second, selected)
    key("Tab", "Return")
    visible_text("Check the GGUF parts.")
    restored()
    key("Return")
    enter_path()
    key("Tab", "Return")
    visible_text("Check the GGUF parts.")
    restored()
    print("Native WebView: ordered GGUF pair, refusal, duplicate, reversed order and missing part passed.", flush=True)

    # Remove only the two disposable external inputs. The picker must
    # reconstruct the ordered set from the application-owned copy alone.
    selected.unlink()
    second.unlink()
    for approved in (False, True):
        activate("Choose GGUF file")
        active_dialog("Choose a local GGUF file")
        key("alt+c")
        active_dialog("Saved copies")
        if not approved:
            key("Return")
            visible_text("Inspection cancelled.")
        else:
            key("Tab", "Return")
            active_dialog("Confirm model inspection")
            visible_text(f"Files selected · 2 ({total} bytes total)")
            assert not find("Keep a copy…", buttons)
            key("Tab", "Return")
            file_status("Files checked", "2")
        restored()
        assert not selected.exists() and not second.exists()
    print("Native WebView: saved model refusal and verification without original paths passed.", flush=True)

    # Seed a separate synthetic one-part copy in the disposable store.
    selected.write_bytes(data)
    store = library / "model-quarantine-v1"
    digest = hashlib.sha256(data).hexdigest()
    plan = hashlib.sha256(
        b"autoference:local-copy:v1\0" + struct.pack(">4Q", 0, 0, 1, len(b"model.gguf"))
        + b"model.gguf" + struct.pack(">2Q", len(data), 64) + digest.encode("ascii")
    ).hexdigest()
    partial = store / f"{plan}.{digest}.stage"
    partial.touch(mode=0o600, exist_ok=False)
    partial.write_bytes(data[:4] + b"bad")
    journal = store / "model-stage.sqlite3"
    assert journal.is_file()
    with contextlib.closing(sqlite3.connect(journal)) as conn, conn:
        conn.execute("INSERT INTO model_stage VALUES(?,?,?,1,0,4,?)",
                     (plan, digest, len(data), hashlib.sha256(data[:4]).hexdigest()))
    for decision, outcome in [(("Return",), "Repair cancelled"), (("Tab", "Return"), "Local copy saved")]:
        activate("Choose GGUF file")
        enter_path()
        key("Tab", "Tab", "Return")
        active_dialog("Confirm local copy")
        key("Tab", "Return")
        active_dialog("Repair interrupted copy")
        visible_text("Part 1 of the private copy has 4 verified bytes. Discard and recopy the next 3 bytes?")
        key(*decision)
        active_dialog(outcome)
        key("Return")
        restored()
        assert selected.read_bytes() == data
        if outcome == "Repair cancelled":
            assert partial.read_bytes() == data[:4] + b"bad"
    assert not partial.exists()
    assert (store / f"installed-{plan}" / "model.gguf").read_bytes() == data
    print("Native WebView: private tail refusal and separately approved repair passed.", flush=True)

    requests = []
    class Fixture(BaseHTTPRequestHandler):
        timeout = 3

        def do_GET(self):
            requests.append((self.path == "/v1/models", self.headers.get("Authorization") is None,
                             self.headers.get("Cookie") is None))
            payload = b'{"object":"list","data":[{"object":"model","id":"owned-fixture-model"}]}'
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)

        def log_message(self, *_):
            pass

    with HTTPServer(("127.0.0.1", 0), Fixture) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            button = "Check one local service"
            address = f"127.0.0.1:{server.server_port}"
            for value, keys, result in [
                (address, ("Return",), "Service check cancelled."),
                (address + "/path", ("Tab", "Tab", "Return"), "Enter 127.0.0.1"),
                (address, ("Tab", "Tab", "Return"), "owned-fixture-model"),
            ]:
                activate(button)
                active_dialog(button)
                command("xdotool", "type", "--clearmodifiers", "--delay", "8", value)
                key(*keys)
                active_dialog(TITLE)
                visible_text(result)
                wait_for("Focus returned to selected service", lambda: focused(button, {"push button", "button"}))
                if result != "owned-fixture-model":
                    assert not requests
            visible_text("Where models run is unknown.")
            assert requests == [(True, True, True)]
        finally:
            server.shutdown()
            thread.join(timeout=3)
    print("Native WebView: one approved metadata request to the owned loopback fixture passed.", flush=True)

    selected.write_bytes(data)
    db = learning_fixture(root_dir, data)
    # The database is new since the last check, and without one there is nothing to train.
    activate("Local knowledge")
    visible_text("No Autoference research database was found on this computer")
    activate("Check device")
    button = "Check GGUF and train predictor"
    visible_text(button)
    for keys, expected in [
        (("Return",), "Inspection cancelled."),
        (("Tab", "Return"), "The selected model differs from the latest completed session."),
        (("Tab", "Return"), "The selected model matches the session."),
    ]:
        before = db.read_bytes()
        activate(button)
        enter_path()
        wait_for("Historical model confirmation", lambda: find("Check and train", buttons))
        assert not find("Keep a copy…", buttons), "Training cannot authorize a private copy"
        key(*keys)
        active_dialog(TITLE)
        visible_text(expected)
        wait_for("Focus returned to model check", lambda: focused(button, {"push button", "button"}))
        assert db.read_bytes() == before and selected.read_bytes() == data
        if expected.startswith("The selected model differs"):
            assert not find("Eligible recorded measurements")
            with contextlib.closing(sqlite3.connect(db)) as conn, conn:
                conn.execute("DELETE FROM runs WHERE id='fixture-2'")
    visible_text("Too few distinct eligible configurations")
    file_status("Eligible recorded measurements", "0")
    activate("Local AI")
    print("Native WebView: cancelled, mismatched and matching historical model checks passed.", flush=True)


def read_needs(path):
    if not path.is_file():
        return None
    try:
        with sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=0.25) as db:
            return db.execute(
                "SELECT task, language, priority, modality, storage, responsiveness "
                "FROM needs WHERE singleton=1"
            ).fetchone()
    except sqlite3.Error:
        return None


def main():
    binary = pathlib.Path(sys.argv[1]).resolve(strict=True)
    assert os.environ.get("DISPLAY") and os.environ.get("DBUS_SESSION_BUS_ADDRESS")
    # Openbox starts asynchronously and must manage the display before launch.
    wait_for("window manager activation support", window_activation_ready, timeout=10)
    with tempfile.TemporaryDirectory(prefix="essential-native-u02-") as directory:
        root_dir = pathlib.Path(directory)
        env = dict(os.environ, HOME=str(root_dir / "home"), PATH="/usr/bin:/bin",
                   NO_AT_BRIDGE="0", GTK_MODULES="atk-bridge",
                   AUTOFERENCE_STARTUP_PROBE="1")
        pathlib.Path(env["HOME"]).mkdir()
        hip = root_dir / "hip"
        (hip / "lib").mkdir(parents=True)
        (hip / "lib/libamdhip64.so").write_bytes(b"synthetic file observation only")
        env["HIP_PATH"] = str(hip)
        for name in ("libtpu.so", "libQnnHtp.so", "libonnxruntime.so.1", "libggml-vulkan.so"):
            (hip / name).write_bytes(b"synthetic file observation only")
        env["PATH"] += os.pathsep + str(hip)
        for key_name in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"):
            value = root_dir / key_name
            value.mkdir(mode=0o700)
            env[key_name] = str(value)
        # Fresh application-owned configuration only; never use real user data.
        prefs = pathlib.Path(env["XDG_CONFIG_HOME"]) / "org.baryonos.autoference" / "preferences-v1.sqlite3"
        expected = tuple(item[2] for item in NEEDS)
        with app(binary, env) as (proc, window):
            visible_text("No saved preferences yet.")
            assert not prefs.exists(), "Initial rendering wrote AI preferences"
            tab_to("Skip to content", {"link"})
            key("Return")
            activate("Choose or update your preferences")
            wait_for("Preferences heading focused", lambda: focused("Your needs", {"heading"}))
            for label, index, _ in NEEDS:
                select(label, index)
            assert not prefs.exists(), "Editing choices wrote native preferences"
            activate("Save preferences")
            visible_text("Preferences saved on this device.")
            wait_for("Native SQLite preferences", lambda: read_needs(prefs) == expected)
            print("Native WebView: accessible keyboard form, explicit save and exact SQLite choices passed.", flush=True)
            activate("Next: review device")
            wait_for("Device heading focused", lambda: focused("Device", {"heading"}))
            visible_text("Detected CPU instructions")
            visible_text("Linux reports these groups")
            visible_text("Linux accelerator interfaces")
            visible_text("These kernel reports")
            visible_text("AMD KFD (ROCm)")
            visible_text("This app checks read and write permissions")
            activate("Next: view local AI options")
            wait_for("Local AI heading focused", lambda: focused("Local AI", {"heading"}))
            visible_text("Looking for these programs and libraries contacts no running program")
            technical = "Technical details: compute platforms"
            tab_to(next(part for part in content(visible_text(technical)) if technical in part))
            key("Return")
            file_status("ROCm / HIP (AMD) · HIP runtime library", "File found")
            file_status("Google TPU / XLA (libtpu)", "File found")
            file_status("Vulkan Compute", "GGML — File found")
            file_status("ONNX Runtime", "File found")
            file_status("Qualcomm QNN HTP", "File found")
            # The number after the label depends on what the test computer has.
            rest = "Not found or not checked (many computers do not have all of these):"
            tab_to(next(part for part in content(visible_text(rest)) if rest in part))
            key("Return")
            file_status("Apple Metal", "Not inspected on this operating system")
            for label in ("CUDA ABI", "OpenCL", "Intel oneAPI / SYCL", "DirectML", "WebGPU"):
                visible_text(label)
            visible_text("GPU execution is not enabled")
            probe_local_selection(root_dir, proc)
            # Only "Nederlands" starts with an n, so its place in the list does not matter.
            tab_to("App language", {"combo box", "list box"})
            # The page process opens the list, so keys sent before it is open are lost.
            key("space")
            wait_for("App language list open", lambda: focused("English", {"table cell"}))
            key("n")
            wait_for("Nederlands selected", lambda: focused("Nederlands", {"table cell"}))
            key("Return")
            visible_text("Apptaal op dit apparaat opgeslagen.")
            visible_text("maakt geen verbinding met actieve programma's")
            file_status("ROCm / HIP (AMD) · HIP-runtimebibliotheek", "Bestand gevonden")
            file_status("Google TPU / XLA (libtpu)", "Bestand gevonden")
            file_status("Qualcomm QNN HTP", "Bestand gevonden")
            visible_text("GPU-uitvoering is uitgeschakeld")
            print("Native WebView: synthetic compute files and execution boundary passed.", flush=True)
            close_owned(proc, window)
        with app(binary, env) as (proc, window):
            visible_text("Opgeslagen voorkeuren geladen.")
            visible_text("Apptaal op dit apparaat opgeslagen.")
            visible_text("Waarom Autoference bestaat")
            assert read_needs(prefs) == expected
            activate("Bekijk apparaatinformatie")
            wait_for("Dutch device heading focused", lambda: focused("Apparaat", {"heading"}))
            visible_text("Gedetecteerde CPU-instructies")
            visible_text("NUMA-knooppunten")
            visible_text("De app controleert lees- en schrijfrechten")
            visible_text("Linux-interfaces voor versnellers")
            print("Native WebView: Dutch interface and native preferences survived normal process restart.", flush=True)
            close_owned(proc, window)
    print("Software-only Linux WebView accessibility and persistence probe passed.")


if __name__ == "__main__":
    main()
