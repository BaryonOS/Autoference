"""Synthetic software-only presentation overhead; never run inference."""
import asyncio
import json
from pathlib import Path
import sys
import tempfile
import time

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from orbitaal_tui.app import OrbitaalApp
from orbitaal_tui.core import Event,Projection
from orbitaal_tui.demo import populate
from orbitaal_tui.records import Records

async def measure():
    p=Projection()
    start=time.process_time()
    for i in range(10000):
        p.apply(Event("synthetic",i,"event",{"message":"synthetic event","value":i},True))
    event_cpu=time.process_time()-start
    with tempfile.TemporaryDirectory() as directory:
        db=Path(directory)/"synthetic.sqlite3"; populate(db)
        app=OrbitaalApp(Records(db),demo=True)
        async with app.run_test(size=(120,40)) as pilot:
            await pilot.pause()
            cpu0=time.process_time(); wall0=time.monotonic()
            await asyncio.sleep(1)
            idle_cpu=time.process_time()-cpu0; idle_wall=time.monotonic()-wall0
            cpu0=time.process_time(); wall0=time.monotonic()
            for _ in range(10):
                for route in ("status","experiments","settings","home"):
                    app.open_route(route)
                    await pilot.pause(0.01)
            render_cpu=time.process_time()-cpu0; render_wall=time.monotonic()-wall0
    print(json.dumps({"synthetic":True,"physical_inference":False,"event_count":10000,
                      "event_cpu_seconds":event_cpu,"idle_wall_seconds":idle_wall,"idle_process_cpu_seconds":idle_cpu,
                      "navigation_count":40,"navigation_wall_seconds":render_wall,"navigation_process_cpu_seconds":render_cpu},indent=2))

if __name__=="__main__":
    asyncio.run(measure())
