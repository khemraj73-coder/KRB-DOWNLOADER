// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai
// Run with: node web/engine.test.mjs  (plain assert, no dependencies)
import assert from "node:assert/strict";
import { Download, filenameFromDisposition, filenameFromUrl, formatBytes, formatEta, parseContentRange, parseUrl, redactUrl, safeFilename, windowSpeed } from "./engine.js";

assert.equal(formatBytes(0), "0 B"); assert.equal(formatBytes(1536), "1.5 KB"); assert.equal(formatBytes(-1), "—");
assert.equal(formatEta(75), "1m 15s"); assert.equal(formatEta(NaN), "—"); assert.equal(formatEta(3700), "1h 1m");
assert.equal(safeFilename("a/b:c.txt"), "a_b_c.txt"); assert.equal(safeFilename("CON.txt"), "_CON.txt"); assert.equal(safeFilename("..."), "download");
assert.equal(parseUrl("ftp://x/y"), null); assert.equal(parseUrl("https://u:p@x/y"), null); assert.ok(parseUrl("https://x.test/a.zip"));
assert.equal(filenameFromUrl(new URL("https://x.test/a/b%20c.zip?sig=1")), "b c.zip");
assert.equal(filenameFromDisposition("attachment; filename*=UTF-8''%E0%A4%A8.txt"), "न.txt");
assert.equal(filenameFromDisposition('attachment; filename="r.zip"'), "r.zip");
assert.deepEqual(parseContentRange("bytes 5-9/10"), { start: 5, end: 9, total: 10 }); assert.equal(parseContentRange("junk"), null);
assert.equal(redactUrl(new URL("https://x.test/f.zip?token=secret#h")), "https://x.test/f.zip");
assert.equal(windowSpeed([[0, 0], [1000, 500]], 1000), 500); assert.equal(windowSpeed([[0, 0]], 10), 0);

const data = new Uint8Array(1000).map((_, i) => i % 251);
function fakeFetch(opts = {}) {
  return async (url, init) => {
    const range = init.headers.Range; const start = range ? Number(/bytes=(\d+)-/.exec(range)[1]) : 0;
    const status = range && !opts.ignoreRange ? 206 : 200; const from = status === 206 ? start : 0; const body = data.slice(from);
    const h = new Map([["etag", '"v1"'], ["accept-ranges", "bytes"], ["content-length", String(body.length)]]);
    if (status === 206) h.set("content-range", `bytes ${from}-999/1000`);
    let sent = 0;
    const stream = { getReader: () => ({ read: async () => {
      if (init.signal.aborted) throw Object.assign(new Error("aborted"), { name: "AbortError" });
      if (sent >= body.length) return { done: true };
      const chunk = body.slice(sent, sent + 100); sent += 100; await new Promise((r) => setTimeout(r, 2)); return { done: false, value: chunk };
    } }) };
    return { ok: true, status, headers: { get: (k) => h.get(k.toLowerCase()) ?? null }, body: stream };
  };
}
const eq = (dl) => { const all = Buffer.concat(dl.chunks); return all.length === 1000 && all.every((v, i) => v === data[i]); };

// plain download
let dl = new Download(new URL("https://x.test/f.bin"), "f.bin", { fetchImpl: fakeFetch() }); await dl.start();
assert.equal(dl.status, "completed"); assert.ok(eq(dl));
// pause + resume with Range
dl = new Download(new URL("https://x.test/f.bin"), "f.bin", { fetchImpl: fakeFetch() });
const run = dl.start(); await new Promise((r) => setTimeout(r, 12)); dl.pause(); await run;
assert.equal(dl.status, "paused"); assert.ok(dl.received > 0 && dl.received < 1000);
await dl.start(); assert.equal(dl.status, "completed"); assert.ok(eq(dl));
// server ignores Range → honest restart from zero, still correct
dl = new Download(new URL("https://x.test/f.bin"), "f.bin", { fetchImpl: fakeFetch({ ignoreRange: true }) });
const run2 = dl.start(); await new Promise((r) => setTimeout(r, 12)); dl.pause(); await run2; await dl.start();
assert.equal(dl.status, "completed"); assert.ok(eq(dl));
// network/CORS failure
dl = new Download(new URL("https://x.test/f.bin"), "f.bin", { fetchImpl: async () => { throw new TypeError("Failed to fetch"); } }); await dl.start();
assert.equal(dl.status, "failed"); assert.equal(dl.error, "cors");
console.log("web engine: all checks passed");
