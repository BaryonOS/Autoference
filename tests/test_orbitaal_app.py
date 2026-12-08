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
                self.assertEqual(app.query_one("#records",DataTable).row_count,1)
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


    async def test_wizard_reports_events_and_explicit_authorization(self):
        from textual.widgets import Button,DataTable,Input,OptionList,Select
        from orbitaal_tui.app import OrbitaalApp
        from orbitaal_tui.setup import ResearchSetup,ConfirmDialog
        from orbitaal_tui.result_views import report_section
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/"synthetic.sqlite3";populate(db);before=db.read_bytes()
            app=OrbitaalApp(Records(db),demo=True)
            async with app.run_test(size=(160,50)) as pilot:
                await pilot.pause()
                app.open_route("start");await pilot.pause()
                setup=app.query_one(ResearchSetup)
                self.assertEqual(setup.step,"model")
                setup.query_one("#setup-next",Button).focus();await pilot.press("enter");await pilot.pause()
                self.assertEqual(setup.step,"options")
                setup.query_one("#setup-mode",Select).value="long"
                setup.query_one("#setup-duration",Input).value="2d"
                setup.query_one("#setup-kv",Select).value="f16"
                setup.query_one("#setup-inspect",Button).focus();await pilot.press("enter");await pilot.pause()
                self.assertEqual(setup.step,"review")
                self.assertEqual(setup.plan.request.minutes,2880)
                self.assertEqual(setup.plan.request.kv,"f16")
                setup.query_one("#setup-authorize",Button).focus();await pilot.press("enter");await pilot.pause()
                self.assertIsInstance(app.screen,ConfirmDialog)
                self.assertTrue(app.screen.query_one("#confirm-ok",Button).disabled)
                app.screen.query_one("#confirm-text",Input).value="AUTHORIZE";await pilot.pause()
                self.assertFalse(app.screen.query_one("#confirm-ok",Button).disabled)
                await pilot.press("escape");await pilot.pause()
                self.assertEqual(app.route,"start")
                self.assertFalse(app.controller.active)
                setup.review();await pilot.pause()
                app.screen.query_one("#confirm-text",Input).value="AUTHORIZE";await pilot.pause()
                app.screen.query_one("#confirm-ok",Button).focus();await pilot.press("enter");await pilot.pause()
                self.assertEqual(app.route,"status");self.assertFalse(app.controller.active)
                app.open_route("results");await pilot.pause()
                app.inspect_record("synthetic-complete")
                self.assertIsNotNone(app._selected_report)
                for section in ("winners","pareto_observed","pareto_validated","qualification","scheduling","coverage","provenance"):
                    app.query_one("#report-section",Select).value=section;await pilot.pause()
                    text,_=report_section(app._selected_report,section)
                    self.assertIn("SIMULATED",text)
                text,_=report_section(app._selected_report,"qualification")
                self.assertIn("not_run",text);self.assertIn("Qualified: False",text)
                app.open_route("knowledge");await pilot.pause()
                app.query_one("#record-kind",Select).value="campaigns";await pilot.pause()
                self.assertEqual(app.query_one("#records",DataTable).row_count,1)
                app.query_one("#record-kind",Select).value="checkpoints";await pilot.pause()
                self.assertEqual(app.query_one("#records",DataTable).row_count,5)
                app.open_route("events");await pilot.pause()
                self.assertGreater(app.query_one("#event-list",OptionList).option_count,0)
                app.query_one("#event-list",OptionList).focus();await pilot.press("enter");await pilot.pause()
                for size in ((80,24),(120,40),(160,50),(240,60)):
                    await pilot.resize_terminal(*size);await pilot.pause()
                await pilot.press("ctrl+c");await pilot.pause()
                self.assertEqual(app.demo_state,"interrupted")
                await pilot.press("ctrl+q")
            self.assertEqual(db.read_bytes(),before)

    async def test_real_ui_authorizes_and_stops_injected_nonphysical_controller(self):
        from textual.widgets import Button,Input
        from orbitaal_tui.app import OrbitaalApp
        from orbitaal_tui.setup import ResearchSetup,ConfirmDialog
        from orbitaal_tui.execution import Controller,Request,Plan
        class FakeWorker:
            def __init__(self,args):
                self.args=args;self.snapshot=None;self.notes=();self.stop_requested=False
            def update(self):return 130 if self.stop_requested else None
            def cancel(self):
                if self.stop_requested:return False
                self.stop_requested=True;return True
            def close_finished(self):pass
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/"synthetic.sqlite3";populate(db)
            controller=Controller(FakeWorker)
            request=Request(Path("/synthetic/engine"),Path("/synthetic/model"),Path(d),524288,"f16","quick",10)
            controller.plan=Plan(request,Path(d)/"manifest.json",None,{"synthetic":True})
            app=OrbitaalApp(Records(db),controller=controller)
            async with app.run_test(size=(120,40)) as pilot:
                await pilot.pause()
                app.open_route("start");await pilot.pause()
                setup=app.query_one(ResearchSetup);setup.review();await pilot.pause()
                self.assertIsInstance(app.screen,ConfirmDialog)
                self.assertFalse(controller.active)
                app.screen.query_one("#confirm-text",Input).value="AUTHORIZE";await pilot.pause()
                app.screen.query_one("#confirm-ok",Button).focus();await pilot.press("enter");await pilot.pause()
                self.assertTrue(controller.active)
                self.assertIn("f16",controller.worker.args)
                await pilot.press("ctrl+c");await pilot.pause(.7)
                self.assertFalse(controller.active)
                self.assertEqual(controller.exit_code,130)
                await pilot.press("ctrl+q")
