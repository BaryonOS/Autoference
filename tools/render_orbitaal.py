"""Render actual Textual cell screenshots from explicitly synthetic data."""
import asyncio
from pathlib import Path
import sys
import tempfile

ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT))
from orbitaal_tui.app import OrbitaalApp,Palette
from orbitaal_tui.demo import populate
from orbitaal_tui.records import Records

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
                    app.save_screenshot(f"{prefix}-{route}.svg",path=destination)
                app.open_route("experiments")
                app.inspect_record("1")
                await pilot.pause()
                app.save_screenshot(f"{prefix}-experiment-inspector.svg",path=destination)
                app.action_palette()
                await pilot.pause()
                if not isinstance(app.screen,Palette): raise RuntimeError("Palette failed to open")
                app.save_screenshot(f"{prefix}-palette.svg",path=destination)
                await pilot.press("escape")
                await pilot.pause()
                for state in ("validation","completed","incomplete","unsafe","interrupted"):
                    app.demo_state=state
                    app.open_route("status")
                    await pilot.pause()
                    app.save_screenshot(f"{prefix}-{state}.svg",path=destination)
    print("Synthetic headless terminal cell renders:",len(list(destination.glob("*.svg"))))

if __name__=="__main__":
    asyncio.run(capture(Path(sys.argv[1])))
