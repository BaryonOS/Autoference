"""Optional Textual application: read-only local browsing and synthetic replay.

No research subprocess, guard, engine configuration, or write-capable store is
owned by this slice. Unsupported execution commands report that fact.
"""
from dataclasses import replace
from datetime import datetime
import json
from pathlib import Path
import sqlite3

from rich.text import Text
from textual import on
from textual.app import App, ComposeResult
from textual.binding import Binding
from textual.containers import Grid, Horizontal, Vertical, VerticalScroll
from textual.screen import ModalScreen
from textual.theme import Theme
from textual.widgets import Button, DataTable, Footer, Input, OptionList, Static
from textual.widgets.option_list import Option

from .core import Preferences, TOKENS, safe_text, safe_lines, status_label, budget_fraction
from .records import PAGE_SIZE, DETAIL_LIMIT
from .demo import replay

ROUTES=(
    ("home","Main menu","/home",True),
    ("start","Start research","/start",False),
    ("resume","Resume research","/resume",False),
    ("status","Research dashboard","/status",True),
    ("experiments","Experiment explorer","/experiments",True),
    ("results","Research results","/results",True),
    ("hardware","Hardware & capabilities","/hardware",True),
    ("models","Model selection","/models",False),
    ("knowledge","Local research knowledge","/knowledge",True),
    ("methodology","Research methodology","/methodology",True),
    ("settings","Settings","/settings",True),
    ("documentation","Documentation","/help",True),
    ("about","About Autoference","/about",True),
    ("stop","Stop research","/stop",False),
    ("exit","Exit","/exit",True),
)
ROUTE_MAP={item[0]:item for item in ROUTES}
NAV_LABELS={"home":"Main menu","start":"Start [n/a]","resume":"Resume [n/a]","status":"Dashboard",
            "experiments":"Experiments","results":"Results","hardware":"Hardware","models":"Models [n/a]",
            "knowledge":"Local knowledge","methodology":"Methodology","settings":"Settings",
            "documentation":"Documentation","about":"About Autoference","stop":"Stop [n/a]","exit":"Exit"}
RECORD_ROUTES={"experiments","results","knowledge"}
PHASES=("discovery","hardware","capabilities","metadata","hashing","planning","isolation","reference","exploration","final","report")
UNAVAILABLE={
    "start":"Guarded interactive execution is not connected in this review slice. Use the existing Autoference CLI; no process has started.",
    "resume":"Resume must use the engine's compatibility and provenance checks. This browser does not authorize or start a resumed session.",
    "models":"Model discovery and structured selection are not connected in this slice. The existing CLI remains the discovery authority.",
    "stop":"This read-only application owns no research process and cannot signal one. Use the existing research process's controlled cancellation route.",
}
ROOT=Path(__file__).resolve().parents[1]

def time_label(value):
    if value is None: return "Not recorded"
    try: return datetime.fromtimestamp(value).astimezone().strftime("%Y-%m-%d %H:%M:%S")
    except (ValueError,TypeError,OverflowError,OSError): return "Invalid timestamp"

def item(value):
    if value is None: return "Not observed"
    if isinstance(value,(dict,list)):
        return safe_text(json.dumps(value,ensure_ascii=False),500)
    return safe_text(value,500)

def key_values(rows):
    return "\n".join(f"{key}: {item(value)}" for key,value in rows)

def duration(seconds):
    if type(seconds) not in (int,float) or seconds<0: return "Not observed"
    try:
        hours,remainder=divmod(int(seconds),3600)
        minutes,secs=divmod(remainder,60)
        return f"{hours:02}:{minutes:02}:{secs:02}"
    except (ValueError,OverflowError): return "Not observed"

