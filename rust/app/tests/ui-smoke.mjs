// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
// UI smoke test: every tab at 360/412/768/1366 px, online and offline, with a mocked
// Tauri bridge. Fails on console errors or horizontal overflow. Screenshots → $SHOTS.
import { chromium } from "playwright";
import { createServer } from "node:http";
import { readFile, mkdir } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../ui/", import.meta.url));
const shots = process.env.SHOTS || "ui-shots";
await mkdir(shots, { recursive: true });
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".png": "image/png" };
const server = createServer(async (req, res) => {
  const path = normalize(decodeURIComponent(new URL(req.url, "http://x").pathname)).replace(/^\/+/, "") || "index.html";
  try {
    res.writeHead(200, { "content-type": types[extname(path)] || "application/octet-stream" });
    res.end(await readFile(join(root, path)));
  } catch { res.writeHead(404); res.end(); }
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}/`;

// Test fixtures only — never shipped in the app bundle.
const mock = ({ lang, firstRun }) => {
  const jobs = [
    { id: "a", url: "https://example.com/ubuntu-24.04-desktop-amd64.iso", display_url: "https://example.com/ubuntu-24.04-desktop-amd64.iso", filename: "ubuntu-24.04-desktop-amd64.iso", dir: "/d", path: null, category: "Archives", state: "downloading", total: 6114656256, downloaded: 2400000000, speed_bps: 12500000, eta_secs: 296, error: null, sha256: null, connections: 8, resumable: true },
    { id: "b", url: "https://example.com/a-very-long-file-name-that-should-be-truncated-nicely-on-small-phones-report-2026.pdf", display_url: "https://example.com/a-very-long-file-name-that-should-be-truncated-nicely-on-small-phones-report-2026.pdf", filename: "a-very-long-file-name-that-should-be-truncated-nicely-on-small-phones-report-2026.pdf", dir: "/d", path: "/d/x.pdf", category: "Documents", state: "completed", total: 1048576, downloaded: 1048576, speed_bps: 0, eta_secs: null, error: null, sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", connections: 2, resumable: true },
    { id: "c", url: "https://example.com/x.zip", display_url: "https://example.com/x.zip", filename: "x.zip", dir: "/d", path: null, category: "Archives", state: "failed", total: null, downloaded: 0, speed_bps: 0, eta_secs: null, error: "HTTP status 404", sha256: null, connections: 0, resumable: false },
  ];
  let settings = { language: lang, theme: "dark", max_concurrent: 3, segments: 8, speed_limit_bps: 0, download_directory: "", update_checks: false, update_skip_version: "", clipboard_monitor: false, reduce_motion: false, first_run: firstRun, schedule_start_at: "", schedule_stop_at: "", retries: 5, timeout_secs: 30, proxy: "", user_agent: "", category_subfolders: false, category_rules: {}, site_headers: {}, notify_on_complete: true };
  const handlers = {
    app_info: () => ({ name: "KRB DOWNLOADER", version: "0.9.0-beta.1", data_dir: "/home/u/.local/share/KRB DOWNLOADER", migrated_from_v0: [], os: "linux" }),
    get_settings: () => settings,
    save_settings: (a) => (settings = a.settings),
    list_jobs: () => jobs,
    default_download_dir: () => "/home/u/Downloads",
    cookie_count: () => 0,
    history: () => jobs.filter((j) => j.state === "completed").map((j) => ({ ...j, total_bytes: j.total, downloaded_bytes: j.downloaded, created_at: "2026-12-30 10:00:00", completed_at: "2026-12-30 10:01:00" })),
    check_url: (a) => a.url,
    handoff_status: () => false,
  };
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => { const h = handlers[cmd]; if (!h) throw new Error(`unmocked ${cmd}`); return h(args || {}); } },
    event: { listen: async () => () => {} },
    dialog: { open: async () => null },
  };
};

const sizes = [[360, 740], [412, 915], [768, 1024], [1366, 768]];
const failures = [];
const browser = await chromium.launch();
for (const [w, h] of sizes) {
  for (const offline of [false, true]) {
    const ctx = await browser.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: 1 });
    const page = await ctx.newPage();
    const errors = [];
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.addInitScript(mock, { lang: "ne", firstRun: false });
    await page.goto(base);
    await page.waitForSelector(".job");
    if (offline) { await ctx.setOffline(true); await page.evaluate(() => window.dispatchEvent(new Event("offline"))); }
    for (const tab of ["downloads", "history", "settings", "about"]) {
      await page.click(`.tabs [data-tab=${tab}]`);
      await page.waitForTimeout(150);
      const { sw, iw } = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, iw: window.innerWidth }));
      if (sw > iw) failures.push(`${w}x${h} ${tab}${offline ? " offline" : ""}: horizontal overflow ${sw} > ${iw}`);
      if (!offline) await page.screenshot({ path: `${shots}/${w}x${h}-${tab}.png`, fullPage: true });
    }
    if (offline && !(await page.isVisible("#net"))) failures.push(`${w}x${h}: offline notice not shown`);
    if (errors.length) failures.push(`${w}x${h}${offline ? " offline" : ""}: console errors: ${errors.join(" | ")}`);
    await ctx.close();
  }
}
// First run + language switch + English/Hindi render.
for (const lang of ["en", "hi"]) {
  const ctx = await browser.newContext({ viewport: { width: 412, height: 915 } });
  const page = await ctx.newPage();
  await page.addInitScript(mock, { lang, firstRun: true });
  await page.goto(base);
  await page.waitForSelector("#welcome[open]");
  await page.screenshot({ path: `${shots}/welcome-${lang}.png` });
  await ctx.close();
}
await browser.close();
server.close();
if (failures.length) { console.error(failures.join("\n")); process.exit(1); }
console.log(`UI smoke OK: ${sizes.length} sizes × 4 tabs × online/offline, no overflow, no console errors`);
