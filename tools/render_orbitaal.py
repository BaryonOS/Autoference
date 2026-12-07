"""Render actual Textual terminal cells with exclusively synthetic fixtures."""
import asyncio
import re
from pathlib import Path
import sys
import tempfile

ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT))
from textual.widgets import Input,Select
from orbitaal_tui.app import OrbitaalApp,Palette
from orbitaal_tui.core import Preferences
from orbitaal_tui.setup import ResearchSetup,ConfirmDialog
from orbitaal_tui.demo import populate
from orbitaal_tui.records import Records

def screenshot(app,destination,name):
    svg=app.export_screenshot(title=app.TITLE)
    # Omit remote web-font references; keep the actual Textual cell render.
    svg=re.sub(r"@font-face\s*\{[^}]*\}", "", svg)
    (destination/name).write_text(svg,encoding="utf-8")

async def capture(destination):
    destination.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory() as directory:
        db=Path(directory)/"synthetic.sqlite3";populate(db)
        for width,height in ((80,24),(120,40),(160,50),(240,60)):
            prefix=f"{width}x{height}"
            app=OrbitaalApp(Records(db),Preferences(motion="full"),demo=True)
            async with app.run_test(size=(width,height)) as pilot:
                await pilot.pause(.1)
                screenshot(app,destination,f"{prefix}-startup.svg")
                await pilot.pause(1.5)
                screenshot(app,destination,f"{prefix}-home.svg")
                app.open_route("models");await pilot.pause()
                screenshot(app,destination,f"{prefix}-models.svg")
                setup=app.query_one(ResearchSetup);setup.show_step("options")
                setup.query_one("#setup-mode",Select).value="long"
                setup.query_one("#setup-duration",Input).value="2d"
                await pilot.pause()
                screenshot(app,destination,f"{prefix}-configuration.svg")
                setup.start_inspection();await pilot.pause()
                screenshot(app,destination,f"{prefix}-inspection.svg")
                setup.review();await pilot.pause()
                if not isinstance(app.screen,ConfirmDialog):raise RuntimeError("Authorization dialog did not open")
                screenshot(app,destination,f"{prefix}-authorization.svg")
                await pilot.press("escape");await pilot.pause()
                for route in ("hardware","status","experiments","results","knowledge","events","settings","about"):
                    app.open_route(route);await pilot.pause()
                    screenshot(app,destination,f"{prefix}-{route}.svg")
                app.open_route("experiments");app.inspect_record("1");await pilot.pause()
                screenshot(app,destination,f"{prefix}-experiment-inspector.svg")
                app.open_route("results");app.inspect_record("synthetic-complete");await pilot.pause()
                if app._selected_report is None:raise RuntimeError("Synthetic report not inspected")
                screenshot(app,destination,f"{prefix}-result-summary.svg")
                for section in ("winners","pareto_observed","qualification","scheduling"):
                    app.query_one("#report-section",Select).value=section;await pilot.pause()
                    screenshot(app,destination,f"{prefix}-result-{section}.svg")
                app.action_palette();await pilot.pause()
                if not isinstance(app.screen,Palette):raise RuntimeError("Palette failed to open")
                screenshot(app,destination,f"{prefix}-palette.svg")
                await pilot.press("escape");await pilot.pause()
                for state in ("validation","completed","incomplete","unsafe","interrupted"):
                    app.demo_state=state;app.open_route("status");await pilot.pause()
                    screenshot(app,destination,f"{prefix}-{state}.svg")
    print("Synthetic headless terminal cell renders:",len(list(destination.glob("*.svg"))))

if __name__=="__main__":
    asyncio.run(capture(Path(sys.argv[1])))
