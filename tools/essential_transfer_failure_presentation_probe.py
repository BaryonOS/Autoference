#!/usr/bin/env python3
"""Isolated staging failure presentation; no application IPC or transfer."""
import argparse
import pathlib
from playwright.sync_api import sync_playwright

ROOT = pathlib.Path(__file__).resolve().parents[1]
MODULE = ROOT / "essential/frontend/model-transfer-failure-presentation.js"
STATES = {
    "invalid_manifest": [
        "The model file plan is invalid. A new verified plan is needed.",
        "Het modelbestandsplan is ongeldig. Een nieuw geverifieerd plan is nodig."
    ],
    "authorization_required": [
        "Fresh native authorization is required. No transfer permission is established.",
        "Nieuwe native toestemming is nodig. Er is geen overdrachtstoestemming vastgesteld."
    ],
    "storage_unknown": [
        "Available storage is unknown. A new native storage check is needed.",
        "De beschikbare opslagruimte is onbekend. Een nieuwe native opslagcontrole is nodig."
    ],
    "insufficient_storage": [
        "Available space or the approved storage budget is insufficient. Review the required size and storage budget before requesting a fresh check.",
        "De beschikbare ruimte of het goedgekeurde opslagbudget is onvoldoende. Controleer de benodigde omvang en het opslagbudget voordat je een nieuwe controle aanvraagt."
    ],
    "invalid_staging_file": [
        "The staging file is invalid. Ownership and recovery must be verified before any further action.",
        "Het voorbereide bestand is ongeldig. Eigendom en herstel moeten voor een volgende actie worden geverifieerd."
    ],
    "resume_mismatch": [
        "The resume checkpoint does not match the retained file or plan. Safe resume has not been established.",
        "Het hervattingscheckpoint komt niet overeen met het bewaarde bestand of plan. Veilig hervatten is niet vastgesteld."
    ],
    "checkpoint_rejected": [
        "The durable checkpoint was rejected. Further staging stopped; retained bytes need fresh verification.",
        "Het duurzame checkpoint is geweigerd. De verdere voorbereiding is gestopt; bewaarde bytes moeten opnieuw worden geverifieerd."
    ],
    "source_length_mismatch": [
        "The received length does not match the expected file. Installation is not established.",
        "De ontvangen lengte wijkt af van het verwachte bestand. Installatie is niet vastgesteld."
    ],
    "hash_mismatch": [
        "The file digest does not match the expected content. Installation is not established.",
        "De bestandsdigest komt niet overeen met de verwachte inhoud. Installatie is niet vastgesteld."
    ],
    "changed": [
        "The file or staging state changed. A fresh native observation is required.",
        "Het bestand of de voorbereidingsstatus is gewijzigd. Een nieuwe native waarneming is nodig."
    ],
    "cancelled": [
        "Staging reported cancellation. Retained bytes and safe resume are not established.",
        "De voorbereiding meldt annulering. Bewaarde bytes en veilig hervatten zijn niet vastgesteld."
    ],
    "deadline": [
        "The staging deadline was reached. A new native check is needed before continuing.",
        "De voorbereidingstermijn is bereikt. Een nieuwe native controle is nodig voordat je verdergaat."
    ],
    "unavailable": [
        "Transfer failure information is unavailable or invalid. No safe next action is established.",
        "Informatie over de overdrachtsfout is niet beschikbaar of ongeldig. Er is geen veilige vervolgactie vastgesteld."
    ]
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
                    '<main><h1>Transfer failure fixture</h1><div id="status"></div></main>'
                    '<script type="module">import {renderTransferFailure} from "/view.js";'
                    'window.renderFixture=(raw,language)=>renderTransferFailure(document.querySelector("#status"),raw,language);</script>'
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
                    {"state": "insufficient_storage", "execution_authorized": True},
                    {"state": "resume_mismatch", "path": "/private"}, {"state": "constructor"},
                    {"state": 1}]:
            render(raw, "en", "unavailable or invalid")
            assert page.locator("img").count() == 0
        for width in (320, 768, 1440):
            page.set_viewport_size({"width": width, "height": 720})
            for lang in ("en", "nl"):
                page.evaluate("(lang) => document.documentElement.lang=lang", lang)
                render({"state": "insufficient_storage"}, lang, STATES["insufficient_storage"][lang == "nl"])
                assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
                page.screenshot(path=str(args.output / f"transfer-refused-{lang}-{width}.png"))
        browser.close()
    print("Bilingual transfer failure fixtures and negative tests passed; no action or authority.")


if __name__ == "__main__":
    main()
