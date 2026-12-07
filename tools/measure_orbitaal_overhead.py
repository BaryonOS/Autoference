"""Synthetic, software-only publisher, transport, memory and terminal measurements."""
import asyncio
import json
from pathlib import Path
import sys
import tempfile
import time
import tracemalloc
from unittest.mock import patch

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from orbitaal_tui.app import OrbitaalApp
from orbitaal_tui.demo import populate
from orbitaal_tui.records import Records
from orbitaal_tui.transport import SnapshotDashboard,read_frame,MAX_HISTORY,MAX_FRAME

def events(dash,count):
    dash.publish("experiment",{"id":1,"phase":"screen","category":"random","config":{"threads":8,"batch":512},"reason":"synthetic"})
    dash.publish("request",{"label":"synthetic","prompt_total":512,"generation_target":64,"generated":0,"state":"generation"})
    for i in range(count):
        dash.publish("request_progress",{"generated":i%65,"stream_tps":20.})
        if i%64==0:dash.publish("note",{"message":"synthetic candidate note"})
    dash.publish("result",{"id":1,"status":"ok","guard_valid":True,"metrics":{"gen":20.,"prefill":200.},"primary":True})

async def measure():
    with tempfile.TemporaryDirectory() as directory:
        root=Path(directory);path=root/"snapshot.json"
        dash=SnapshotDashboard(time.monotonic(),time.monotonic()+3600,path,"synthetic-overhead",{"mode":"synthetic"})
        cpu=time.process_time();events(dash,10000);event_cpu=time.process_time()-cpu
        cpu=time.process_time();wall=time.monotonic()
        with patch("dashboard.observe",return_value={"telemetry":None,"watchdog":None,"prefill":None,"warnings":[]}),patch("orbitaal_tui.transport.cpu_sample",return_value=(100,50)):
            for _ in range(100):
                dash._frame()
                assert read_frame(path,"synthetic-overhead") is not None
        snapshot_cpu=time.process_time()-cpu;snapshot_wall=time.monotonic()-wall
        tracemalloc.start()
        events(dash,100000)
        retained,peak=tracemalloc.get_traced_memory();tracemalloc.stop()
        assert len(dash.history)<=MAX_HISTORY and path.stat().st_size<=MAX_FRAME
        db=root/"synthetic.sqlite3";populate(db)
        app=OrbitaalApp(Records(db),demo=True)
        async with app.run_test(size=(120,40)) as pilot:
            await pilot.pause()
            cpu=time.process_time();wall=time.monotonic();await asyncio.sleep(1)
            idle_cpu=time.process_time()-cpu;idle_wall=time.monotonic()-wall
            app.open_route("status");await pilot.pause()
            cpu=time.process_time();wall=time.monotonic()
            for i in range(40):
                app.demo_state=("active","validation","completed","incomplete")[i%4]
                app.load_dashboard();await pilot.pause(.01)
            active_cpu=time.process_time()-cpu;active_wall=time.monotonic()-wall
            cpu=time.process_time();wall=time.monotonic()
            for _ in range(10):
                for route in ("status","experiments","settings","home"):
                    app.open_route(route);await pilot.pause(.01)
            navigation_cpu=time.process_time()-cpu;navigation_wall=time.monotonic()-wall
        print(json.dumps({"synthetic":True,"physical_inference":False,
             "request_progress_event_count":10000,"publisher_cpu_seconds":event_cpu,
             "snapshot_count":100,"snapshot_write_read_cpu_seconds":snapshot_cpu,"snapshot_write_read_wall_seconds":snapshot_wall,
             "snapshot_bytes":path.stat().st_size,"history_entries":len(dash.history),
             "memory_stress_request_progress_count":100000,"python_traced_retained_bytes":retained,"python_traced_peak_bytes":peak,
             "idle_wall_seconds":idle_wall,"idle_process_cpu_seconds":idle_cpu,
             "active_render_count":40,"active_render_cpu_seconds":active_cpu,"active_render_wall_seconds":active_wall,
             "navigation_count":40,"navigation_process_cpu_seconds":navigation_cpu,"navigation_wall_seconds":navigation_wall},indent=2))

if __name__=="__main__":
    asyncio.run(measure())