class Palette(ModalScreen):
    BINDINGS=[Binding("escape","dismiss_palette","Close")]
    CSS="""
    Palette { align: center middle; background: $background 80%; }
    #palette-shell { width: 70%; max-width: 90; height: 75%; background: $surface;
                     border: solid $primary; padding: 1; }
    #palette-list { height: 1fr; border: solid $secondary; }
    #palette-heading { height: 1; text-style: bold; color: $foreground; }
    """
    def compose(self)->ComposeResult:
        with Vertical(id="palette-shell"):
            yield Static("Command palette · search or enter a slash command",id="palette-heading",markup=False)
            yield Input(placeholder="/status  /results  /help",id="palette-query")
            yield OptionList(id="palette-list")
    def on_mount(self):
        self.refresh_options("")
        self.query_one("#palette-query",Input).focus()
    def refresh_options(self,query):
        q=query.strip().casefold()
        self.matches=[r for r in ROUTES if q in (" ".join(r[:3])).casefold()]
        options=self.query_one("#palette-list",OptionList)
        options.clear_options()
        options.add_options([Option(Text(f"{r[2]}   {r[1]}"+("" if r[3] else " [unavailable]")),id=r[0]) for r in self.matches])
        if self.matches: options.highlighted=0
    @on(Input.Changed,"#palette-query")
    def filter_options(self,event): self.refresh_options(event.value)
    @on(Input.Submitted,"#palette-query")
    def submit(self,event):
        q=event.value.strip().casefold()
        exact=next((r for r in self.matches if q in {r[0],r[2]}),None)
        if exact: self.dismiss(exact[0])
        elif len(self.matches)==1: self.dismiss(self.matches[0][0])
        elif self.matches: self.query_one("#palette-list",OptionList).focus()
    @on(OptionList.OptionSelected,"#palette-list")
    def select_command(self,event): self.dismiss(event.option.id)
    def action_dismiss_palette(self): self.dismiss(None)

