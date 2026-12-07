"""CLI subprocess entry point; no alternate engine or safety policy."""
import argparse
import os
from pathlib import Path
import signal
import sys
import threading

import autotune
import dashboard

def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--snapshot",type=Path,required=True)
    parser.add_argument("--session",required=True)
    parser.add_argument("engine_args",nargs=argparse.REMAINDER)
    args=parser.parse_args(argv)
    engine=args.engine_args
    if engine and engine[0]=="--": engine=engine[1:]
    if not engine or engine[0] not in {"plan-only","quick","adaptive","initial","extended","long","custom","resume"}:
        parser.error("Explicit inspection or research mode required")
    # Use the actual engine parser and entry point. The mode recorded by the
    # dashboard is distinct from text/rich/off; incompatible timing is not reused.
    sys.argv=["autotune.py",*engine,"--dashboard","text"]
    parsed=autotune.parse()
    if parsed.list_models: parser.error("Use model discovery, not this worker")
    dashboard.configure_orbitaal(args.snapshot,args.session,{
        "engine_version":autotune.VERSION,"mode":parsed.mode,
        "server":str(parsed.server),"model":str(parsed.model),
        "context":parsed.context,"kv":parsed.kv_cache,"minutes":parsed.minutes,
        "deadline":parsed.deadline,
    })
    signal.signal(signal.SIGINT,autotune.handle)
    signal.signal(signal.SIGTERM,autotune.handle)
    finished=threading.Event()
    def control():
        # One EOF means stop or parent loss. Never send a group signal, never
        # address a process other than this owned worker. The existing engine
        # handles interruption and the independent watchdog retains authority.
        try:
            while sys.stdin.buffer.read(1): pass
        except OSError: pass
        if finished.is_set(): return
        autotune.INTERRUPTED=True
        active=dashboard.ACTIVE
        # Reporting must finish. During protected cleanup the engine's ignored
        # SIGINT still leaves the interruption flag set for the scheduler.
        if active is not None and active.state.get("phase")=="report": return
        os.kill(os.getpid(),signal.SIGINT)
    watcher=threading.Thread(target=control,name="orbitaal-control",daemon=True)
    try:
        watcher.start()
        return autotune.main()
    except KeyboardInterrupt:
        return 130
    except (OSError,ValueError,RuntimeError) as exc:
        print("STOP: "+dashboard.clean(exc),file=sys.stderr,flush=True)
        return 2
    finally:
        finished.set()

if __name__=="__main__":
    raise SystemExit(main())
