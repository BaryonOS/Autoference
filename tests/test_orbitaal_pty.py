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

    def test_kitty_terminal_receives_raster_placeholders_and_release(self):
        transcript=self.lifecycle("auto","xterm-256color",b"\x1b_Gi=31;OK\x1b\\\x1b_Gi=32,e=T,U=1;OK\x1b\\\x1b[?62;4c")
        image=int(re.search(rb"\x1b_Gf=100,i=(\d+),q=2,m=1;",transcript)[1])
        self.assertIn(b"\x1b_Ga=p,U=1,i=%d,c=45,r=9,q=2\x1b\\"%image,transcript)
        color=b"38;2;%d;%d;%d"%(image>>16,image>>8&255,image&255)
        placeholder="\U0010eeee\u0305\u0305".encode()
        # The foreground color that names the image reaches the terminal unchanged.
        self.assertRegex(transcript,rb"\x1b\[[0-9;]*"+color+rb"[0-9;]*m"+re.escape(placeholder))
        self.assertLess(transcript.index(b"\x1b_Gf=100"),transcript.index(b"\x1b[?1049h"))
        self.assertTrue(transcript.rstrip().endswith(b"\x1b_Ga=d,d=I,i=%d,q=2\x1b\\"%image),transcript[-200:])

    def test_terminal_without_graphics_shows_the_prepared_half_blocks(self):
        transcript=self.lifecycle("auto","xterm-kitty",b"\x1b[?62;4c")
        self.assertNotIn(b"\x1b_Gf=100",transcript)
        self.assertNotIn("\U0010eeee".encode(),transcript)
        # The artwork background as upper and lower half of one cell, in 24-bit color.
        self.assertRegex(transcript,rb"\x1b\[[0-9;]*38;2;15;16;20;48;2;15;16;20m\xe2\x96\x80")
        self.assertGreater(transcript.count(b"\xe2\x96\x80"),48*9-1)

    def lifecycle(self,graphics,term,reply=None):
        with tempfile.TemporaryDirectory() as directory:
            master,slave=pty.openpty();proc=None;transcript=bytearray();answered=[]
            try:
                fcntl.ioctl(slave,termios.TIOCSWINSZ,struct.pack("HHHH",24,80,0,0))
                before=termios.tcgetattr(slave)
                env={k:v for k,v in os.environ.items() if k not in ("TMUX","STY","NO_COLOR")}
                env.update(TERM=term,COLORTERM="truecolor",HOME=directory,PYTHONUNBUFFERED="1")
                proc=subprocess.Popen([sys.executable,"-m","orbitaal_tui","--demo","--graphics",graphics,"--motion","off"],
                                      cwd=ROOT,stdin=slave,stdout=slave,stderr=slave,env=env,start_new_session=True)
                def receive(seconds,condition):
                    until=time.monotonic()+seconds
                    while time.monotonic()<until and not condition():
                        if select.select([master],[],[],.05)[0]:
                            try:transcript.extend(os.read(master,65536))
                            except OSError:break
                            if len(transcript)>8*1024*1024:raise AssertionError("Unexpected terminal output volume")
                            # This harness is the terminal: it answers the graphics query once.
                            if reply and not answered and b"\x1b[c" in transcript:answered.append(os.write(master,reply))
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
                receive(.3,lambda:False)
                return bytes(transcript)
            finally:
                if proc is not None and proc.poll() is None:
                    proc.terminate()
                    try:proc.wait(timeout=3)
                    except subprocess.TimeoutExpired:proc.kill();proc.wait(timeout=3)
                os.close(master);os.close(slave)
