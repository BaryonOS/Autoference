import base64
import hashlib
import io
import re
import struct
import sys
import tempfile
import importlib.util
import unittest
from pathlib import Path

from orbitaal_tui.core import Preferences
from orbitaal_tui import brand
from orbitaal_tui.brand import brand_geometry,frame_grid,orbital_ease,render_brand
from orbitaal_tui.preferences import default_preferences,load_preferences,save_preferences

class TestBrand(unittest.TestCase):
    def test_original_geometry_and_finite_motion(self):
        grid,colors=brand_geometry(40)
        self.assertEqual(len(grid),40)
        self.assertEqual(set(v for row in grid for v in row),set(range(8)))
        self.assertEqual(frame_grid(40,1),grid)
        self.assertNotEqual(frame_grid(40,0),grid)
        self.assertEqual(orbital_ease(0),0)
        self.assertEqual(orbital_ease(1),1)
        if importlib.util.find_spec("rich") is not None:
            self.assertIn("BaryonOS",render_brand(Preferences(ascii_only=True)).plain)
            self.assertIn("Autoference",render_brand(Preferences(theme="contrast")).plain)
            for width in (80,120,160,240):
                available=width-(24 if width<110 else 28)-7
                for progress in (0.,.5,1.):
                    rows=render_brand(Preferences(),width,progress).plain.splitlines()
                    self.assertTrue(all(len(row)<=available for row in rows), (width,rows))
                    self.assertIn("Research","\n".join(rows))

    def test_prepared_raster_is_the_recorded_derivative(self):
        data=brand.ASSETS.joinpath("original-logo-terminal.png").read_bytes()
        self.assertEqual(hashlib.sha256(data).hexdigest(),
                         "457a830263e5e4af445a63e73cd6e174792d93e4d0486b59267c4a29dfc55514")
        self.assertEqual(data[:8]+data[12:16],b"\x89PNG\r\n\x1a\nIHDR")
        self.assertEqual(struct.unpack(">II",data[16:24]),(2231,886))

    def test_prepared_half_blocks_are_the_recorded_colors(self):
        import zlib
        colors=zlib.decompress(brand.ASSETS.joinpath("original-logo-halfblocks.bin").read_bytes())
        self.assertEqual(hashlib.sha256(colors).hexdigest(),
                         "679556536646315c7f6ccb7fe33ee222a93ba5cb264338cc521b6c406a29412f")
        if importlib.util.find_spec("rich") is None:self.skipTest("Optional Rich required")
        from rich.console import Console
        console=Console(width=200,color_system="truecolor")
        for width,expected in ((1,1),(48,48),(80,80),(200,80)):
            segments=list(brand.HalfBlocks().__rich_console__(console,console.options.update(max_width=width)))
            rows="".join(s.text for s in segments).split("\n")
            self.assertEqual(rows,["\u2580"*expected]*9+[""])
            at=6*9*expected*(expected-1)//2
            first,last=segments[0].style,segments[-2].style
            self.assertEqual(bytes(first.color.triplet)+bytes(first.bgcolor.triplet),colors[at:at+6])
            self.assertEqual(bytes(last.color.triplet)+bytes(last.bgcolor.triplet),colors[at+54*expected-6:at+54*expected])
        # The corner is the artwork's own background, both halves.
        self.assertEqual(colors[-6:],bytes((15,16,20))*2)

    def test_only_a_terminal_that_confirms_placeholders_gets_the_raster(self):
        pipe=io.StringIO();color={"COLORTERM":"truecolor"}
        self.assertEqual(brand.prepare_graphic("cells",color,pipe,pipe),(None,"Derived terminal cells"))
        if importlib.util.find_spec("textual") is None or not sys.platform.startswith("linux"):
            self.skipTest("Optional Textual and Linux PTY required")
        def blocks(result):
            # Every refusal is the prepared half-block view, as before the image library was removed.
            widget,status=result
            self.assertEqual(status,"Prepared half blocks, original raster")
            self.assertIsInstance(widget.content,brand.HalfBlocks)
            self.assertEqual(widget.id,"brand-graphic")
        blocks(brand.prepare_graphic("auto",color,pipe,pipe));self.assertEqual(pipe.getvalue(),"")
        import os,pty,select,threading
        ok,feature,attributes=b"\x1b_Gi=31;OK\x1b\\",b"\x1b_Gi=32,%s;OK\x1b\\",b"\x1b[?62;4c"
        def run(reply,environ):
            # The test is the terminal: it answers the query and records what it is sent.
            master,slave=pty.openpty();seen=bytearray();done=threading.Event()
            def terminal():
                answered=False
                while not done.is_set() or select.select([master],[],[],0)[0]:
                    if select.select([master],[],[],.02)[0]:seen.extend(os.read(master,65536))
                    if not answered and seen.endswith(b"\x1b[c"):answered=True;os.write(master,reply)
            thread=threading.Thread(target=terminal);thread.start()
            try:
                with open(slave,"w",closefd=False) as stream:
                    return brand.prepare_graphic("auto",environ,stream,stream),seen
            finally:
                done.set();thread.join();os.close(master);os.close(slave)
        named=dict(color,TERM="xterm-kitty");confirmed=ok+feature%b"U=1,e=T"+attributes
        # A real terminal that would confirm is still not asked without 24-bit color or through a multiplexer.
        for environ in ({"TERM":"xterm-kitty"},dict(named,COLORTERM="256"),dict(named,TMUX="1"),dict(named,STY="1")):
            result,seen=run(confirmed,environ);blocks(result);self.assertEqual(seen,b"",environ)
        for reply,environ in ((attributes,named),(ok+attributes,color),(ok+attributes,dict(color,KITTY_WINDOW_ID="1")),
                              (ok+feature%b"e=T"+attributes,named),(b"",named)):
            result,seen=run(reply,environ);blocks(result);self.assertEqual(seen.decode(),brand.QUERY,reply)
        for reply,environ in ((confirmed,color),(ok+attributes,named)):
            (widget,status),seen=run(reply,environ)
            self.assertIn("Kitty",status)
            self.assertTrue(seen.decode().startswith(brand.QUERY))
            sent=seen.decode()[len(brand.QUERY):]
            commands=re.findall(r"\x1b_G([^;\x1b]*)(?:;([^\x1b]*))?\x1b\\",sent)
            self.assertEqual("".join(f"\x1b_G{k};{d}\x1b\\" if d else f"\x1b_G{k}\x1b\\" for k,d in commands),sent)
            image=int(re.fullmatch(r"f=100,i=(\d+),q=2,m=1",commands[0][0])[1])
            self.assertTrue(0<image<1<<24)
            self.assertEqual([k for k,_ in commands[1:-2]],["q=2,m=1"]*(len(commands)-3))
            self.assertEqual(commands[-2][0],"q=2,m=0")
            self.assertTrue(all(len(d)==4096 for _,d in commands[:-2]) and 0<len(commands[-2][1])<=4096)
            self.assertEqual(base64.b64decode("".join(d for _,d in commands[:-1])),
                             brand.ASSETS.joinpath("original-logo-terminal.png").read_bytes())
            self.assertEqual(commands[-1],(f"a=p,U=1,i={image},c=45,r=9,q=2",""))
            text=widget.content
            rows=text.plain.split("\n")
            self.assertEqual(len(rows),9)
            for number,row in enumerate(rows):
                self.assertEqual(row,"".join("\U0010eeee"+chr(brand.DIACRITICS[number])+chr(brand.DIACRITICS[c])
                                             for c in range(45)))
            self.assertEqual(text.style,f"rgb({image>>16},{image>>8&255},{image&255})")
            stream=io.StringIO();brand.release_graphic(stream,image)
            self.assertEqual(stream.getvalue(),f"\x1b_Ga=d,d=I,i={image},q=2\x1b\\")
            stream.close();brand.release_graphic(stream,image)

    def test_local_preferences(self):
        with tempfile.TemporaryDirectory() as d:
            path=Path(d)/"config"/"orbitaal.json"
            self.assertEqual(load_preferences(path),default_preferences())
            prefs=Preferences(theme="light",compact=True,neutral=True,motion="reduced",ascii_only=True)
            save_preferences(path,prefs)
            self.assertEqual(load_preferences(path),prefs)
            self.assertEqual(path.stat().st_mode&0o777,0o600)
            path.write_text('{"schema":1,"motion":"unknown"}')
            self.assertEqual(load_preferences(path),default_preferences())
