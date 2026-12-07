#!/usr/bin/env python3
"""Measure presentation CPU cost with synthetic events, not inference."""
import io
import json
import pathlib
import sys
import time
from unittest import mock

sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
import dashboard as ui

class Terminal(io.StringIO):
    def isatty(self): return True

def publication(mode,n=100000):
    d=ui.Dashboard('text',time.monotonic(),stream=io.StringIO()) if mode=='enabled' else None
    if d: d.publish('request',{'state':'generating','prompt_total':512,'generation_target':64})
    with mock.patch.object(ui,'ACTIVE',d):
        start=time.thread_time(); wall=time.perf_counter()
        for i in range(n):
            if ui.enabled(): ui.emit('request_progress',generated=i%65,ttft=.1,stream_tps=10.)
        return {'mode':mode,'iterations':n,'publisher_thread_cpu_seconds':time.thread_time()-start,
                'elapsed_seconds':time.perf_counter()-wall}

def rendering(mode):
    sink=Terminal() if mode=='rich' else io.StringIO()
    with mock.patch.object(ui.sys,'stdout',Terminal()):
        d=ui.start(mode,time.monotonic(),stream=sink)
    start=time.perf_counter()
    try:
        # Representative low-rate progress events; wait for multiple render frames.
        ui.phase('exploration',detail='Synthetic software fixture')
        ui.emit('request',state='generating',prompt_total=512,generation_target=64,generated=0)
        for i in range(7):
            ui.emit('request_progress',generated=i+1,ttft=.1,stream_tps=10.)
            time.sleep(.5)
        ui.emit('session_end',status='completed')
    finally: ui.stop(d)
    if d.render_failure or d.thread.is_alive() or d.render_cpu_seconds is None or d.frames<2:
        raise RuntimeError('Synthetic renderer failed: '+str(d.render_failure))
    return {'requested_mode':mode,'actual_mode':d.mode,'elapsed_seconds':time.perf_counter()-start,
            'renderer_cpu_seconds':d.render_cpu_seconds,'frames':d.frames,
            'renderer_cpu_seconds_per_frame':d.render_cpu_seconds/d.frames,
            'presentation_errors':d.presentation_errors}

if __name__=='__main__':
    off=publication('disabled'); on=publication('enabled')
    results=[rendering('text')]
    try: import rich
    except ImportError: pass
    else: results.append(rendering('rich'))
    print(json.dumps({'scope':'Synthetic publication/rendering CPU cost; no model, physical inference or speed claim',
        'publication':[off,on],
        'incremental_publisher_cpu_microseconds_per_event':(on['publisher_thread_cpu_seconds']-off['publisher_thread_cpu_seconds'])*1e6/on['iterations'],
        'rendering':results},indent=2))
