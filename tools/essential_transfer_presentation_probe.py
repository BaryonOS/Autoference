"""Isolated U02.2 staging-record presentation fixtures, no application bridge."""
import argparse
import functools
import http.server
import pathlib
import threading

from playwright.sync_api import expect, sync_playwright

ROOT = pathlib.Path(__file__).resolve().parents[1]
HTML = """<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<link rel="stylesheet" href="/style.css"><main><section>
<h2>Staged artifact — synthetic fixture</h2><div id="record"></div>
</section></main></html>"""


def probe(page, url, output):
    page.goto(url + "transfer-fixture.html")
    page.evaluate("""async () => {
      const {renderTransferRecord} = await import("/model-transfer-presentation.js");
      window.renderFixture = (value, language) =>
        renderTransferRecord(document.querySelector("#record"), value, language);
    }""")
    record = page.locator("#record")
    status = record.get_by_role("status")

    def render(value, language="en"):
        page.evaluate("([value, language]) => window.renderFixture(value, language)", [value, language])

    render({"state": "pending", "durable_bytes": "9007199254740992",
            "expected_bytes": "9007199254740993"})
    expect(status).to_contain_text("does not show a running transfer")
    expect(record.locator("dd").nth(0)).to_have_text("9,007,199,254,740,992")
    expect(record.locator("dd").nth(1)).to_have_text("9,007,199,254,740,993")
    progress = record.get_by_role("progressbar", name="Durable artifact checkpoint (not live transfer progress)")
    expect(progress).to_have_attribute("value", "99")
    for width in (320, 768, 1440):
        page.set_viewport_size({"width": width, "height": 700})
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.screenshot(path=str(output / f"transfer-pending-{width}.png"), full_page=True)
    render({"state": "pending", "durable_bytes": "0", "expected_bytes": "100"}, "nl")
    expect(status).to_contain_text("geen actieve overdracht")
    expect(record.get_by_role("progressbar")).to_have_attribute("value", "0")
    render({"state": "verified_bytes", "durable_bytes": "100", "expected_bytes": "100"})
    expect(status).to_contain_text("Installation and current file integrity are not established")
    expect(record.get_by_role("progressbar")).to_have_count(0)
    render({"state": "discarded"})
    expect(status).to_contain_text("Files may still remain")
    expect(record.locator("dd")).to_have_count(0)
    for state, expected in (("missing", "unknown"), ("changed", "Fresh native status"),
                            ("authorization_required", "Fresh native authorization")):
        render({"state": state})
        expect(status).to_contain_text(expected)
        expect(record.get_by_role("progressbar")).to_have_count(0)
    invalid = [
        None, [], {"state": "<img src=x onerror=alert(1)>"},
        {"state": "pending", "durable_bytes": "100", "expected_bytes": "100"},
        {"state": "verified_bytes", "durable_bytes": "99", "expected_bytes": "100"},
        {"state": "pending", "durable_bytes": 1, "expected_bytes": "100"},
        {"state": "pending", "durable_bytes": "01", "expected_bytes": "100"},
        {"state": "pending", "durable_bytes": "0", "expected_bytes": "9223372036854775808"},
        {"state": "pending", "durable_bytes": "0", "expected_bytes": "100", "resume_authorized": True},
        {"state": "discarded", "deleted": True},
    ]
    for row in invalid:
        render(row)
        expect(status).to_have_text("Staging status is unavailable or invalid.")
        expect(record.get_by_role("progressbar")).to_have_count(0)
        expect(record.locator("dd")).to_have_count(0)
    expect(record.locator("img, button, input, select, a")).to_have_count(0)
    assert page.evaluate("!window.__TAURI__ && localStorage.length === 0 && sessionStorage.length === 0")
    print("Staging-record presentation fixtures passed; no app bridge, transfer or file authority.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chromium", help="Path to installed Chromium")
    parser.add_argument("--output", type=pathlib.Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    frontend = ROOT / "essential/frontend"
    if not (frontend / "model-transfer-presentation.js").is_file():
        raise SystemExit("Build the locked TypeScript frontend first")
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(frontend))
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        url = f"http://127.0.0.1:{server.server_port}/"
        try:
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch(executable_path=args.chromium)
                try:
                    page = browser.new_page(viewport={"width": 1440, "height": 700})
                    def route(request):
                        target = request.request.url
                        if target == url + "transfer-fixture.html":
                            request.fulfill(status=200, content_type="text/html", body=HTML)
                        elif target in {url + "model-transfer-presentation.js", url + "style.css"}:
                            request.continue_()
                        else:
                            request.abort()
                    page.route("**/*", route)
                    probe(page, url, args.output)
                finally:
                    browser.close()
        finally:
            server.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
