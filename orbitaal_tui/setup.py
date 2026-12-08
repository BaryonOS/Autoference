"""Structured local discovery, inspection and immutable authorization surfaces."""
from pathlib import Path
import json
import sqlite3

from rich.text import Text
from textual import on, work
from textual.app import ComposeResult
from textual.binding import Binding
from textual.containers import Grid, Horizontal, Vertical, VerticalScroll
from textual.screen import ModalScreen
from textual.widgets import Button, Checkbox, Input, Select, Static
from textual.worker import get_current_worker

from .core import safe_text, safe_lines
from .execution import MODES, Request, Plan, discover_local, engine_modes, named_resume_supported, campaign_resume_supported, parse_minutes

class ConfirmDialog(ModalScreen):
    BINDINGS=[Binding("escape","cancel","Cancel")]
    CSS="""
    ConfirmDialog { align: center middle; background: $background 80%; }
    #confirm-box { width: 88%; max-width: 90; height: 85%; max-height: 34; background: $surface; border: solid $primary; padding: 1; }
    #confirm-title { height: auto; text-style: bold; }
    #confirm-body { height: 1fr; }
    #confirm-actions { height: 3; }
    #confirm-actions Button { width: 1fr; margin-right: 1; }
    """
    def __init__(self,title,body,typed=True):
        super().__init__(); self.heading=title; self.body=body; self.typed=typed

    def compose(self)->ComposeResult:
        with Vertical(id="confirm-box"):
            yield Static(self.heading,id="confirm-title",markup=False)
            with VerticalScroll(id="confirm-body"):
                yield Static(safe_lines(self.body,16000),markup=False)
            if self.typed:
                yield Static("Type AUTHORIZE to confirm this exact request.",markup=False)
                yield Input(placeholder="AUTHORIZE",id="confirm-text")
            with Horizontal(id="confirm-actions"):
                yield Button("Cancel",id="confirm-cancel")
                yield Button("Authorize" if self.typed else "Stop & exit",id="confirm-ok",disabled=self.typed)
    def on_mount(self):
        for b in self.query(Button): b.active_effect_duration=0
        self.query_one("#confirm-cancel",Button).focus()
    @on(Input.Changed,"#confirm-text")
    def check(self,event):
        self.query_one("#confirm-ok",Button).disabled=event.value!="AUTHORIZE"
    @on(Button.Pressed)
    def choose(self,event):
        event.stop()
        if event.button.id=="confirm-cancel": self.dismiss(None)
        elif event.button.id=="confirm-ok":
            if self.typed and self.query_one("#confirm-text",Input).value!="AUTHORIZE": return
            self.dismiss("AUTHORIZE" if self.typed else True)
    def action_cancel(self): self.dismiss(None)