class OrbitaalApp(App):
    TITLE="BaryonOS · Autoference"
    ENABLE_COMMAND_PALETTE=False
    BINDINGS=[
        Binding("ctrl+p","palette","Commands"),
        Binding("ctrl+shift+p","palette","Commands",show=False),
        Binding("f1","help","Help"),
        Binding("ctrl+q","quit","Exit"),
    ]
    CSS="""
    Screen { background: $background; color: $foreground; }
    #brand { height: 3; background: $panel; padding: 0 1; color: $foreground; }
    #workspace { height: 1fr; }
    #navigation { width: 28; height: 1fr; background: $panel; padding: 0 1; }
    #nav-title { height: 2; text-style: bold; }
    #nav { height: 1fr; background: $surface; border: solid $secondary; }
    #nav:focus { border: solid $border; }
    #body { width: 1fr; padding: 0 1; height: 1fr; }
    #route-title { height: 2; text-style: bold; color: $foreground; }
    #text-view { height: 1fr; background: $surface; border: solid $secondary; padding: 1; }
    #record-view { height: 1fr; }
    #record-controls { height: 3; }
    #filter { width: 1fr; }
    #previous, #next, #sort { min-width: 6; width: auto; margin-left: 1; }
    #page-info { height: 1; color: $foreground; }
    #record-row { height: 1fr; }
    #records { width: 2fr; height: 1fr; border: solid $secondary; }
    #records:focus { border: solid $primary; }
    #inspector { width: 1fr; height: 1fr; border: solid $secondary; background: $surface; padding: 0 1; }
    #inspector:focus { border: solid $primary; }
    #settings-view { height: 1fr; padding: 1; background: $surface; border: solid $secondary; }
    #settings-view Button { width: 100%; margin-bottom: 1; }
    #dashboard { height: 1fr; }
    #dashboard-grid { height: auto; max-width: 190; grid-size: 3; grid-columns: 1fr 1fr 1fr; grid-rows: auto; grid-gutter: 1; }
    .instrument { height: auto; min-height: 3; background: $surface; border: solid $secondary; padding: 0 1; }
    #notice { height: 1; background: $panel; color: $foreground; padding: 0 1; }
    .hidden { display: none; }
    Screen.narrow #navigation { width: 24; padding: 0; }
    Screen.narrow #record-row { layout: vertical; }
    Screen.narrow #records { width: 100%; height: 1fr; }
    Screen.narrow #inspector { width: 100%; height: 1fr; }
    Screen.standard #dashboard-grid { grid-size: 2; grid-columns: 1fr 1fr; }
    Screen.narrow #dashboard-grid { grid-size: 1; grid-columns: 1fr; }
    Screen.compact #route-title { height: 1; }
    Screen.compact #nav-title { height: 1; }
    Screen.compact #dashboard-grid { grid-gutter: 0 1; }
    """
    def __init__(self,records,prefs=None,*,demo=False,demo_state="active"):
        super().__init__()
        self.records=records
        self.prefs=prefs or Preferences()
        self.demo=demo
        self.demo_state=demo_state
        self.route="home"
        self.offset=0
        self.newest=True
        self.more=False
        self._filter=""
        self._record_kind="experiments"

    def compose(self)->ComposeResult:
        yield Static(id="brand",markup=False)
        with Horizontal(id="workspace"):
            with Vertical(id="navigation"):
                yield Static("WORKSPACE",id="nav-title",markup=False)
                yield OptionList(*[Option(Text("  "+NAV_LABELS[r[0]]),id=r[0]) for r in ROUTES],id="nav",compact=True)
            with Vertical(id="body"):
                yield Static(id="route-title",markup=False)
                with VerticalScroll(id="text-view"):
                    yield Static(id="text-content",markup=False)
                with Vertical(id="record-view",classes="hidden"):
                    with Horizontal(id="record-controls"):
                        yield Input(placeholder="Filter records",id="filter")
                        yield Button("Prev",id="previous")
                        yield Button("Next",id="next")
                        yield Button("Sort",id="sort")
                    yield Static(id="page-info",markup=False)
                    with Horizontal(id="record-row"):
                        yield DataTable(id="records",cursor_type="row",zebra_stripes=True)
                        with VerticalScroll(id="inspector"):
                            yield Static("Select a record to inspect.",id="detail",markup=False)
                with VerticalScroll(id="dashboard",classes="hidden"):
                    with Grid(id="dashboard-grid"):
                        for panel in ("overview","experiment","telemetry","pipeline","performance","strategy","events"):
                            yield Static(id=panel,classes="instrument",markup=False)
                with VerticalScroll(id="settings-view",classes="hidden"):
                    yield Static(id="settings-summary",markup=False)
                    yield Button("Cycle theme: dark / light / contrast",id="theme-cycle")
                    yield Button("Toggle compact density",id="density")
                    yield Button("Toggle neutral surfaces (calm)",id="neutral")
                    yield Button("Toggle ASCII symbols",id="ascii")
                    yield Button("Reset presentation preferences",id="reset-settings")
        yield Static(id="notice",markup=False)
        yield Footer()

    def on_mount(self):
        # Textual's default active effect suppresses successive key/click input.
        # This static slice intentionally disables it rather than delaying tests.
        self.animation_level="none"
        for button in self.query(Button):
            button.active_effect_duration=0
        for theme in TOKENS["themes"]:
            for neutral in (False,True):
                p=Preferences(theme=theme,neutral=neutral).palette()
                self.register_theme(Theme(
                    name=f"orbitaal-{theme}-{int(neutral)}",primary=p["blade"],
                    secondary=p["strong_border"],accent=p["silver"],foreground=p["text"],
                    background=p["background"],surface=p["surface"],panel=p["panel"],
                    error=p["text"],warning=p["text"],success=p["text"],dark=theme!="light",
                    variables={"border":p["focus"],"border-blurred":p["strong_border"],
                               "block-cursor-foreground":p["background"],
                               "block-cursor-background":p["blade"],
                               "block-cursor-blurred-foreground":p["text"],
                               "block-cursor-blurred-background":p["raised"],
                               "footer-key-foreground":p["silver"]}))
        self.apply_preferences()
        self.open_route("home")
        self.query_one("#nav",OptionList).focus()
        self._resize(self.size.width)

    def _resize(self,width):
        self.screen.set_class(width<110,"narrow")
        self.screen.set_class(110<=width<150,"standard")

    def on_resize(self,event):
        self._resize(event.size.width)

    def apply_preferences(self):
        self.theme=f"orbitaal-{self.prefs.theme}-{int(self.prefs.neutral)}"
        self.screen.set_class(self.prefs.compact,"compact")
        brand=Text()
        brand.append("BaryonOS  /  Autoference",style="bold")
        brand.append("\nAutonomous Inference Research")
        brand.append("\nSIMULATED · no empirical research" if self.demo else "\nLOCAL · read-only research workspace")
        self.query_one("#brand",Static).update(brand)
        self.query_one("#notice",Static).update("SIMULATED | Ctrl+P: commands | F1: help | Ctrl+Q: exit" if self.demo else "This device | Read only | Ctrl+P: commands | Ctrl+Q: exit")

    def show(self,view):
        for name in ("text-view","record-view","dashboard","settings-view"):
            self.query_one("#"+name).set_class(name!=view,"hidden")

    def message(self,text):
        self.show("text-view")
        self.query_one("#text-content",Static).update(safe_lines(text))
        self.query_one("#text-view",VerticalScroll).scroll_home(animate=False)

    def sync_navigation(self):
        nav=self.query_one("#nav",OptionList)
        blade=">" if self.prefs.ascii_only else "▎"
        for r in ROUTES:
            active=r[0]==self.route
            label=Text((blade+" " if active else "  ")+NAV_LABELS[r[0]])
            if active: label.stylize("bold")
            nav.replace_option_prompt(r[0],label)
        nav.highlighted=next(i for i,r in enumerate(ROUTES) if r[0]==self.route)

    def open_route(self,route):
        if route not in ROUTE_MAP: return
        if route=="exit":
            self.exit(); return
        self.route=route
        self.sync_navigation()
        self.query_one("#route-title",Static).update(("> " if self.prefs.ascii_only else "▎ ")+ROUTE_MAP[route][1])
        if route in UNAVAILABLE:
            self.message("Unavailable in this application slice\n\n"+UNAVAILABLE[route]); return
        if route=="home":
            self.message("LOCAL RESEARCH WORKSPACE\n\n"
                         "Browse sessions, experiments and recorded results.\n"
                         "Arrows + Enter: navigate. Ctrl+P: commands.\n\n"
                         "Read only: no inference process is owned.\n"
                         "Start, resume and stop remain in the guarded CLI.\n\n"
                         "Original logo source pending; see About.")
        elif route in RECORD_ROUTES:
            self.offset=0; self._filter=""
            self.show("record-view")
            self.query_one("#filter",Input).value=""
            self.load_records()
        elif route=="status":
            self.show("dashboard"); self.load_dashboard()
        elif route=="settings":
            self.show("settings-view")
            self.settings_summary()
        elif route=="hardware":
            self.load_hardware()
        elif route in {"methodology","documentation"}:
            path=ROOT/("research/protocols/benchmark-v2.md" if route=="methodology" else "docs/usage.md")
            try:
                with path.open(encoding="utf-8") as handle: raw=handle.read(16001)
                self.message(raw[:16000]+("\n[Preview truncated; see checkout documentation]" if len(raw)>16000 else ""))
            except OSError:
                self.message("Documentation is not present in this checkout.")
        elif route=="about":
            self.message("BaryonOS / Autoference\nAutonomous Inference Research\n\n"
                         "Orbitaal TUI — first interactive review slice\n"
                         "Design source: ds-1.1 / Orbitaal v2 (upstream design proposal)\n"
                         "Source commit: "+TOKENS["upstream"]["commit"]+"\n\n"
                         "Original source artwork was not available. The included mark-original.svg is the upstream reconstruction; lockup-dark.svg is the refined-mark lockup. Neither is silently substituted as an accepted original.\n\n"
                         "Local application surface, not a trusted BaryonOS Kern surface.\n"
                         "No inference, no network transmission and no research writes.")

    @on(OptionList.OptionSelected,"#nav")
    def select_route(self,event): self.open_route(event.option.id)

    def action_palette(self): self.push_screen(Palette(),self._command_selected)
    def _command_selected(self,route):
        if route: self.open_route(route)
    def action_help(self): self.open_route("documentation")

    def settings_summary(self):
        p=self.prefs
        self.query_one("#settings-summary",Static).update(
            f"Theme: {p.theme}\nDensity: {'compact' if p.compact else 'standard'}\n"
            f"Neutral material: {'on' if p.neutral else 'off'}\nASCII symbols: {'on' if p.ascii_only else 'off'}\n"
            "Motion: disabled (static review slice). Preferences apply to this application session.\n")

    @on(Button.Pressed)
    def button(self,event):
        button=event.button.id
        if button in {"previous","next","sort"}:
            if button=="previous": self.offset=max(0,self.offset-PAGE_SIZE)
            elif button=="next" and self.more: self.offset+=PAGE_SIZE
            elif button=="sort": self.newest=not self.newest; self.offset=0
            self.load_records(); return
        if button=="theme-cycle":
            themes=("dark","light","contrast")
            self.prefs=replace(self.prefs,theme=themes[(themes.index(self.prefs.theme)+1)%3])
        elif button=="density": self.prefs=replace(self.prefs,compact=not self.prefs.compact)
        elif button=="neutral": self.prefs=replace(self.prefs,neutral=not self.prefs.neutral)
        elif button=="ascii": self.prefs=replace(self.prefs,ascii_only=not self.prefs.ascii_only)
        elif button=="reset-settings": self.prefs=Preferences()
        else: return
        self.apply_preferences(); self.sync_navigation(); self.settings_summary()

    @on(Input.Submitted,"#filter")
    def filter_records(self,event):
        if self.route in RECORD_ROUTES:
            self._filter=event.value[:160]; self.offset=0; self.load_records()

    def load_records(self):
        table=self.query_one("#records",DataTable)
        table.clear(columns=True)
        detail=self.query_one("#detail",Static)
        detail.update("Select a record with Enter. Detail is a bounded preview, not a replacement for raw data.")
        kind="runs" if self.route=="knowledge" else "experiments"
        self._record_kind=kind
        try:
            if kind=="runs":
                rows,self.more=self.records.runs(self._filter,self.offset,self.newest)
                table.add_columns("Session","Recorded status","Signature")
                for row in rows:
                    table.add_row(safe_text(row["id"],48),status_label(row["status"],self.prefs.ascii_only),safe_text(row["signature"],24),key=str(row["id"]))
            else:
                rows,self.more=self.records.experiments(self._filter,self.offset,self.newest,final_only=self.route=="results")
                table.add_columns("ID","Phase","Category","Recorded status")
                for row in rows:
                    table.add_row(str(row["id"]),safe_text(row["phase"],24),safe_text(row["category"],28),status_label(row["status"],self.prefs.ascii_only),key=str(row["id"]))
            self.query_one("#page-info",Static).update(f"{len(rows)} records | page {self.offset//PAGE_SIZE+1} | {'newest' if self.newest else 'oldest'} first | {'more available' if self.more else 'end of page set'}")
        except (OSError,ValueError,sqlite3.Error) as exc:
            self.more=False
            self.query_one("#page-info",Static).update("Records unavailable")
            detail.update(safe_text(exc))
        self.query_one("#previous",Button).disabled=self.offset==0
        self.query_one("#next",Button).disabled=not self.more

    @on(DataTable.RowSelected,"#records")
    def inspect(self,event):
        self.inspect_record(str(event.row_key.value))

    def inspect_record(self,identity):
        target=self.query_one("#detail",Static)
        try:
            row=self.records.detail(self._record_kind,identity)
            if row is None:
                target.update("Record unavailable"); return
            lines=[]
            for key,value in row.items():
                if key.endswith("_length"): continue
                if key in {"started","ended"}: value=time_label(value)
                if key in {"config","data","metadata"} and isinstance(value,str):
                    lines.append("\n"+key.upper())
                    if row.get(key+"_length",0)>DETAIL_LIMIT:
                        lines.append("[Preview truncated; raw record preserved]")
                    else:
                        try: value=json.dumps(json.loads(value),indent=2,ensure_ascii=False)
                        except (ValueError,RecursionError): pass
                    lines.append(safe_lines(value,DETAIL_LIMIT))
                else: lines.append(f"{key}: {item(value)}")
            target.update("\n".join(lines))
            self.query_one("#inspector",VerticalScroll).scroll_home(animate=False)
        except (OSError,ValueError,sqlite3.Error) as exc:
            target.update(safe_text(exc))

    def instrument(self,id,title,body):
        text=Text()
        text.append(title+"\n",style="bold")
        text.append(safe_lines(body))
        self.query_one("#"+id,Static).update(text)

    def load_dashboard(self):
        if not self.demo:
            status="No connected live event transport. Stored state is not a live safety verdict."
            try:
                rows,_=self.records.runs()
                if rows:
                    r=rows[0]; status+="\nLatest stored session: "+item(r["id"])+"\nRecorded status: "+item(r["status"])
            except (OSError,ValueError,sqlite3.Error) as exc:
                status+="\n"+safe_text(exc)
            self.instrument("overview","SESSION OVERVIEW",status)
            for id,title in (("pipeline","RESEARCH PIPELINE"),("experiment","CURRENT EXPERIMENT"),("performance","PERFORMANCE"),("telemetry","HARDWARE TELEMETRY"),("strategy","RESEARCH STRATEGY"),("events","EVENTS / VALIDATION")):
                self.instrument(id,title,"Not observed by this application. No inferred progress or safety status.")
            return
        p=replay(self.demo_state).latest
        s=p["session"]; frac=budget_fraction(s["elapsed_seconds"],s["authorized_seconds"])
        bar=("#" if self.prefs.ascii_only else "━")*int(frac*20) + ("." if self.prefs.ascii_only else "─")*(20-int(frac*20)) if frac is not None else "Indeterminate"
        self.instrument("overview","SESSION OVERVIEW · SIMULATED",key_values([
            ("Model",s["model"]),("Engine",s["engine"]),("Mode",s["mode"]),("State",status_label(s["status"],self.prefs.ascii_only)),
            ("Elapsed",duration(s["elapsed_seconds"])),("Authorized remaining",duration(s["authorized_seconds"]-s["elapsed_seconds"])),
            ("Time budget",bar+f" {frac:.0%}" if frac is not None else bar),("Scientific coverage","Not measured")]))
        self.instrument("pipeline","RESEARCH PIPELINE","\n".join(status_label(p["phase"]["phases"].get(phase,"pending"),self.prefs.ascii_only)+"  "+phase for phase in PHASES))
        e=p["experiment"]; g=p["progress"]
        self.instrument("experiment","CURRENT EXPERIMENT",key_values([(k.replace("_"," ").title(),v) for k,v in e.items()]+[("Received tokens",g["received_tokens"]),("Requested tokens",g["requested_tokens"]),("Prefill processed",g["prefill_tokens"]),("TTFT ms",g["ttft_ms"])]))
        self.instrument("performance","PERFORMANCE · tok/s",key_values([(k.replace("_"," ").title(),v) for k,v in p["performance"].items()]))
        self.instrument("telemetry","HARDWARE TELEMETRY · SNAPSHOT",key_values([(k.replace("_"," ").title(),v) for k,v in p["telemetry"].items()]))
        self.instrument("strategy","RESEARCH STRATEGY",key_values([(k.title(),v) for k,v in p["strategy"].items()]))
        self.instrument("events","EVENTS / VALIDATION",key_values([(k.replace("_"," ").title(),v) for k,v in p["validation"].items()]+[("Event",p["event"]["message"]),("End reason",p["session_end"]["reason"])]))

    def load_hardware(self):
        if self.demo:
            self.message("SIMULATED hardware view\nNo local hardware was probed in replay mode.\n\n"+key_values(list(replay(self.demo_state).latest["telemetry"].items())))
            return
        try:
            from hardware import snapshot,topology
            s=snapshot()
            lines=[("Sample time",time_label(s.get("ts"))),("RAM total bytes",s.get("mem_total")),("RAM available bytes",s.get("mem_available")),("Swap used bytes",s.get("swap_used")),("Swap in cumulative bytes",s.get("swap_in")),("Swap out cumulative bytes",s.get("swap_out")),("Memory pressure avg10",s.get("memory_psi")),("Load average (not CPU utilization)",s.get("load"))]
            try:
                t=topology()
                lines.extend([("Accessible logical CPUs",len(t["allowed"])),("Physical core groups",len(t["cores"])),("Reserved CPUs",len(t["reserved"]))])
            except (RuntimeError,OSError) as exc: lines.append(("Topology unavailable",safe_text(exc)))
            for gpu in s.get("gpus",[]):
                lines.extend([(gpu.get("card","GPU")+" utilization %",gpu.get("busy")),(gpu.get("card","GPU")+" VRAM used bytes",gpu.get("vram_used")),(gpu.get("card","GPU")+" GTT used bytes",gpu.get("gtt_used"))])
            for name,value in s.get("temps",{}).items():
                lines.append((safe_text(name,100)+" °C",value))
            self.message("This device | point-in-time read-only sample, not a measured session peak.\nNo watchdog or admission verdict is inferred.\n\n"+key_values(lines))
        except (RuntimeError,OSError,ValueError) as exc:
            self.message("Hardware snapshot unavailable: "+safe_text(exc))
