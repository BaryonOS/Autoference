"""Versioned presentation values; no inference, scheduler, safety or storage writes."""
from collections import deque
from dataclasses import dataclass
from importlib.resources import files
import json
import math
import unicodedata

SCHEMA = 1
MAX_EVENT_BYTES = 32768
MAX_EVENTS = 128
KINDS = frozenset({
    "session", "phase", "experiment", "progress", "performance", "telemetry",
    "strategy", "validation", "event", "session_end",
})
TOKENS = json.loads(files("orbitaal_tui").joinpath("tokens.json").read_text(encoding="utf-8"))

# Neutral state marks. Text remains mandatory; place hues are not status hues.
STATUS = {
    "running": ("○", "o", "Running"), "complete": ("✓", "+", "Complete"),
    "ok": ("✓", "+", "Executed"), "qualified": ("✓", "+", "Qualified"),
    "warning": ("△", "!", "Warning"), "failed": ("■", "!", "Failed"),
    "blocked": ("■", "!", "Blocked"), "unsafe": ("■", "!", "Safety stopped"),
    "stopped": ("■", "!", "Stopped"), "interrupted": ("‖", "||", "Interrupted"),
    "abandoned": ("‖", "||", "Abandoned"), "incomplete": ("◌", "?", "Incomplete"),
    "partial": ("◌", "?", "Partial"), "pending": ("·", ".", "Pending"),
    "completed": ("✓", "+", "Completed"), "plan_only": ("✓", "+", "Inspection only"),
    "safety_stop": ("■", "!", "Safety stopped"), "ok_unverified": ("◌", "?", "Execution unverified"),
    "skipped": ("◌", "-", "Skipped"), "timeout": ("■", "!", "Timed out"),
}
PLACES = {
    "device": ("●", "*", "This device"), "nas": ("⊙", "o", "NAS"),
    "internet": ("○", "o", "Internet"),
}

def safe_text(value, limit=500):
    """Bound and strip control/format characters before terminal presentation."""
    return "".join(ch if unicodedata.category(ch)[0] != "C" else " "
                   for ch in str(value)[:limit])

def safe_lines(value, limit=16000):
    """Preserve intentional line breaks, never embedded terminal controls."""
    return "\n".join(safe_text(line, limit) for line in str(value)[:limit].split("\n"))

def status_label(value, ascii_only=False):
    key = safe_text(value, 80)
    glyph, ascii_glyph, label = STATUS.get(key, ("?", "?", key or "Not observed"))
    return (ascii_glyph if ascii_only else glyph) + " " + label

@dataclass(frozen=True)
class Preferences:
    theme: str = "dark"
    neutral: bool = False
    compact: bool = False
    motion: str = "off"
    ascii_only: bool = False

    def __post_init__(self):
        if self.theme not in TOKENS["themes"] or self.motion not in {"full", "reduced", "off"}:
            raise ValueError("Unsupported presentation preference")

    def palette(self):
        base = dict(TOKENS["themes"][self.theme])
        neutral = base.pop("neutral")
        if self.neutral:
            base.update(neutral)
        return base

    def duration(self, name):
        # No animation is required for input or progress.
        return TOKENS["motion_ms"][name] if self.motion == "full" else 0

def budget_fraction(done, total):
    """Only a measured numerator and valid denominator permit determinate progress."""
    if type(done) not in (int, float) or type(total) not in (int, float):
        return None
    if not (math.isfinite(done) and math.isfinite(total) and 0 <= done <= total and total > 0):
        return None
    return done / total

@dataclass(frozen=True)
class Event:
    session: str
    sequence: int
    kind: str
    payload: dict
    synthetic: bool
    schema: int = SCHEMA

    def __post_init__(self):
        if type(self.schema) is not int or self.schema != SCHEMA:
            raise ValueError("Unknown event schema")
        if not isinstance(self.session, str) or not 1 <= len(self.session) <= 128:
            raise ValueError("Invalid session identity")
        if type(self.sequence) is not int or self.sequence < 0:
            raise ValueError("Invalid event sequence")
        if not isinstance(self.kind, str) or self.kind not in KINDS or type(self.synthetic) is not bool:
            raise ValueError("Invalid event kind or provenance")
        if not isinstance(self.payload, dict):
            raise ValueError("Invalid payload")
        try:
            raw = json.dumps(self.payload, allow_nan=False, ensure_ascii=True)
        except (TypeError, ValueError, RecursionError) as exc:
            raise ValueError("Invalid JSON payload") from exc
        if len(raw.encode("utf-8")) > MAX_EVENT_BYTES:
            raise ValueError("Oversized presentation payload")
        # Detach the event from producer-owned mutable structures.
        object.__setattr__(self, "payload", json.loads(raw))

    @classmethod
    def from_line(cls, line):
        if not isinstance(line, bytes) or len(line) > MAX_EVENT_BYTES:
            raise ValueError("Invalid or oversized event line")
        try:
            value = json.loads(line)
            if not isinstance(value, dict) or set(value) != {"schema", "session", "sequence", "kind", "payload", "synthetic"}:
                raise ValueError("Invalid event envelope")
            return cls(**value)
        except (TypeError, RecursionError, UnicodeError) as exc:
            raise ValueError("Invalid event envelope") from exc

class Projection:
    """Bounded, single-consumer replay projection; not an authoritative record."""
    def __init__(self):
        self.session = None
        self.synthetic = None
        self.sequence = -1
        self.gaps = 0
        self.latest = {}
        self.recent = deque(maxlen=MAX_EVENTS)

    def apply(self, event):
        if not isinstance(event, Event):
            raise TypeError("Expected Event")
        if self.session is None:
            self.session, self.synthetic = event.session, event.synthetic
        if event.session != self.session or event.synthetic != self.synthetic:
            raise ValueError("Cannot mix session identities or provenance")
        if event.sequence <= self.sequence:
            return False
        if self.sequence >= 0:
            self.gaps += event.sequence - self.sequence - 1
        self.sequence = event.sequence
        # Copy again because frozen dataclass does not freeze nested JSON.
        payload = json.loads(json.dumps(event.payload, allow_nan=False))
        self.latest[event.kind] = payload
        self.recent.append((event.sequence, event.kind, payload))
        return True
