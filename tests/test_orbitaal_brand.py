import tempfile
import importlib.util
import unittest
from pathlib import Path

from orbitaal_tui.core import Preferences
from orbitaal_tui.brand import brand_geometry,frame_grid,orbital_ease,render_brand
from orbitaal_tui.preferences import default_preferences,load_preferences,save_preferences

class TestBrand(unittest.TestCase):
    def test_interface_names_no_image_library(self):
        # The image libraries were removed to clear an advisory; a quiet optional import must not return.
        root=Path(__file__).resolve().parents[1]
        sources="".join(p.read_text(encoding="utf-8") for p in (root/"orbitaal_tui").glob("*.py"))
        requirements=(root/"requirements-orbitaal.txt").read_text(encoding="utf-8").lower()
        for name in ("PIL","textual_image"):
            self.assertNotRegex(sources,rf"\b(import|from)\s+{name}\b")
        for name in ("pillow","textual-image"):
            self.assertNotIn(name,requirements)
        self.assertFalse(list(root.glob("requirements-orbitaal-*.txt")))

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
