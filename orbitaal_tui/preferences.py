"""Local-only presentation preferences, never research parameters."""
from dataclasses import asdict
import json
import os
from pathlib import Path
import tempfile

from .core import Preferences

def default_preferences():
    return Preferences(motion="full")

def preference_file():
    root=Path(os.environ.get("XDG_CONFIG_HOME") or Path.home()/".config")
    return root/"autoference"/"orbitaal.json"

def load_preferences(path):
    if path is None: return default_preferences()
    try:
        with Path(path).open("rb") as handle: raw=handle.read(8193)
        if len(raw)>8192: return default_preferences()
        value=json.loads(raw)
        if not isinstance(value,dict) or value.pop("schema",None)!=1: return default_preferences()
        if set(value)!=set(asdict(Preferences())): return default_preferences()
        if any(type(value[k]) is not bool for k in ("neutral","compact","ascii_only")): return default_preferences()
        return Preferences(**value)
    except (OSError,ValueError,TypeError,KeyError):
        return default_preferences()

def save_preferences(path,prefs):
    path=Path(path);path.parent.mkdir(mode=0o700,parents=True,exist_ok=True)
    name=None
    try:
        with tempfile.NamedTemporaryFile(mode="w",dir=path.parent,prefix=".orbitaal-",encoding="utf-8",delete=False) as handle:
            name=handle.name
            json.dump({"schema":1,**asdict(prefs)},handle,sort_keys=True)
            handle.write("\n")
        os.replace(name,path);name=None
    finally:
        if name is not None:
            try: os.unlink(name)
            except OSError: pass
