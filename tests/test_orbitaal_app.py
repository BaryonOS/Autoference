import importlib.util
from pathlib import Path
import tempfile
import unittest

from orbitaal_tui.demo import populate
from orbitaal_tui.records import Records

HAS_TEXTUAL=importlib.util.find_spec("textual") is not None and importlib.util.find_spec("rich") is not None

@unittest.skipUnless(HAS_TEXTUAL,"Optional Textual application dependency not installed")
class OrbitaalAppTests(unittest.IsolatedAsyncioTestCase):
    async def test_navigation_filter_theme_resize_and_exit(self):
        from textual.widgets import DataTable,Input,Static
        from orbitaal_tui.app import OrbitaalApp,Palette
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/"synthetic.sqlite3"; populate(db); before=db.read_bytes()
            app=OrbitaalApp(Records(db),demo=True)
            async with app.run_test(size=(80,24)) as pilot:
                await pilot.pause()
                self.assertEqual(app.route,"home")
                self.assertTrue(app.query_one("#nav").has_focus)
                await pilot.press("ctrl+p")
                await pilot.pause()
                self.assertIsInstance(app.screen,Palette)
                app.screen.query_one("#palette-query",Input).value="/results"
                await pilot.pause()
                await pilot.press("enter")
                await pilot.pause()
                self.assertEqual(app.route,"results")
                self.assertEqual(app.query_one("#nav").highlighted_option.id,"results")
                self.assertEqual(app.query_one("#records",DataTable).row_count,5)
                app.query_one("#filter",Input).focus()
                app.query_one("#filter",Input).value="incomplete"
                await pilot.press("enter")
                await pilot.pause()
                self.assertEqual(app.query_one("#records",DataTable).row_count,5)
                app.query_one("#records",DataTable).focus()
                await pilot.press("enter")
                await pilot.pause()
                app.open_route("settings")
                await pilot.resize_terminal(160,50)
                await pilot.pause()
                await pilot.click("#theme-cycle")
                await pilot.pause()
                self.assertEqual(app.prefs.theme,"light")
                await pilot.click("#theme-cycle")
                await pilot.pause()
                self.assertEqual(app.prefs.theme,"contrast")
                app.open_route("start")
                await pilot.pause()
                self.assertEqual(app.route,"start")
                app.open_route("status")
                await pilot.pause()
                self.assertFalse(app.query_one("#dashboard").has_class("hidden"))
                await pilot.press("ctrl+q")
            self.assertEqual(db.read_bytes(),before)
