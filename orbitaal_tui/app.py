"""Orbitaal application: guarded CLI ownership, local observation and research browsing."""
from dataclasses import replace
from datetime import datetime
import json
from pathlib import Path
import sqlite3
import time

from rich.text import Text
from textual import on
from textual.app import App, ComposeResult
from textual.binding import Binding
from textual.containers import Grid, Horizontal, Vertical, VerticalScroll
from textual.screen import ModalScreen
from textual.theme import Theme
from textual.widgets import Button, DataTable, Footer, Input, OptionList, Select, Static
from textual.widgets.option_list import Option

from .core import Preferences, TOKENS, safe_text, safe_lines, status_label, budget_fraction
from .records import PAGE_SIZE, DETAIL_LIMIT
from .demo import replay
from .execution import Controller
from .setup import ResearchSetup, ConfirmDialog
from .workspace import panels, demo_frame
from .brand import render_brand
from .preferences import save_preferences, default_preferences
from .result_views import REPORT_SECTIONS, report_section, experiment_detail

ROUTES=(
    ("home","Main menu","/home",True),
    ("start","Start research","/start",True),
    ("resume","Resume research","/resume",True),
    ("status","Research dashboard","/status",True),
    ("experiments","Experiment explorer","/experiments",True),
    ("results","Research results","/results",True),
    ("events","Event inspector","/events",True),
    ("hardware","Hardware & capabilities","/hardware",True),
    ("models","Model selection","/models",True),
    ("knowledge","Local research knowledge","/knowledge",True),
    ("methodology","Research methodology","/methodology",True),
    ("settings","Settings","/settings",True),
    ("documentation","Documentation","/help",True),
    ("about","About Autoference","/about",True),
    ("stop","Stop research","/stop",True),
    ("exit","Exit","/exit",True),
)
ROUTE_MAP={item[0]:item for item in ROUTES}
NAV_LABELS={"home":"Main menu","start":"Start research","resume":"Resume research","status":"Dashboard",
            "experiments":"Experiments","results":"Results","events":"Events","hardware":"Hardware","models":"Models",
            "knowledge":"Local knowledge","methodology":"Methodology","settings":"Settings",
            "documentation":"Documentation","about":"About Autoference","stop":"Stop research","exit":"Exit"}
