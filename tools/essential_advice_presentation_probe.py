#!/usr/bin/env python3
"""Isolated U02.3 advice observation fixtures, never qualified workload evidence."""
import argparse
import copy
import pathlib
from playwright.sync_api import sync_playwright
ROOT = pathlib.Path(__file__).resolve().parents[1]
MODULE = ROOT / "essential/frontend/model-advice-presentation.js"

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--chromium", required=True)
    parser.add_argument("--output", type=pathlib.Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    source = MODULE.read_text(encoding="utf-8")
    evidence = {"installed": True, "host_bytes": "9007199254740993",
        "accelerator_bytes": "0", "additional_disk_bytes": "10",
        "throughput_milli": ["12001", "14500"], "quality_bp": ["8000", "8100"],
        "model_sha256": "a"*64, "runtime_sha256": "b"*64,
        "assessment_sha256": "c"*64, "comparison_scope_sha256": "d"*64}
    observed = {"state":"observed", "reason":"installed_reuse", "selected":0,
        "candidates":[{"index":0,"assessment":"eligible","evidence":evidence},
            {"index":1,"assessment":"eligible","evidence":dict(evidence,installed=False)},
            {"index":2,"assessment":"missing_evidence","evidence":None}]}
    abstain = {"state":"observed","reason":"no_eligible_evidence","selected":None,
        "candidates":[{"index":0,"assessment":"missing_evidence","evidence":None}]}
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=args.chromium,headless=True)
        page = browser.new_page()
        def route(request):
            if request.request.url=="http://fixture.invalid/":
                request.fulfill(content_type="text/html",body=(
                    '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width">'
                    '<style>body{font:16px/1.5 system-ui;margin:16px}main{max-width:760px;margin:auto;padding:16px;box-sizing:border-box;overflow-wrap:anywhere}p{margin:6px 0}li{margin:16px 0}</style>'
                    '<main><h1>Model advice fixture (synthetic)</h1><div id="view"></div></main>'
                    '<script type="module">import {renderModelAdvice} from "/view.js";'
                    'window.renderFixture=(raw,language)=>renderModelAdvice(document.querySelector("#view"),raw,language);</script>'))
            elif request.request.url=="http://fixture.invalid/view.js":
                request.fulfill(content_type="text/javascript",body=source)
            else:
                request.abort()
        page.route("**/*",route)
        page.goto("http://fixture.invalid/")
        page.wait_for_function("typeof window.renderFixture === 'function'")
        view=page.locator("#view")
        def render(raw,language):
            page.evaluate("([raw,lang])=>{document.documentElement.lang=lang;window.renderFixture(raw,lang)}",[raw,language])
            assert page.locator("button,input,select,a,form,progress").count()==0
            assert page.evaluate("localStorage.length===0&&sessionStorage.length===0&&!window.__TAURI__")
        render(observed,"en")
        assert "Advised candidate 1" in view.inner_text()
        assert "9,007,199,254,740,993" in view.inner_text()
        assert "12.001 – 14.500" in view.inner_text()
        assert "80.00 – 81.00" in view.inner_text()
        assert view.locator("li").count() == len(observed["candidates"])
        missing = view.locator("li").nth(2)
        assert missing.locator("details").count() == 0
        summary=view.locator("summary").first
        summary.focus()
        page.keyboard.press("Enter")
        assert view.locator("details").first.evaluate("(e)=>e.open")
        assert "c"*64 in view.locator("details").first.inner_text()
        unavailable = {
            "en": "unavailable or invalid",
            "nl": "niet beschikbaar of ongeldig",
        }
        only_eligible = dict(observed, reason="only_eligible", selected=0, candidates=[
            {"index": 0, "assessment": "eligible", "evidence": dict(evidence, installed=False)},
            {"index": 1, "assessment": "missing_evidence", "evidence": None},
        ])
        uninstalled = [
            dict(observed["candidates"][0], evidence=dict(evidence, installed=False)),
            observed["candidates"][1],
        ]
        dominance = dict(observed, reason="priority_dominance", candidates=[
            dict(uninstalled[0], evidence=dict(
                uninstalled[0]["evidence"], throughput_milli=["16000", "17000"],
                quality_bp=["8200", "8300"],
            )),
            uninstalled[1],
        ])
        ambiguous = dict(observed, reason="ambiguous_comparison", selected=None, candidates=uninstalled)
        conflicting_reasons = [
            dict(only_eligible, reason="priority_dominance"),
            dict(observed, reason="priority_dominance"),
            dict(observed, reason="ambiguous_comparison", selected=None),
            dict(dominance, selected=1, candidates=[
                dict(dominance["candidates"][0], evidence=evidence),
                dominance["candidates"][1],
                {"index": 2, "assessment": "eligible", "evidence": evidence},
            ]),
            dict(observed, reason="only_eligible"),
            dict(observed, selected=1),
            dict(only_eligible, reason="installed_reuse", candidates=[observed["candidates"][0]]),
            dict(observed, candidates=[
                observed["candidates"][0], dict(observed["candidates"][1], evidence=evidence),
            ]),
        ]
        for lang, unavailable_text in unavailable.items():
            advised = "Geadviseerde kandidaat 1" if lang == "nl" else "Advised candidate 1"
            for raw in conflicting_reasons:
                render(raw, lang)
                assert unavailable_text in view.get_by_role("status").inner_text(), raw
                assert view.locator("li,details").count() == 0
            for valid in (only_eligible, observed, dominance):
                render(valid, lang)
                assert advised in view.inner_text()
            render(ambiguous, lang)
            assert view.locator("li").count() == 2
            assert advised not in view.inner_text()
        render(abstain,"en")
        assert "No recommendation" in view.inner_text()
        assert view.locator("details").count()==0 and "Throughput" not in view.inner_text()
        malformed=[None,[],{},dict(observed,selected=2),dict(observed,execution_authorized=True),
            dict(observed,reason="<img src=x onerror=alert(1)>"),dict(observed,reason="no_eligible_evidence")]
        # Isolate the invalid type using an integer JavaScript represents exactly.
        for field,value in [("host_bytes",9007199254740991),("quality_bp",["8000","10001"]),
                            ("throughput_milli",["14500","12001"]),("model_sha256","<img src=x>"),
                            ("host_bytes","18446744073709551616")]:
            bad=copy.deepcopy(observed)
            bad["candidates"][0]["evidence"][field]=value
            malformed.append(bad)
        bad=copy.deepcopy(observed)
        bad["candidates"][2]["evidence"]=evidence
        malformed.append(bad)
        for raw in malformed:
            render(raw,"en")
            assert "unavailable or invalid" in view.inner_text()
            assert view.locator("li,details,img").count()==0
        for width in (320,768,1440):
            page.set_viewport_size({"width":width,"height":720})
            for lang in ("en","nl"):
                render(observed,lang)
                assert ("Geadviseerde kandidaat 1" if lang=="nl" else "Advised candidate 1") in view.inner_text()
                assert ("12,001 – 14,500" if lang=="nl" else "12.001 – 14.500") in view.inner_text()
                expected_assessment = "Bewijs ontbreekt" if lang == "nl" else "Evidence missing"
                assert missing.locator("p").inner_text() == expected_assessment
                view.locator("summary").first.click()
                assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
                page.screenshot(path=str(args.output / f"advice-{lang}-{width}.png"),full_page=True)
                if width == 320:
                    render(conflicting_reasons[0], lang)
                    assert unavailable[lang] in view.get_by_role("status").inner_text()
                    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
                    page.screenshot(path=str(args.output / f"advice-unavailable-{lang}-{width}.png"),full_page=True)
        browser.close()
    print("Bilingual native-advice observation fixtures passed; no selection or authority.")

if __name__=="__main__":
    main()
