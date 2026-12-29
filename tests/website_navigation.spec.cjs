// Run offline with Playwright Test against the generated site.
const { test, expect } = require("@playwright/test");
const path = require("node:path");

const root = path.resolve(__dirname, "../website/public");
const origin = "https://autoference.baryonos.org";

test.beforeEach(async ({ page }) => {
  await page.route("**/*", route => {
    const url = new URL(route.request().url());
    const file = path.resolve(root, "." + url.pathname, url.pathname.endsWith("/") ? "index.html" : "");
    if (url.origin !== origin || !file.startsWith(root + path.sep)) return route.abort();
    return route.fulfill({ path: file });
  });
});

test("an enlarged header keeps every primary link in view", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 });
  await page.goto(origin + "/fr/");
  await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
  const primary = page.locator("header nav > ul:first-child a");
  await expect(primary).toHaveCount(4);
  expect(await primary.evaluateAll(links => links.every(link => {
    const rect = link.getBoundingClientRect();
    return rect.left >= 0 && rect.right <= innerWidth && rect.height >= 44;
  }))).toBe(true);
});

test("a deferred dialog close does not undo the Tab following Escape", async ({ page }) => {
  await page.goto(origin + "/");
  const opener = page.locator(".enlarge").first();
  const next = page.locator("#results a").first();
  await opener.focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("dialog[open] .design-scroll")).toBeFocused();
  // Hold just the notification so the browser always handles Tab before it arrives.
  await page.evaluate(() => {
    const dialog = document.querySelector("dialog[open]");
    window.deferredClose = new Promise(resolve => {
      dialog.addEventListener("close", event => {
        event.stopImmediatePropagation();
        resolve();
      }, { capture: true, once: true });
    });
  });
  await page.keyboard.press("Escape");
  await expect(opener).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(next).toBeFocused();
  await page.evaluate(async () => {
    await window.deferredClose;
    document.querySelector("dialog").dispatchEvent(new Event("close"));
  });
  await expect(next).toBeFocused();
});

test.describe("system preferences while reading a design", () => {
  test.use({ hasTouch: true, colorScheme: "light", reducedMotion: "no-preference" });

  for (const width of [390, 1440]) {
    test(`keep the open design and scroll position at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.goto(origin + "/nl/");
      const opener = page.locator(".enlarge").first();
      await opener.tap();
      const viewport = page.locator("dialog[open] .design-scroll");
      await expect(viewport).toBeFocused();
      const image = viewport.locator("img");
      const loaded = () => image.evaluate(img => img.complete && img.naturalWidth ? img.currentSrc : "");
      await expect.poll(loaded).toMatch(/-licht\.png$/);
      const light = await loaded();
      await viewport.evaluate(el => el.scrollTo(0, 100));
      const position = await viewport.evaluate(el => el.scrollTop);
      expect(position).toBeGreaterThan(0);

      await page.emulateMedia({ colorScheme: "dark", reducedMotion: "reduce" });
      await expect.poll(loaded).toBe(light.replace("-licht.png", "-donker.png"));
      await expect(viewport).toHaveJSProperty("scrollTop", position);
      await expect(viewport).toBeFocused();
      await page.keyboard.press("Escape");
      await expect(opener).toBeFocused();
    });
  }
});

test.describe("reading a design without scripts", () => {
  test.use({ javaScriptEnabled: false });

  test("the enlargement link opens the original image by keyboard", async ({ page }) => {
    await page.goto(origin + "/nl/");
    const figure = page.locator("figure").first();
    const image = await figure.locator("img").getAttribute("src");
    const link = figure.locator(".enlarge");
    await expect(link).toBeVisible();
    await link.press("Enter");
    await expect(page).toHaveURL(origin + image);
  });
});

test.describe("platform links when switching language", () => {
  test.use({ locale: "nl-NL" });

  test("the focus ring fits when suggesting and dismissing a language", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 640 });
    await page.goto(origin + "/");
    await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
    const menu = page.locator(".language-menu summary");
    await menu.focus();
    for (const [key, target] of [["Tab", ".offer a"], ["Tab", ".offer button"], ["Enter", ".language-menu summary"]]) {
      await page.keyboard.press(key);
      const control = page.locator(target);
      await expect(control).toBeFocused();
      expect(await control.evaluate(element => {
        const rect = element.getBoundingClientRect();
        const style = getComputedStyle(element);
        const ring = parseFloat(style.outlineWidth) + parseFloat(style.outlineOffset);
        return ring > 0 && rect.top >= ring && rect.bottom + ring <= innerHeight;
      }), target).toBe(true);
    }
  });

  test("the menu, footer and language offer follow the selected section", async ({ page }) => {
    await page.goto(origin + "/hardware/#linux");
    const links = page.locator('a[hreflang="nl"]');
    await expect(links).toHaveCount(3);
    for (const section of ["linux", "windows", "macos"]) {
      if (section !== "linux") await page.locator(`a[href="#${section}"]`).click();
      for (const link of await links.all()) {
        await expect(link).toHaveJSProperty("href", origin + "/nl/hardware/#" + section);
      }
    }
    await page.locator(".offer a").click();
    await expect(page).toHaveURL(origin + "/nl/hardware/#macos");
    await expect(page.locator("#macos")).toBeInViewport();
  });
});
