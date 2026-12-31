import os, sys, time
sys.path.insert(0, "tools")
import essential_native_onboarding_probe as p
with p.app(sys.argv[1], dict(os.environ)):
    time.sleep(5)
    p.activate("Settings")
    time.sleep(2)
    seen = {t for n in p.nodes(p.root()) for t in p.content(n) if "icence" in t or "LICENCE" in t}
    for text in sorted(seen):
        print("TRIAL shown", repr(text))