RECORD_ROUTES={"experiments","results","knowledge"}
PHASES=("discovery","hardware","capabilities","metadata","hashing","planning","isolation","reference","exploration","final","report")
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
        Binding("ctrl+q","request_exit","Exit",priority=True),
        Binding("ctrl+c","request_stop","Stop",priority=True),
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
    #text-view { height: 1fr; background: $surface; border: solid $secondary; padding: 0 1; }
    #brand-showcase { height: auto; padding: 0 0 1 0; }
    #brand-art { height: auto; }
    #brand-graphic { height: 9; width: 100%; max-width: 80; }
    #brand-caption { height: auto; padding: 0 1; text-style: bold; }
    #record-view { height: 1fr; }
    #record-controls { height: 3; }
    #record-subcontrols { height: 3; }
    #record-kind, #report-section { width: 1fr; }
    #section-prev, #section-next { width: auto; min-width: 7; }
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
    #configuration { height: 1fr; background: $surface; border: solid $secondary; padding: 0 1; }
    #event-view { height: 1fr; }
    #event-list { width: 1fr; height: 1fr; border: solid $secondary; }
    #event-detail { width: 1fr; height: 1fr; border: solid $secondary; padding: 0 1; }
    Screen.narrow #event-view { layout: vertical; }
    Screen.narrow #event-list { width: 100%; }
    Screen.narrow #event-detail { width: 100%; }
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
    def __init__(self,records,prefs=None,*,demo=False,demo_state="active",controller=None,graphic=None,graphics_status="Cell fallback",preference_path=None):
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
        self.controller=controller if controller is not None else Controller()
        self.exit_when_done=False
        self._dashboard_key=None
        self._inspection_finished=False
        self._main_screen=None
        self._events={}
        self.graphic=graphic
        self.graphics_status=graphics_status
        self.preference_path=preference_path
        self._previous_prefs=None
        self._boot_timer=None
        self._boot_start=None
        self._selection_timer=None
        self._brand_width=80
        self._selected_record=None
        self._selected_report=None
        self._report_offset=0
        self._report_more=False
        self._record_mode="all"

    def compose(self)->ComposeResult:
        yield Static(id="brand",markup=False)
        with Horizontal(id="workspace"):
            with Vertical(id="navigation"):
                yield Static("WORKSPACE",id="nav-title",markup=False)
                yield OptionList(*[Option(Text("  "+NAV_LABELS[r[0]]),id=r[0]) for r in ROUTES],id="nav",compact=True)
            with Vertical(id="body"):
                yield Static(id="route-title",markup=False)
                with VerticalScroll(id="text-view"):
                    with Vertical(id="brand-showcase"):
                        yield Static(id="brand-art",markup=False)
                        if self.graphic is not None:
                            yield self.graphic
                            yield Static("Autoference\nAutonomous Inference Research",id="brand-caption",markup=False)
                    yield Static(id="text-content",markup=False)
                with Vertical(id="record-view",classes="hidden"):
                    with Horizontal(id="record-controls"):
                        yield Input(placeholder="Filter records",id="filter")
                        yield Button("Prev",id="previous")
                        yield Button("Next",id="next")
                        yield Button("Sort",id="sort")
                    with Horizontal(id="record-subcontrols"):
                        yield Select([("All records","all")],allow_blank=False,id="record-kind")
                        yield Select([(label,key) for key,label in REPORT_SECTIONS],allow_blank=False,value="summary",id="report-section")
                        yield Button("Sec −",id="section-prev",disabled=True)
                        yield Button("Sec +",id="section-next",disabled=True)
                    yield Static(id="page-info",markup=False)
                    with Horizontal(id="record-row"):
                        yield DataTable(id="records",cursor_type="row",zebra_stripes=True)
                        with VerticalScroll(id="inspector"):
                            yield Static("Select a record to inspect.",id="detail",markup=False)
                with VerticalScroll(id="dashboard",classes="hidden"):
                    with Grid(id="dashboard-grid"):
                        for panel in ("overview","experiment","telemetry","pipeline","performance","strategy","events"):
                            yield Static(id=panel,classes="instrument",markup=False)
                yield ResearchSetup(id="configuration",classes="hidden")
                with Horizontal(id="event-view",classes="hidden"):
                    yield OptionList(id="event-list",compact=True)
                    with VerticalScroll(id="event-detail"):
                        yield Static("Select an event to inspect.",id="event-content",markup=False)
                with VerticalScroll(id="settings-view",classes="hidden"):
                    yield Static(id="settings-summary",markup=False)
                    yield Button("Cycle theme: dark / light / contrast",id="theme-cycle")
                    yield Button("Toggle compact density",id="density")
                    yield Button("Toggle neutral surfaces (calm)",id="neutral")
                    yield Button("Toggle ASCII symbols",id="ascii")
                    yield Button("Cycle motion: full / reduced / off",id="motion-cycle")
                    yield Button("Reset presentation preferences",id="reset-settings")
                    yield Button("Undo previous preference change",id="undo-settings")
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
        self._main_screen=self.screen
        self.apply_preferences()
        self.open_route("home")
        self.query_one("#nav",OptionList).focus()
        self._resize(self.size.width)
        if not self.demo: self.set_interval(.5,self.poll_controller)
        if self.prefs.motion=="full" and not self.prefs.ascii_only:
            self._boot_start=time.monotonic()
            self._boot_timer=self.set_interval(.08,self.tick_brand)
            self.show_brand(0.)

    def _resize(self,width):
        screen=self._main_screen or self.screen
        screen.set_class(width<110,"narrow")
        screen.set_class(110<=width<150,"standard")
        if self._main_screen is not None and width!=self._brand_width:
            self._brand_width=width
            if self.screen is self._main_screen and self.route in {"home","about"}:
                self.show_brand()

    def on_resize(self,event):
        self._resize(event.size.width)

    def apply_preferences(self):
        self.theme=f"orbitaal-{self.prefs.theme}-{int(self.prefs.neutral)}"
        self.screen.set_class(self.prefs.compact,"compact")
        brand=Text()
        brand.append("BaryonOS  /  Autoference",style="bold")
        brand.append("\nAutonomous Inference Research")
        brand.append("\nSIMULATED · no empirical research" if self.demo else "\nLOCAL · guarded research workspace")
        self.query_one("#brand",Static).update(brand)
        self.query_one("#notice",Static).update("SIMULATED | Ctrl+P: commands | F1: help | Ctrl+Q: exit" if self.demo else "This device | Ctrl+P: commands | Ctrl+C: stop | Ctrl+Q: exit")

    def show(self,view):
        for name in ("text-view","record-view","dashboard","settings-view","configuration","event-view"):
            self.query_one("#"+name).set_class(name!=view,"hidden")

    def message(self,text):
        self.show("text-view")
        self.show_brand()
        self.query_one("#text-content",Static).update(safe_lines(text))
        self.query_one("#text-view",VerticalScroll).scroll_home(animate=False)

    def show_brand(self,progress=1.):
        visible=self.route in {"home","about"}
        self.query_one("#brand-showcase").set_class(not visible,"hidden")
        if not visible: return
        use_graphic=self.graphic is not None and progress>=1 and not self.prefs.ascii_only and self.prefs.theme!="contrast"
        self.query_one("#brand-art",Static).set_class(use_graphic,"hidden")
        if self.graphic is not None:
            self.graphic.set_class(not use_graphic,"hidden")
            self.query_one("#brand-caption").set_class(not use_graphic,"hidden")
        if not use_graphic:
            self.query_one("#brand-art",Static).update(render_brand(self.prefs,self._brand_width,progress))

    def stop_brand_motion(self):
        if self._boot_timer is not None:
            self._boot_timer.stop(); self._boot_timer=None
        self._boot_start=None

    def tick_brand(self):
        if self._boot_start is None: return
        if self.route!="home" or self.controller.active or self.prefs.motion!="full":
            self.stop_brand_motion(); return
        duration=self.prefs.duration("boot")/1000
        progress=min(1.,(time.monotonic()-self._boot_start)/duration) if duration else 1.
        self.show_brand(progress)
        if progress>=1: self.stop_brand_motion()

    def finish_selection(self,route):
        if self.route==route and self.screen is self._main_screen:
            label=Text((">" if self.prefs.ascii_only else "▎")+" "+NAV_LABELS[route],style="bold")
            self.query_one("#nav",OptionList).replace_option_prompt(route,label)
        self._selection_timer=None

    def sync_navigation(self,animate=False):
        nav=self.query_one("#nav",OptionList)
        if self._selection_timer is not None:
            self._selection_timer.stop(); self._selection_timer=None
        motion=animate and self.prefs.motion=="full" and not self.prefs.ascii_only and not self.controller.active
        blade=">" if self.prefs.ascii_only else "▏" if motion else "▎"
        for r in ROUTES:
            active=r[0]==self.route
            label=Text((blade+" " if active else "  ")+NAV_LABELS[r[0]])
            if active: label.stylize("bold")
            nav.replace_option_prompt(r[0],label)
        nav.highlighted=next(i for i,r in enumerate(ROUTES) if r[0]==self.route)
        if motion:
            route=self.route
            self._selection_timer=self.set_timer(self.prefs.duration("selection")/1000,lambda:self.finish_selection(route))

    def open_route(self,route):
        if route not in ROUTE_MAP: return
        if route=="exit":
            self.action_request_exit(); return
        if route=="stop":
            self.action_request_stop(); return
        if route in {"start","resume","models"} and self.controller.active and not self.demo:
            self.open_route("status"); return
        if route!="home": self.stop_brand_motion()
        self.route=route
        self.sync_navigation(animate=True)
        self.query_one("#route-title",Static).update(("> " if self.prefs.ascii_only else "▎ ")+ROUTE_MAP[route][1])
        if route=="home":
            self.message("LOCAL RESEARCH WORKSPACE\n\n"
                         "Browse sessions, experiments and recorded results.\n"
                         "Arrows + Enter: navigate. Ctrl+P: commands.\n\n"
                         "Choose Start research to discover and configure a local engine.\n"
                         "A static inspection and explicit authorization precede execution.\n\n"
                         "The independent watchdog and existing CLI retain safety authority.")
        elif route in {"start","resume","models"}:
            self.show("configuration")
            self.query_one(ResearchSetup).begin(route)
        elif route=="events":
            self.show("event-view"); self.load_events()
        elif route in RECORD_ROUTES:
            self.offset=0; self._filter="";self._selected_record=None;self._selected_report=None;self._report_offset=0
            self.show("record-view")
            self.query_one("#filter",Input).value=""
            self.configure_records(route)
            self.load_records()
        elif route=="status":
            self.show("dashboard"); self._dashboard_key=None; self.load_dashboard()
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
                         "Orbitaal TUI — guarded local research workspace\n"
                         "Design source: ds-1.1 / Orbitaal v2 (upstream design proposal)\n"
                         "Source commit: "+TOKENS["upstream"]["commit"]+"\n\n"
                         "Original reference artwork: canonical original-logo.webp, copied byte-for-byte. The terminal cell mark is derived from the upstream original-mark reconstruction; the refined lockup is retained separately, not substituted for the original. The supplied local source SVG could not be inspected.\n"
                         "Graphics backend: "+self.graphics_status+"\n\n"
                         "Local application surface, not a trusted BaryonOS Kern surface.\n"
                         "No research is executed without explicit authorization. No network transmission.")

    @on(OptionList.OptionSelected,"#nav")
    def select_route(self,event): self.open_route(event.option.id)

    def action_palette(self): self.push_screen(Palette(),self._command_selected)
    def _command_selected(self,route):
        if route: self.open_route(route)
    def action_help(self): self.open_route("documentation")

    def action_request_stop(self):
        if self.demo:
            self.demo_state="interrupted"
            if self.screen is self._main_screen: self.open_route("status")
            return
        self.controller.cancel()
        if self.screen is self._main_screen: self.open_route("status")

    def action_request_exit(self):
        if self.screen is not self._main_screen:
            self.screen.dismiss(None); return
        if self.demo or not self.controller.active:
            self.exit(); return
        self.push_screen(ConfirmDialog("Stop research and exit?",
            "Request controlled interruption of the owned worker. The application stays open until the worker returns; independent cleanup remains authoritative.",
            typed=False),self._exit_confirmed)

    def _exit_confirmed(self,value):
        if value:
            self.exit_when_done=True
            self.controller.cancel()
            self.open_route("status")

    def on_unmount(self):
        self.stop_brand_motion()
        if not self.demo: self.controller.cancel()

    def poll_controller(self):
        result=self.controller.update()
        if result=="inspection": self._inspection_finished=True
        if self.exit_when_done and not self.controller.active:
            self.exit(); return
        if self.screen is not self._main_screen: return
        if self._inspection_finished and self.route in {"status","start","resume","models"}:
            self._inspection_finished=False
            self.open_route("start")
            self.query_one(ResearchSetup).show_plan(self.controller.plan,self.controller.message)
            return
        c=self.controller
        if c.active or c.exit_code is not None:
            self.query_one("#notice",Static).update(safe_text(c.message,180))
        if self.route=="status":
            frame=c.snapshot or {}
            stamp=frame.get("wall_time")
            stale=isinstance(stamp,(float,int)) and time.time()-stamp>8
            key=(frame.get("session"),frame.get("sequence"),c.message,c.active,stale)
            if key!=self._dashboard_key:
                self._dashboard_key=key; self.load_dashboard()
        elif self.route=="events" and c.snapshot:
            key=(c.snapshot.get("session"),c.snapshot.get("sequence"))
            if key!=getattr(self,"_event_key",None):
                self._event_key=key; self.load_events(preserve=True)

    def settings_summary(self):
        p=self.prefs
        self.query_one("#settings-summary",Static).update(
            f"Theme: {p.theme}\nDensity: {'compact' if p.compact else 'standard'}\n"
            f"Neutral material: {'on' if p.neutral else 'off'}\nASCII symbols: {'on' if p.ascii_only else 'off'}\n"
            f"Motion: {p.motion} (finite brand and selection transitions; no decorative research loops)\n"
            f"Graphics: {self.graphics_status}\n"
            +("Preferences are saved locally." if self.preference_path is not None else "Preferences apply to this application session."))
        self.query_one("#undo-settings",Button).disabled=self._previous_prefs is None

    @on(Button.Pressed)
    def button(self,event):
        button=event.button.id
        if button in {"section-prev","section-next"}:
            if button=="section-prev":self._report_offset=max(0,self._report_offset-12)
            elif self._report_more:self._report_offset+=12
            self.show_report_section();return
        if button in {"previous","next","sort"}:
            if button=="previous": self.offset=max(0,self.offset-PAGE_SIZE)
            elif button=="next" and self.more: self.offset+=PAGE_SIZE
            elif button=="sort": self.newest=not self.newest; self.offset=0
            self.load_records(); return
        previous=self.prefs
        if button=="theme-cycle":
            themes=("dark","light","contrast")
            self.prefs=replace(self.prefs,theme=themes[(themes.index(self.prefs.theme)+1)%3])
        elif button=="density": self.prefs=replace(self.prefs,compact=not self.prefs.compact)
        elif button=="neutral": self.prefs=replace(self.prefs,neutral=not self.prefs.neutral)
        elif button=="ascii": self.prefs=replace(self.prefs,ascii_only=not self.prefs.ascii_only)
        elif button=="motion-cycle":
            options=("full","reduced","off")
            self.prefs=replace(self.prefs,motion=options[(options.index(self.prefs.motion)+1)%3])
        elif button=="reset-settings": self.prefs=Preferences() if self.demo else default_preferences()
        elif button=="undo-settings" and self._previous_prefs is not None:
            self.prefs=self._previous_prefs
        else: return
        self._previous_prefs=previous
        self.stop_brand_motion()
        self.apply_preferences(); self.sync_navigation(); self.settings_summary()
        if self.preference_path is not None:
            try: save_preferences(self.preference_path,self.prefs)
            except OSError as exc: self.query_one("#notice",Static).update("Preference not saved: "+safe_text(exc))

    @on(Input.Submitted,"#filter")
    def filter_records(self,event):
        if self.route in RECORD_ROUTES:
            self._filter=event.value[:160]; self.offset=0; self.load_records()

    def configure_records(self,route):
        kind=self.query_one("#record-kind",Select)
        if route=="knowledge": options=[("Sessions","runs"),("Campaigns","campaigns"),("Checkpoints","checkpoints")]
        elif route=="results": options=[("Session reports","reports"),("Final attempts","final")]
        else: options=[("All attempts","all"),("Executed (recorded ok)","ok"),("Unsafe","unsafe"),("Skipped","skipped"),
                       ("Timed out","timeout"),("Abandoned","abandoned"),("Interrupted","interrupted")]
        self._record_mode=options[0][1]
        kind.set_options(options);kind.value=self._record_mode
        self.report_controls(route=="results")

    def report_controls(self,visible):
        for id in ("report-section","section-prev","section-next"):
            self.query_one("#"+id).set_class(not visible,"hidden")
        self.query_one("#section-prev",Button).disabled=True
        self.query_one("#section-next",Button).disabled=True

    @on(Select.Changed,"#record-kind")
    def record_mode_changed(self,event):
        if self.route in RECORD_ROUTES and isinstance(event.value,str) and event.value!=self._record_mode:
            self._record_mode=event.value; self.offset=0;self._selected_record=None;self._selected_report=None
            self.report_controls(self.route=="results" and event.value=="reports")
            self.load_records()

    @on(Select.Changed,"#report-section")
    def report_section_changed(self,event):
        if self.route=="results" and self._selected_report is not None:
            self._report_offset=0;self.show_report_section()

    def load_records(self):
        table=self.query_one("#records",DataTable)
        table.clear(columns=True)
        detail=self.query_one("#detail",Static)
        detail.update("Select a record with Enter. Detail is a bounded preview, not a replacement for raw data.")
        self._selected_record=None;self._selected_report=None
        self.query_one("#section-prev",Button).disabled=True;self.query_one("#section-next",Button).disabled=True
        mode=self._record_mode
        kind=("runs" if mode in {"runs","reports"} else mode if mode in {"campaigns","checkpoints"} else "experiments")
        self._record_kind=kind
        try:
            if kind=="runs":
                rows,self.more=self.records.runs(self._filter,self.offset,self.newest)
                table.add_columns("Session","Recorded status","Signature")
                for row in rows:
                    table.add_row(safe_text(row["id"],48),status_label(row["status"],self.prefs.ascii_only),safe_text(row["signature"],24),key=str(row["id"]))
            elif kind=="campaigns":
                rows,self.more=self.records.campaigns(self._filter,self.offset,self.newest)
                table.add_columns("Campaign","Measurement identity")
                for row in rows:
                    table.add_row(safe_text(row["id"],48),safe_text(row["signature"],40),key=str(row["id"]))
            elif kind=="checkpoints":
                rows,self.more=self.records.checkpoints(self._filter,self.offset,self.newest)
                table.add_columns("Session","Checkpoint","Created")
                for row in rows:
                    table.add_row(safe_text(row["run_id"],48),str(row["sequence"]),time_label(row["created"]),key=json.dumps([row["run_id"],row["sequence"]]))
            else:
                status=None if mode in {"all","final"} else mode
                rows,self.more=self.records.experiments(self._filter,self.offset,self.newest,final_only=mode=="final",status=status)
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

    def show_report_section(self):
        if self._selected_report is None:return
        section=str(self.query_one("#report-section",Select).value)
        body,more=report_section(self._selected_report,section,self._report_offset)
        self._report_more=more
        self.query_one("#section-prev",Button).disabled=self._report_offset==0
        self.query_one("#section-next",Button).disabled=not more
        self.query_one("#detail",Static).update(safe_lines(body,32000))
        self.query_one("#inspector",VerticalScroll).scroll_home(animate=False)

    def inspect_record(self,identity):
        target=self.query_one("#detail",Static)
        self._selected_record=identity
        self._selected_report=None
        try:
            if self.route=="results" and self._record_mode=="reports":
                self._selected_report=self.records.report(identity)
                self._report_offset=0;self.show_report_section();return
            key=json.loads(identity) if self._record_kind=="checkpoints" else identity
            row=self.records.detail(self._record_kind,key)
            if row is None:
                target.update("Record unavailable"); return
            body=[]
            if self._record_kind=="experiments":
                try: body.append(experiment_detail(row,self.records.experiment_evidence(identity)))
                except sqlite3.Error as exc:body.append("Structured evidence unavailable: "+safe_text(exc))
                body.append("\nRAW TRANSACTION PREVIEW")
            for key,value in row.items():
                if key.endswith("_length"): continue
                if key in {"started","ended"}: value=time_label(value)
                if key in {"config","data","metadata"} and isinstance(value,str):
                    body.append("\n"+key.upper())
                    if row.get(key+"_length",0)>DETAIL_LIMIT:
                        body.append("[Preview truncated; raw record preserved]")
                    else:
                        try:value=json.dumps(json.loads(value),indent=2,ensure_ascii=False)
                        except (ValueError,RecursionError):pass
                    body.append(safe_lines(value,DETAIL_LIMIT))
                else:body.append(f"{key}: {item(value)}")
            target.update(safe_lines("\n".join(body),32000))
            self.query_one("#inspector",VerticalScroll).scroll_home(animate=False)
        except (OSError,ValueError,TypeError,sqlite3.Error) as exc:
            target.update("Evidence unavailable: "+safe_text(exc)+"\nRaw local records are not modified.")

    def instrument(self,id,title,body):
        text=Text()
        text.append(title+"\n",style="bold")
        text.append(safe_lines(body))
        self.query_one("#"+id,Static).update(text)

    def current_frame(self):
        return demo_frame(self.demo_state) if self.demo else self.controller.snapshot

    def load_dashboard(self):
        frame=self.current_frame()
        message="SIMULATED replay · no empirical research" if self.demo else self.controller.message
        if not frame and not self.controller.active and not self.demo:
            try:
                rows,_=self.records.runs()
                if rows:
                    message+="\nLatest stored session: "+item(rows[0]["id"])+" | "+item(rows[0]["status"])
            except (OSError,ValueError,sqlite3.Error): pass
        for id,title,body in panels(frame,ascii_only=self.prefs.ascii_only,
                message=message,active=self.controller.active and not self.demo,synthetic=self.demo):
            self.instrument(id,title,body)

    def load_events(self,preserve=False):
        frame=self.current_frame() or {}
        events=self.query_one("#event-list",OptionList)
        selected=events.highlighted_option.id if preserve and events.highlighted_option is not None else None
        self._events={}
        events.clear_options()
        for seq,kind,detail in reversed(frame.get("history",[])):
            key=str(seq); self._events[key]=(kind,detail)
            label=detail.get("message") or detail.get("reason") or detail.get("label") or detail.get("name") or detail.get("status") or ""
            events.add_option(Option(Text(f"{seq:>4}  {kind}  {safe_text(label,100)}"),id=key))
        if not self._events:
            self.query_one("#event-content",Static).update("No observed events in this workspace.")
            return
        if selected in self._events:
            events.highlighted=events.get_option_index(selected)
        elif events.option_count:
            events.highlighted=0
        if not preserve or selected not in self._events:
            self.query_one("#event-content",Static).update("Select an event with Enter. This bounded view is not the raw research record.")

    @on(OptionList.OptionSelected,"#event-list")
    def inspect_event(self,event):
        value=self._events.get(event.option.id)
        if value:
            kind,detail=value
            self.query_one("#event-content",Static).update(safe_lines(kind.upper()+"\n\n"+json.dumps(detail,indent=2,ensure_ascii=False),16000))
            self.query_one("#event-detail",VerticalScroll).scroll_home(animate=False)

    def load_hardware(self):
        if self.controller.active and not self.demo:
            frame=self.controller.snapshot
            view=next(body for id,title,body in panels(frame,message=self.controller.message,active=True) if id=="telemetry")
            self.message(view); return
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
