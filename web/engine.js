// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai
// KRB DOWNLOADER web engine: pure helpers + a resumable fetch-stream downloader. No telemetry.
export const WEB_VERSION = "0.5.0";

const WINDOWS_RESERVED = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\..*)?$/i;

export function formatBytes(n) {
  if (!Number.isFinite(n) || n < 0) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let v = n;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i += 1; }
  return `${v >= 100 || i === 0 ? Math.round(v) : v.toFixed(1)} ${units[i]}`;
}

export function formatEta(seconds) {
  if (!Number.isFinite(seconds) || seconds < 0) return "—";
  const s = Math.round(seconds);
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m ${s % 60}s`;
  return `${Math.floor(m / 60)}h ${m % 60}m`;
}

export function safeFilename(name, fallback = "download") {
  let out = String(name ?? "").replace(/[\u0000-\u001f<>:"/\\|?*]/g, "_").trim().replace(/^\.+/, "").replace(/[. ]+$/, "");
  if (out.length > 180) out = out.slice(0, 180);
  if (!out) out = fallback;
  if (WINDOWS_RESERVED.test(out)) out = `_${out}`;
  return out;
}

export function parseUrl(text) {
  let url;
  try { url = new URL(String(text).trim()); } catch { return null; }
  if (url.protocol !== "http:" && url.protocol !== "https:") return null;
  if (url.username || url.password) return null;
  return url;
}

export function filenameFromUrl(url) {
  const last = decodeURIComponent(url.pathname.split("/").filter(Boolean).pop() || "");
  return safeFilename(last || url.hostname, "download");
}

export function filenameFromDisposition(header) {
  if (!header) return null;
  const star = /filename\*\s*=\s*UTF-8''([^;]+)/i.exec(header);
  if (star) { try { return safeFilename(decodeURIComponent(star[1])); } catch { /* fall through */ } }
  const plain = /filename\s*=\s*"?([^";]+)"?/i.exec(header);
  return plain ? safeFilename(plain[1]) : null;
}

export function parseContentRange(header) {
  const m = /^bytes (\d+)-(\d+)\/(\d+|\*)$/.exec(String(header || "").trim());
  if (!m) return null;
  return { start: Number(m[1]), end: Number(m[2]), total: m[3] === "*" ? null : Number(m[3]) };
}

/** History keeps no query strings or fragments, so signed links never reach storage. */
export function redactUrl(url) {
  const u = new URL(url.href ?? url);
  return `${u.origin}${u.pathname}`;
}

/** Sliding-window speed in bytes/second from [time_ms, bytes] samples. */
export function windowSpeed(samples, now, windowMs = 3000) {
  const recent = samples.filter(([t]) => now - t <= windowMs);
  if (recent.length < 2) return 0;
  const [t0, b0] = recent[0];
  const [t1, b1] = recent[recent.length - 1];
  return t1 > t0 ? ((b1 - b0) * 1000) / (t1 - t0) : 0;
}

export function classify(error) {
  if (error && error.name === "AbortError") return "aborted";
  if (error instanceof TypeError) return "network_or_cors";
  return "error";
}

/**
 * One resumable download. Chunks stay in memory (or go to a File System Access writer when given).
 * pause() aborts the request but keeps the bytes; start() again sends Range + If-Range.
 */
export class Download {
  constructor(url, filename, { sink = null, fetchImpl = (...a) => fetch(...a) } = {}) {
    this.url = url; this.filename = filename; this.sink = sink; this.fetch = fetchImpl;
    this.chunks = []; this.received = 0; this.total = null; this.etag = null;
    this.acceptRanges = false; this.status = "queued"; this.error = null; this.samples = [];
    this.controller = null; this.listeners = new Set();
  }

  on(fn) { this.listeners.add(fn); return () => this.listeners.delete(fn); }
  emit() { for (const fn of this.listeners) fn(this); }
  get speed() { return windowSpeed(this.samples, performance.now()); }
  get eta() { return this.total && this.speed > 0 ? (this.total - this.received) / this.speed : NaN; }
  get progress() { return this.total ? Math.min(1, this.received / this.total) : null; }

  pause() { if (this.status === "downloading") { this.status = "paused"; this.controller?.abort(); this.emit(); } }
  cancel() { this.status = "cancelled"; this.controller?.abort(); this.chunks = []; this.received = 0; this.emit(); }

  async start() {
    if (this.status === "downloading" || this.status === "completed") return;
    this.status = "downloading"; this.error = null; this.controller = new AbortController(); this.emit();
    const headers = {};
    if (this.received > 0 && this.acceptRanges) {
      headers.Range = `bytes=${this.received}-`;
      if (this.etag) headers["If-Range"] = this.etag;
    }
    try {
      const res = await this.fetch(this.url.href, { headers, signal: this.controller.signal, credentials: "omit", referrerPolicy: "no-referrer", cache: "no-store" });
      if (!res.ok && res.status !== 206) throw Object.assign(new Error(`HTTP ${res.status}`), { http: res.status });
      if (res.status === 206) {
        const cr = parseContentRange(res.headers.get("content-range"));
        if (!cr || cr.start !== this.received) throw new Error("range_mismatch");
        this.total = cr.total ?? this.total;
      } else {
        // 200: server ignored Range (or validator changed) → restart from zero, honestly.
        this.chunks = []; this.received = 0; this.sample(0);
        const len = Number(res.headers.get("content-length"));
        this.total = Number.isFinite(len) && len > 0 ? len : null;
        this.etag = res.headers.get("etag");
        this.acceptRanges = /bytes/i.test(res.headers.get("accept-ranges") || "");
        const name = filenameFromDisposition(res.headers.get("content-disposition"));
        if (name && !this.userNamed) this.filename = name;
      }
      const reader = res.body.getReader();
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        if (this.sink) await this.sink.write(value); else this.chunks.push(value);
        this.received += value.byteLength; this.sample(this.received); this.emit();
      }
      if (this.total && this.received !== this.total) throw new Error("size_mismatch");
      if (this.sink) await this.sink.close();
      this.status = "completed"; this.emit();
    } catch (error) {
      if (this.status === "paused" || this.status === "cancelled") return;
      this.status = "failed"; this.error = classify(error) === "network_or_cors" ? "cors" : (error.message || "error"); this.emit();
    }
  }

  sample(bytes) { this.samples.push([performance.now(), bytes]); if (this.samples.length > 64) this.samples.shift(); }
  blob() { return new Blob(this.chunks, { type: "application/octet-stream" }); }
}
