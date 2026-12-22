import base64
import hashlib
import io
import re
import struct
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

    def test_only_a_direct_kitty_terminal_gets_the_raster(self):
        class Terminal(io.StringIO):
            tty=True
            def isatty(self):return self.tty
        kitty={"TERM":"xterm-kitty"}
        refused=[("cells",kitty,Terminal()),("auto",{"TERM":"xterm-256color"},Terminal()),
                 ("auto",dict(kitty,TMUX="1"),Terminal()),("auto",dict(kitty,STY="1"),Terminal())]
        pipe=Terminal();pipe.tty=False;refused.append(("auto",kitty,pipe))
        for mode,environ,stream in refused:
            self.assertEqual(brand.prepare_graphic(mode,environ,stream),(None,"Derived terminal cells"))
            self.assertEqual(stream.getvalue(),"")
        if importlib.util.find_spec("textual") is None:self.skipTest("Optional Textual required")
        for environ in (kitty,{"KITTY_WINDOW_ID":"1"},{"TERM_PROGRAM":"ghostty"}):
            stream=Terminal()
            widget,status=brand.prepare_graphic("auto",environ,stream)
            self.assertIn("Kitty",status)
            commands=re.findall(r"\x1b_G([^;\x1b]*)(?:;([^\x1b]*))?\x1b\\",stream.getvalue())
            self.assertEqual("".join(f"\x1b_G{k};{d}\x1b\\" if d else f"\x1b_G{k}\x1b\\" for k,d in commands),
                             stream.getvalue())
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
            stream.seek(0);stream.truncate()
            brand.release_graphic(stream,image)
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
