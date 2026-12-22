"""Actual POSIX pseudo-terminal lifecycle; synthetic mode only."""
import fcntl
import importlib.util
import os
from pathlib import Path
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time
import unittest

ROOT=Path(__file__).resolve().parents[1]
HAS_TEXTUAL=importlib.util.find_spec("textual") is not None

@unittest.skipUnless(HAS_TEXTUAL and sys.platform.startswith("linux"),"Optional Textual and Linux PTY required")
class TerminalLifecycleTests(unittest.TestCase):
    def test_real_pty_resize_quit_and_restore(self):
        self.lifecycle("cells","xterm-256color")

    def test_default_mode_sends_no_terminal_graphics(self):
        # No terminal graphics protocol is implemented, whatever the terminal says it is.
        self.lifecycle("auto","xterm-kitty")

    def lifecycle(self,graphics,term):
        with tempfile.TemporaryDirectory() as directory:
            master,slave=pty.openpty();proc=None;transcript=bytearray()
            try:
                fcntl.ioctl(slave,termios.TIOCSWINSZ,struct.pack("HHHH",24,80,0,0))
                before=termios.tcgetattr(slave)
                env=dict(os.environ,TERM=term,COLORTERM="truecolor",HOME=directory,PYTHONUNBUFFERED="1")
                proc=subprocess.Popen([sys.executable,"-m","orbitaal_tui","--demo","--graphics",graphics,"--motion","off"],
                                      cwd=ROOT,stdin=slave,stdout=slave,stderr=slave,env=env,start_new_session=True)
                def receive(seconds,condition):
                    until=time.monotonic()+seconds
                    while time.monotonic()<until and not condition():
                        if select.select([master],[],[],.05)[0]:
                            try:transcript.extend(os.read(master,65536))
                            except OSError:break
                            if len(transcript)>4*1024*1024:raise AssertionError("Unexpected terminal output volume")
                        if proc.poll() is not None and not select.select([master],[],[],0)[0]:break
                receive(12,lambda:b"Autoference" in transcript and b"WORKSPACE" in transcript)
                self.assertIn(b"Autoference",transcript)
                self.assertIn(b"\x1b[?1049h",transcript)
                fcntl.ioctl(slave,termios.TIOCSWINSZ,struct.pack("HHHH",40,120,0,0))
                proc.send_signal(signal.SIGWINCH)
                receive(.5,lambda:False)
                os.write(master,b"\x11")  # Ctrl+Q, owned demo app only.
                receive(12,lambda:proc.poll() is not None and b"\x1b[?1049l" in transcript)
                self.assertEqual(proc.wait(timeout=3),0,bytes(transcript[-1000:]))
                self.assertIn(b"\x1b[?1049l",transcript)
                self.assertEqual(termios.tcgetattr(slave),before)
                # Kitty graphics command, Sixel image (with or without parameters), Kitty placeholder.
                self.assertIsNone(re.search(rb"\x1b_G|\x1bP[0-9;]*q|"+"\U0010eeee".encode(),bytes(transcript)))
            finally:
                if proc is not None and proc.poll() is None:
                    proc.terminate()
                    try:proc.wait(timeout=3)
                    except subprocess.TimeoutExpired:proc.kill();proc.wait(timeout=3)
                os.close(master);os.close(slave)
