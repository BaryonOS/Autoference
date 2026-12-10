#!/usr/bin/env python3
"""Isolated browser fixture for the U02.2 publication recovery view.

No application IPC, file access from the renderer, real publication or model.
"""
import argparse
import pathlib
import tempfile
from playwright.sync_api import sync_playwright

ROOT = pathlib.Path(__file__).resolve().parents[1]
MODULE = ROOT / "essential/frontend/model-publication-presentation.js"
STATES = {
    "source_observed": ("Publication is not recorded", "Publicatie is niet geregistreerd"),
    "destination_observed": ("publication is not recorded", "publicatie is niet geregistreerd"),
    "recorded_and_observed": ("execution readiness are not established", "gereedheid voor uitvoering zijn niet vastgesteld"),
    "blocked": ("No safe recovery action", "geen veilige herstelactie"),
    "missing": ("Installation and recovery status are unknown", "installatie- en herstelstatus zijn onbekend"),
    "authorization_required": ("Fresh native authorization", "Nieuwe native toestemming"),
    "changed": ("A fresh native observation", "Een nieuwe native waarneming"),
    "unavailable": ("unavailable or invalid", "niet beschikbaar of ongeldig"),
}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--chromium", required=True)
    parser.add_argument("--output", type=pathlib.Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    source = MODULE.read_text(encoding="utf-8")
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=args.chromium, headless=True)
        page = browser.new_page()
        def route(request):
            if request.request.url == "http://fixture.invalid/":
                request.fulfill(content_type="text/html", body=(
                    '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width">'
                    '<style>body{font:16px/1.5 system-ui;margin:16px}main{max-width:680px;margin:auto;padding:16px;border:1px solid #667;box-sizing:border-box;overflow-wrap:anywhere}</style>'
                    '<main><h1>Publication recovery fixture</h1><div id="status"></div></main>'
                    '<script type="module">import {renderPublicationRecovery} from "/view.js";'
                    'window.renderFixture=(raw,language)=>renderPublicationRecovery(document.querySelector("#status"),raw,language);</script>'
                ))
            elif request.request.url == "http://fixture.invalid/view.js":
                request.fulfill(content_type="text/javascript", body=source)
            else:
                request.abort()
        page.route("**/*", route)
        page.goto("http://fixture.invalid/")
        page.wait_for_function("typeof window.renderFixture === 'function'")
        status = page.get_by_role("status")
        def render(raw, language, expected):
            page.evaluate("([raw,lang]) => window.renderFixture(raw,lang)", [raw, language])
            assert expected in status.inner_text(), (raw, language, status.inner_text())
            assert page.locator("button,input,select,a,form,progress").count() == 0
            assert page.evaluate("localStorage.length === 0 && sessionStorage.length === 0 && !window.__TAURI__")
        for state, messages in STATES.items():
            for i, lang in enumerate(("en", "nl")):
                render({"state": state}, lang, messages[i])
        for raw in [None, [], {}, {"state": "<img src=x onerror=alert(1)>"},
                    {"state": "recorded_and_observed", "execution_authorized": True},
                    {"state": "source_observed", "path": "/private"}, {"state": "constructor"},
                    {"state": 1}]:
            render(raw, "en", "unavailable or invalid")
            assert page.locator("img").count() == 0
        for width in (320, 768, 1440):
            page.set_viewport_size({"width": width, "height": 720})
            for lang in ("en", "nl"):
                page.evaluate("(lang) => document.documentElement.lang=lang", lang)
                render({"state": "recorded_and_observed"}, lang, STATES["recorded_and_observed"][lang == "nl"])
                assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
                page.screenshot(path=str(args.output / f"publication-observed-{lang}-{width}.png"))
        browser.close()
    print("Bilingual publication recovery fixture and negative tests passed; no action or authority.")


if __name__ == "__main__":
    main()