class ResearchSetup(VerticalScroll):
    DEFAULT_CSS="""
    ResearchSetup { height: 1fr; }
    #setup-header { height: auto; text-style: bold; padding: 1 0; }
    #setup-message { height: auto; color: $foreground; padding: 0 0 1 0; }
    .setup-step { height: auto; padding: 0 1 1 1; }
    .setup-hidden { display: none; }
    .setup-heading { height: auto; text-style: bold; margin-top: 1; }
    .setup-field { height: auto; }
    .setup-field Static { height: auto; }
    ResearchSetup Input { width: 100%; }
    ResearchSetup Select { width: 100%; }
    ResearchSetup Button { width: 100%; margin-top: 1; }
    #setup-options-grid { height: auto; grid-size: 2; grid-columns: 1fr 1fr; grid-rows: auto; grid-gutter: 0 2; }
    Screen.narrow #setup-options-grid { grid-size: 1; grid-columns: 1fr; }
    #setup-review-content { height: auto; }
    """
    def __init__(self,**kwargs):
        super().__init__(**kwargs); self.step="model"; self.plan=None; self.discovered=False; self.scanning=False

    def compose(self)->ComposeResult:
        yield Static(id="setup-header",markup=False)
        yield Static(id="setup-message",markup=False)
        with Vertical(id="setup-model",classes="setup-step"):
            yield Static("Local runtime and model",classes="setup-heading",markup=False)
            yield Static("Discovery is read-only. Select a detected item or enter its exact path; no downloads.",markup=False)
            yield Button("Discover installed engines and GGUF models",id="setup-discover")
            yield Static("Detected engine executable",markup=False)
            yield Select([],prompt="Select local engine",id="setup-servers")
            yield Input(placeholder="/path/to/llama-server",id="setup-server")
            yield Static("Detected GGUF model",markup=False)
            yield Select([],prompt="Select local model",id="setup-models")
            yield Input(placeholder="/path/to/model.gguf",id="setup-model-path")
            yield Static(id="setup-discovery-status",markup=False)
            yield Static(id="setup-hardware-summary",markup=False)
            yield Button("Continue to research settings",id="setup-next")
        with Vertical(id="setup-options",classes="setup-step setup-hidden"):
            yield Static("Research protocol and budget",classes="setup-heading",markup=False)
            yield Static("Context and KV precision are explicit. Duration supports minutes, hours or days; the installed engine validates the request.",markup=False)
            with Grid(id="setup-options-grid"):
                with Vertical(classes="setup-field"):
                    yield Static("Research strategy",markup=False)
                    yield Select([(label,mode) for mode,label in MODES]+[("Adaptive research","adaptive")],
                                 allow_blank=False,value="quick",id="setup-mode")
                with Vertical(classes="setup-field"):
                    yield Static("Authorized duration (e.g. 10m, 4h, 2d)",markup=False)
                    yield Input("10m",id="setup-duration")
                with Vertical(classes="setup-field"):
                    yield Static("Context capacity (tokens)",markup=False)
                    yield Input("524288",id="setup-context")
                with Vertical(classes="setup-field"):
                    yield Static("KV precision",markup=False)
                    yield Select([("q8_0","q8_0"),("f16","f16")],allow_blank=False,value="q8_0",id="setup-kv")
                with Vertical(classes="setup-field"):
                    yield Static("Optional absolute stop (HH:MM or ISO offset)",markup=False)
                    yield Input(placeholder="No absolute deadline",id="setup-deadline")
                with Vertical(classes="setup-field"):
                    yield Static("Additional RAM reserve (GiB)",markup=False)
                    yield Input("0",id="setup-reserve")
                with Vertical(classes="setup-field"):
                    yield Static("Optimizer",markup=False)
                    yield Select([("Auto","auto"),("Fallback","fallback")],allow_blank=False,value="auto",id="setup-optimizer")
                with Vertical(classes="setup-field"):
                    yield Static("Research seed",markup=False)
                    yield Input("74123",id="setup-seed")
            yield Checkbox("CPU-only execution",id="setup-cpu")
            yield Static("Local output directory",markup=False)
            yield Input(id="setup-output")
            yield Static("Resume sources (only used in Resume mode; actual compatibility is verified by the engine)",classes="setup-heading",markup=False)
            yield Button("List stored run and campaign candidates",id="setup-sources")
            yield Select([],prompt="Select stored run",id="setup-runs")
            yield Input(placeholder="Run ID (optional)",id="setup-run")
            yield Select([],prompt="Select stored campaign",id="setup-campaigns")
            yield Input(placeholder="Campaign ID (optional)",id="setup-campaign")
            yield Static(id="setup-source-note",markup=False)
            yield Button("Inspect memory admission and protocol (no inference)",id="setup-inspect")
            yield Button("Back to engine and model",id="setup-back")
        with Vertical(id="setup-review",classes="setup-step setup-hidden"):
            yield Static("Static inspection and execution review",classes="setup-heading",markup=False)
            yield Static(id="setup-review-content",markup=False)
            yield Button("Review and explicitly authorize execution",id="setup-authorize",disabled=True)
            yield Button("Edit request and repeat inspection",id="setup-edit")

    def on_mount(self):
        self.query_one("#setup-output",Input).value=str(self.app.records.path.parent)
        if self.app.demo:
            available={m for m,_ in MODES}|{"adaptive"}
            self.populate_discovery([Path("/synthetic/llama-server")],[{"path":"/synthetic/example-model.gguf","bytes":123456789}],[],synthetic=True)
            self.query_one("#setup-server",Input).value="/synthetic/llama-server"
            self.query_one("#setup-model-path",Input).value="/synthetic/example-model.gguf"
        else:
            available=engine_modes()
        self.query_one("#setup-mode",Select).set_options([
            (label if mode in available else label+" (engine unavailable)",mode)
            for mode,label in MODES]+[("Adaptive research" if "adaptive" in available else "Adaptive research (unavailable)","adaptive")])
        self.query_one("#setup-mode",Select).value="quick"
        self.query_one("#setup-source-note",Static).update("Blank source in Resume mode means explicit reuse of all compatible local observations. No compatibility is assumed here.")

    def msg(self,value):
        self.query_one("#setup-message",Static).update(safe_lines(value,2000))

    def show_step(self,step):
        self.step=step
        for name in ("model","options","review"):
            self.query_one("#setup-"+name).set_class(step!=name,"setup-hidden")
        self.query_one("#setup-header",Static).update(
            ("SIMULATED · " if self.app.demo else "This device · ")+"01 Engine & model  /  02 Protocol & budget  /  03 Inspection & authorization\n"+
            {"model":"Engine and model selection","options":"Research configuration","review":"Review the inspected request"}[step])
        self.scroll_home(animate=False)

    def begin(self,route):
        if route=="resume":
            self.query_one("#setup-mode",Select).value="resume"
        if route!="models" and not self.app.demo and self.app.controller.plan is not None:
            plan=self.app.controller.plan
            if route!="resume" or plan.request.mode=="resume":
                self.show_plan(plan,self.app.controller.message); return
        self.plan=None
        if not self.app.demo: self.app.controller.plan=None
        self.msg("Choose local files. No inference has been authorized.")
        self.show_step("model")
        if not self.discovered and not self.scanning: self.start_discovery()

    def start_discovery(self):
        if self.app.demo:
            self.populate_discovery([Path("/synthetic/llama-server")],[{"path":"/synthetic/example-model.gguf","bytes":123456789}],[],synthetic=True)
            return
        if self.app.controller.active:
            self.msg("Discovery is unavailable while an owned research worker is active."); return
        if self.scanning: return
        self.scanning=True
        self.query_one("#setup-discover",Button).disabled=True
        self.query_one("#setup-discovery-status",Static).update("Inspecting local files; no inference is being executed.")
        self.discover()

    @work(thread=True,exclusive=True,group="orbitaal-discovery")
    def discover(self):
        try:
            servers,models,excluded=discover_local()
            hardware_summary="Hardware inventory unavailable"
            try:
                from hardware import snapshot,topology,G
                sample=snapshot();topo=topology()
                avail=sample.get("mem_available")
                hardware_summary=f"This device: {len(topo['cores'])} accessible physical core groups; "+(f"{avail/G:.2f} GiB RAM available; " if isinstance(avail,(int,float)) else "RAM availability not observed; ")+f"{len(sample.get('gpus',[]))} GPU devices. Static inspection follows."
            except (OSError,ValueError,RuntimeError) as exc:hardware_summary="Hardware inventory: "+safe_text(exc)
            if not get_current_worker().is_cancelled:
                self.app.call_from_thread(self.populate_discovery,servers,models,excluded,False,hardware_summary)
        except (OSError,ValueError,RuntimeError) as exc:
            if not get_current_worker().is_cancelled:
                try: self.app.call_from_thread(self.discovery_failed,str(exc))
                except RuntimeError: pass

    def discovery_failed(self,reason):
        self.scanning=False
        self.query_one("#setup-discover",Button).disabled=False
        self.query_one("#setup-discovery-status",Static).update("Discovery incomplete: "+safe_text(reason))

    def populate_discovery(self,servers,models,excluded,synthetic=False,hardware_summary="Hardware inventory not yet observed"):
        self.scanning=False; self.discovered=True
        self.query_one("#setup-discover",Button).disabled=False
        self.query_one("#setup-servers",Select).set_options([(Text(safe_text(str(s),200)),str(s)) for s in servers[:200]])
        self.query_one("#setup-models",Select).set_options([(Text(safe_text(str(x["path"]),200)),str(x["path"])) for x in models[:200]])
        self.query_one("#setup-hardware-summary",Static).update("SIMULATED hardware; no physical probe" if synthetic else safe_text(hardware_summary,500))
        self.query_one("#setup-discovery-status",Static).update(
            ("SIMULATED · " if synthetic else "")+f"Discovered {len(servers)} engines and {len(models)} models; {len(excluded)} exclusions. Showing up to 200 per list. Manual exact paths are supported.")

    @on(Select.Changed)
    def choose(self,event):
        targets={"setup-servers":"setup-server","setup-models":"setup-model-path","setup-runs":"setup-run","setup-campaigns":"setup-campaign"}
        if event.select.id in targets and isinstance(event.value,str):
            self.query_one("#"+targets[event.select.id],Input).value=event.value
            if event.select.id=="setup-runs": self.query_one("#setup-campaign",Input).value=""
            elif event.select.id=="setup-campaigns": self.query_one("#setup-run",Input).value=""

    def sources(self):
        try:
            runs,more=self.app.records.runs()
            campaigns,more_c=self.app.records.campaigns()
            self.query_one("#setup-runs",Select).set_options([(Text(safe_text(str(x["id"])+" · "+str(x["status"]),160)),str(x["id"])) for x in runs if x["status"]!="running"])
            self.query_one("#setup-campaigns",Select).set_options([(Text(safe_text(x["id"],160)),str(x["id"])) for x in campaigns])
            self.query_one("#setup-source-note",Static).update(
                f"Stored candidates: {len(runs)} runs, {len(campaigns)} campaigns. "+("Additional candidates exist; enter an exact ID. " if more or more_c else "")+
                ("Named resume requires the persistent-session engine. " if not self.app.demo and not named_resume_supported() else "")+
                "No compatibility has been established; the engine checks model, runtime, precision and provenance.")
        except (OSError,ValueError,sqlite3.Error) as exc:
            self.msg("Stored sources unavailable: "+safe_text(exc))

    def fields(self):
        def v(key): return self.query_one("#setup-"+key,Input).value
        def s(key): return str(self.query_one("#setup-"+key,Select).value)
        return dict(server=v("server"),model=v("model-path"),output=v("output"),context=v("context"),
                    kv=s("kv"),mode=s("mode"),minutes=v("duration"),deadline=v("deadline"),
                    cpu_only=self.query_one("#setup-cpu",Checkbox).value,
                    extra_reserve_gib=v("reserve"),resume_run=v("run"),resume_campaign=v("campaign"),
                    optimizer=s("optimizer"),seed=v("seed"))

    def start_inspection(self):
        if self.scanning:
            self.msg("Wait for the local discovery scan to finish before inspection."); return
        try:
            f=self.fields()
            if self.app.demo:
                r=Request(Path(f["server"]),Path(f["model"]),Path(f["output"]),int(f["context"]),f["kv"],
                          f["mode"],parse_minutes(f["minutes"]),f["deadline"] or None,"synthetic-reference",
                          f["cpu_only"],float(f["extra_reserve_gib"]),f["resume_run"] or None,f["resume_campaign"] or None,
                          f["optimizer"],int(f["seed"]))
                plan=Plan(r,Path("/synthetic/manifest.json"),None,{"status":"plan_only","version":"synthetic",
                         "server_version":"synthetic runtime","allocation_plan":{"admissible":True},
                         "baseline_allocation_estimate":{"host_bytes":34359738368,"vram_bytes":12884901888},
                         "memory_estimate":{"synthetic":True}})
                self.show_plan(plan,"SIMULATED static inspection; no process was launched.")
            else:
                r=Request.from_fields(**f)
                self.app.controller.inspect(r)
                self.app.open_route("status")
        except (OSError,ValueError,RuntimeError,TypeError) as exc: self.msg(safe_text(exc,1000))

    def show_plan(self,plan,message):
        self.plan=plan
        self.show_step("review"); self.msg(message)
        self.query_one("#setup-authorize",Button).disabled=plan is None or bool(plan.blocker)
        if plan is None:
            body="Inspection evidence is unavailable. Edit the request and retry. No inference authorized."
        else:
            body=plan.request.summary()+"\n\nStatic inspection evidence\n"
            for key in ("status","version","server_version","allocation_plan","baseline_allocation_estimate","memory_estimate","context_warning","preflight_blocker","baseline_blocker","safe_gpu"):
                value=plan.evidence.get(key)
                if value is not None:
                    body+=key.replace("_"," ").title()+": "+safe_text(json.dumps(value,ensure_ascii=False),1200)+"\n"
            body+="\nBlocker: "+(plan.blocker or "None reported by static inspection")
            body+="\nManifest: "+str(plan.manifest)
            body+="\n\nNo model content hash or full resume compatibility is established by this static plan. The engine repeats live safety checks."
        self.query_one("#setup-review-content",Static).update(safe_lines(body,16000))

    def review(self):
        if self.plan is None or self.plan.blocker: return
        plan=self.plan
        title="SIMULATED authorization" if self.app.demo else "Authorize local physical research"
        body=("SIMULATED only; no physical execution.\n\n" if self.app.demo else "This starts local physical inference after the independent engine checks.\n\n")+plan.request.summary()
        self.app.push_screen(ConfirmDialog(title,body),lambda value:self.confirmed(plan,value))

    def confirmed(self,plan,value):
        if value!="AUTHORIZE": return
        if self.app.demo:
            self.app.demo_state="active";self.app.open_route("status");return
        try:
            self.app.controller.authorize(plan,value)
            self.plan=None;self.app.open_route("status")
        except (OSError,ValueError,RuntimeError) as exc: self.msg(safe_text(exc))

    @on(Button.Pressed)
    def handle(self,event):
        action=event.button.id or ""
        if not action.startswith("setup-"): return
        event.stop()
        if action=="setup-discover": self.start_discovery()
        elif action=="setup-next":
            self.show_step("options");self.msg("Review every protocol field before inspection.")
        elif action=="setup-back": self.show_step("model")
        elif action=="setup-sources": self.sources()
        elif action=="setup-inspect": self.start_inspection()
        elif action=="setup-authorize": self.review()
        elif action=="setup-edit":
            self.plan=None
            if not self.app.demo: self.app.controller.plan=None
            self.show_step("options");self.msg("Changes require a new static inspection.")
