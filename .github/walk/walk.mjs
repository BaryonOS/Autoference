import {spawn} from "node:child_process";
import {mkdirSync, writeFileSync} from "node:fs";
import {chromium} from "playwright-core";
const shots = `${process.env.RUNNER_TEMP}/shots`; mkdirSync(shots, {recursive: true});
const app = spawn(process.env.PROGRAM, {stdio: "ignore"});
const pause = ms => new Promise(done => setTimeout(done, ms));
let browser;
for (let i = 0; i < 40 && !browser; i++) { await pause(1000); browser = await chromium.connectOverCDP("http://127.0.0.1:9222").catch(() => null); }
if (!browser) throw new Error("the window did not open");
const page = browser.contexts()[0].pages()[0];
await pause(4000);
const notes = [];
async function look(name) {
  await pause(1500);
  await page.screenshot({path: `${shots}/${name}.png`});
  const seen = await page.evaluate(() => {
    const shown = e => e.checkVisibility() && e.getClientRects().length > 0;
    return {dialog: !!document.querySelector("dialog[open]"),
      controls: [...document.querySelectorAll("button,select,input,a,summary")].filter(shown).map(e => `${e.tagName.toLowerCase()}${e.disabled ? " (off)" : ""}: ${(e.innerText || e.labels?.[0]?.innerText || e.getAttribute("aria-label") || "").trim().slice(0, 90)}`),
      text: document.body.innerText.slice(0, 9000)};
  });
  notes.push(`# ${name}\n${seen.dialog ? "dialog open\n" : ""}${seen.controls.join("\n")}\n---\n${seen.text}\n`);
  writeFileSync(`${shots}/notes.md`, notes.join("\n"));
  // The rest of a long screen, one window at a time.
  const pages = await page.evaluate(() => {
    const scrolls = [...document.querySelectorAll("body *")].filter(e => e.scrollHeight > e.clientHeight + 40 && /auto|scroll/.test(getComputedStyle(e).overflowY));
    const e = scrolls.sort((a, b) => b.clientHeight - a.clientHeight)[0] ?? document.scrollingElement;
    e.dataset.walk = "1"; e.scrollTop = 0; return Math.min(8, Math.ceil(e.scrollHeight / Math.max(e.clientHeight, 1)));
  });
  for (let i = 1; i < pages; i++) {
    await page.evaluate(n => { const e = document.querySelector("[data-walk]"); e.scrollTop = n * (e.clientHeight - 60); }, i);
    await pause(400); await page.screenshot({path: `${shots}/${name}-${i + 1}.png`});
  }
  await page.evaluate(() => { const e = document.querySelector("[data-walk]"); e.scrollTop = 0; delete e.dataset.walk; });
}
await look("app-1-first");
for (const view of ["now", "device", "needs", "runtimes", "knowledge", "participation", "settings"]) {
  await page.locator(`#navigation [data-view="${view}"]`).click({timeout: 5000}).catch(error => notes.push(`# ${view}: ${String(error).slice(0, 300)}\n`));
  await look(`app-2-${view}`);
}
await browser.close(); app.kill();
