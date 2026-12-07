"""Render actual Textual cell screenshots from explicitly synthetic data."""
import asyncio
import re
from pathlib import Path
import sys
import tempfile

ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT))
from orbitaal_tui.app import OrbitaalApp,Palette
from orbitaal_tui.demo import populate
from orbitaal_tui.records import Records

def screenshot(app,destination,name):
    # Rich exports remote web-font URLs by default. Keep the actual cell render,
    # but omit those CSS rules so opening an evidence SVG makes no font request.
    svg=app.export_screenshot(title=app.TITLE)
    svg=re.sub(r"@font-face\s*\{[^}]*\}", "", svg)
    (destination/name).write_text(svg,encoding="utf-8")

async def capture(destination):
    destination.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory() as directory:
        db=Path(directory)/"synthetic.sqlite3"; populate(db)
        for width,height in ((80,24),(120,40),(160,50),(240,60)):
            app=OrbitaalApp(Records(db),demo=True)
            prefix=f"{width}x{height}"
            async with app.run_test(size=(width,height)) as pilot:
                await pilot.pause()
                for route in ("home","hardware","status","experiments","results","knowledge","settings","about"):
                    app.open_route(route)
                    await pilot.pause()
                    screenshot(app,destination,f"{prefix}-{route}.svg")
                app.open_route("experiments")
                app.inspect_record("1")
                await pilot.pause()
                screenshot(app,destination,f"{prefix}-experiment-inspector.svg")
                app.action_palette()
                await pilot.pause()
                if not isinstance(app.screen,Palette): raise RuntimeError("Palette failed to open")
                screenshot(app,destination,f"{prefix}-palette.svg")
                await pilot.press("escape")
                await pilot.pause()
                for state in ("validation","completed","incomplete","unsafe","interrupted"):
                    app.demo_state=state
                    app.open_route("status")
                    await pilot.pause()
                    screenshot(app,destination,f"{prefix}-{state}.svg")
    print("Synthetic headless terminal cell renders:",len(list(destination.glob("*.svg"))))

if __name__=="__main__":
    asyncio.run(capture(Path(sys.argv[1])))
