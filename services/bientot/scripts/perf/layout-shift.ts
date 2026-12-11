// How far the site's pages jump while their fonts arrive (docs/perf/site.md). It renders the pages
// with the service's code (scripts/fonts/pages.ts), opens them in Chromium with the font files held
// back for `--font-delay` ms (400 by default), so the first paint uses the fallback fonts as on a
// first visit, and prints each page's cumulative layout shift (CLS) per viewport, the time of the
// first paint, and the elements that moved most.
// Usage: bun scripts/perf/layout-shift.ts [--font-delay <ms>] [--runs <n>]
// Needs, once per checkout: bun add --no-save playwright && bunx playwright install chromium
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
const { chromium } = require("playwright");

const root = resolve(import.meta.dir, "../..");
const option = (name: string, fallback: number) => {
  const at = process.argv.indexOf(name);
  return at > 0 ? Number(process.argv[at + 1]) : fallback;
};
const delay = option("--font-delay", 400);
const runs = option("--runs", 3);

const PAGES = ["index.html", "en.html", "statistiques-12.html", "aide-afficher-l-icone.html", "help-show-the-icon.html"];
const VIEWPORTS = [
  { name: "phone", width: 375, height: 740 },
  { name: "laptop", width: 1366, height: 768 },
  { name: "desktop", width: 1920, height: 1080 },
];
const ORIGIN = "http://site.test";

const pagesDir = await mkdtemp(join(tmpdir(), "bientot-pages-"));
const render = Bun.spawnSync(["bun", join(root, "scripts/fonts/pages.ts"), root, pagesDir], { stderr: "inherit" });
if (render.exitCode !== 0) throw new Error("pages.ts failed");

const browser = await chromium.launch();
type Shift = { value: number; sources: string[] };
const median = (values: number[]) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)]!;
let worst = 0;
for (const name of PAGES) {
  for (const viewport of VIEWPORTS) {
    const cls: number[] = [];
    const fcp: number[] = [];
    let sources: string[] = [];
    for (let run = 0; run < runs; run++) {
      const context = await browser.newContext({ viewport, deviceScaleFactor: 1 });
      const page = await context.newPage();
      await page.addInitScript(() => {
        const w = window as unknown as { shifts: Shift[] };
        w.shifts = [];
        new PerformanceObserver((list) => {
          for (const e of list.getEntries() as any[]) {
            if (e.hadRecentInput) continue;
            const sources = (e.sources ?? []).map((s: any) => {
              const n = s.node as Element | null;
              const label = n ? `${n.nodeName.toLowerCase()}${n instanceof Element && n.className && typeof n.className === "string" ? "." + n.className.trim().split(/\s+/).join(".") : ""}` : "?";
              return `${label} ${Math.round(s.previousRect.y)}→${Math.round(s.currentRect.y)}`;
            });
            w.shifts.push({ value: e.value, sources });
          }
        }).observe({ type: "layout-shift", buffered: true });
      });
      await page.route("**/*", async (route: any) => {
        const url = new URL(route.request().url());
        if (url.origin !== ORIGIN) return route.abort();
        const font = url.pathname.startsWith("/fonts/");
        const file = font ? join(root, "site", url.pathname) : join(pagesDir, url.pathname);
        const body = Bun.file(file);
        if (!(await body.exists())) return route.fulfill({ status: 404, body: "" });
        if (font) await Bun.sleep(delay);
        return route.fulfill({ status: 200, body: Buffer.from(await body.arrayBuffer()), contentType: font ? "font/woff2" : "text/html; charset=utf-8" });
      });
      await page.goto(`${ORIGIN}/${name}`, { waitUntil: "load" });
      await page.evaluate(() => document.fonts.ready);
      await page.waitForTimeout(300);
      const result: { shifts: Shift[]; fcp: number } = await page.evaluate(() => ({
        shifts: (window as unknown as { shifts: Shift[] }).shifts,
        fcp: performance.getEntriesByName("first-contentful-paint")[0]?.startTime ?? NaN,
      }));
      cls.push(result.shifts.reduce((sum, s) => sum + s.value, 0));
      fcp.push(result.fcp);
      const largest = result.shifts.sort((a, b) => b.value - a.value)[0];
      sources = largest ? largest.sources.slice(0, 3) : [];
      await context.close();
    }
    worst = Math.max(worst, median(cls));
    console.log(
      `${name.padEnd(28)} ${viewport.name.padEnd(7)} CLS ${median(cls).toFixed(4)} (${cls.map((c) => c.toFixed(4)).join(" ")})  FCP ${Math.round(median(fcp))} ms  ${sources.join(", ")}`,
    );
  }
}
await browser.close();
await rm(pagesDir, { recursive: true });
console.log(`worst median CLS ${worst.toFixed(4)} (font delay ${delay} ms, ${runs} runs)`);
