// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai
import { Download, WEB_VERSION, filenameFromUrl, formatBytes, formatEta, parseUrl, redactUrl, safeFilename } from "./engine.js";
import { t } from "./i18n.js";

const $ = (id) => document.getElementById(id);
const store = {
  get(key, fallback) { try { const v = localStorage.getItem(`krb.${key}`); return v === null ? fallback : JSON.parse(v); } catch { return fallback; } },
  set(key, value) { try { localStorage.setItem(`krb.${key}`, JSON.stringify(value)); } catch { /* storage may be blocked */ } }
};
const state = { lang: store.get("lang", "ne"), theme: store.get("theme", "dark"), reduce: store.get("reduce", false), items: new Map(), history: store.get("history", []) };
let nextId = 1;
const tr = (key) => t(state.lang, key);
const motionOff = () => state.reduce || matchMedia("(prefers-reduced-motion: reduce)").matches;

function applyTheme() {
  const theme = state.theme === "system" ? (matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark") : state.theme;
  document.documentElement.dataset.theme = theme;
  document.documentElement.classList.toggle("reduce", state.reduce);
}

function applyLang() {
  document.documentElement.lang = state.lang;
  const map = { "t-app": "app", "t-tagline": "tagline", "t-language": "language", "t-theme": "theme", "t-reduce": "reduce", "t-add": "add", "t-urls": "urls", "t-name": "name", "t-folderNote": "folderNote", "t-start": "start", "t-folder": "folder", "t-downloads": "downloads", "t-history": "history", "t-disclaimer": "disclaimer", "t-privacy": "privacy", "t-maker": "maker", "o-dark": "dark", "o-light": "light", "o-system": "system" };
  for (const [id, key] of Object.entries(map)) $(id).textContent = tr(key);
  $("paste").textContent = tr("paste"); $("clear").textContent = tr("clear"); $("install").textContent = tr("install"); $("empty").textContent = tr("empty");
  $("ver").textContent = WEB_VERSION; $("lang").value = state.lang; $("theme").value = state.theme; $("reduce").checked = state.reduce;
  $("pickfolder").disabled = typeof window.showSaveFilePicker !== "function";
  renderHistory(); for (const item of state.items.values()) renderCard(item);
  $("empty").hidden = state.items.size > 0;
}

/* ---- 3D tilt (pointer-driven, off under reduced motion) ---- */
function attachTilt(el) {
  el.classList.add("tilt");
  el.addEventListener("pointermove", (e) => {
    if (motionOff() || e.pointerType === "touch") return;
    const r = el.getBoundingClientRect(); const px = (e.clientX - r.left) / r.width; const py = (e.clientY - r.top) / r.height;
    el.style.setProperty("--ry", `${((px - 0.5) * 9).toFixed(2)}deg`); el.style.setProperty("--rx", `${((0.5 - py) * 7).toFixed(2)}deg`);
    el.style.setProperty("--mx", `${(px * 100).toFixed(1)}%`); el.style.setProperty("--my", `${(py * 100).toFixed(1)}%`);
    el.style.setProperty("--glow", "1"); el.classList.add("hot");
  });
  el.addEventListener("pointerleave", () => { for (const p of ["--rx", "--ry", "--glow"]) el.style.setProperty(p, "0"); el.style.setProperty("--rx", "0deg"); el.style.setProperty("--ry", "0deg"); el.classList.remove("hot"); });
}

/* ---- queue cards ---- */
function button(label, handler, cls = "") { const b = document.createElement("button"); b.type = "button"; b.textContent = label; if (cls) b.className = cls; b.addEventListener("click", handler); return b; }

function renderCard(item) {
  const { dl } = item;
  let li = item.el;
  if (!li) { li = document.createElement("li"); li.className = "card"; li.dataset.id = item.id; attachTilt(li); item.el = li; $("queue").prepend(li); item.sig = ""; }
  const known = dl.progress !== null;
  const pct = known ? Math.round(dl.progress * 100) : 0;
  // Rebuild the DOM only when status/language/name change, so buttons stay clickable while bytes stream in.
  const sig = `${dl.status}|${state.lang}|${dl.filename}|${dl.error}|${known}`;
  if (item.sig !== sig) {
    item.sig = sig; li.replaceChildren();
    const name = document.createElement("div"); name.className = "name"; name.textContent = dl.filename;
    const bar = document.createElement("div"); bar.className = `bar${known || dl.status !== "downloading" ? "" : " indeterminate"}`;
    bar.setAttribute("role", "progressbar"); bar.setAttribute("aria-valuemin", "0"); bar.setAttribute("aria-valuemax", "100");
    const fill = document.createElement("i"); bar.append(fill);
    const meta = document.createElement("div"); meta.className = "meta";
    const badge = document.createElement("span"); badge.className = `badge ${dl.status}`; badge.textContent = tr(dl.status);
    const size = document.createElement("span"); const live = document.createElement("span");
    meta.append(badge, size, live);
    if (dl.status === "failed") { const er = document.createElement("span"); er.textContent = tr(dl.error) === dl.error ? dl.error : tr(dl.error); er.style.color = "var(--bad)"; meta.append(er); }
    const actions = document.createElement("div"); actions.className = "row";
    if (dl.status === "downloading") actions.append(button(tr("pause"), () => dl.pause()));
    if (dl.status === "paused" || dl.status === "failed") actions.append(button(tr(dl.status === "paused" ? "resume" : "retry"), () => dl.start()));
    if (dl.status === "completed" && !dl.sink) actions.append(button(tr("save"), () => saveBlob(dl), "primary"));
    if (["downloading", "paused", "queued"].includes(dl.status)) actions.append(button(tr("cancel"), () => dl.cancel()));
    if (["completed", "failed", "cancelled"].includes(dl.status)) actions.append(button(tr("remove"), () => removeItem(item), "ghost"));
    li.append(name, bar, meta, actions);
    item.refs = { bar, fill, size, live };
  }
  const { bar, fill, size, live } = item.refs;
  bar.setAttribute("aria-valuenow", String(pct));
  fill.style.setProperty("--p", dl.status === "completed" ? "100%" : `${pct}%`);
  size.textContent = `${formatBytes(dl.received)} / ${dl.total ? formatBytes(dl.total) : "—"}${known ? ` (${pct}%)` : ""}`;
  live.textContent = dl.status === "downloading" ? `${tr("speed")}: ${formatBytes(dl.speed)}/s · ${tr("eta")}: ${formatEta(dl.eta)}` : "";
}

function saveBlob(dl) {
  const url = URL.createObjectURL(dl.blob()); const a = document.createElement("a");
  a.href = url; a.download = dl.filename; document.body.append(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(url), 30000);
}

function removeItem(item) { item.el?.remove(); state.items.delete(item.id); item.dl.chunks = []; $("empty").hidden = state.items.size > 0; }

function remember(dl) {
  state.history.unshift({ name: dl.filename, size: dl.received, host: redactUrl(dl.url), at: new Date().toISOString() });
  state.history = state.history.slice(0, 50); store.set("history", state.history); renderHistory();
}

function renderHistory() {
  const ul = $("history"); ul.replaceChildren();
  for (const h of state.history) {
    const li = document.createElement("li"); const a = document.createElement("span"); a.textContent = h.name;
    const b = document.createElement("span"); b.textContent = `${formatBytes(h.size)} · ${new Date(h.at).toLocaleDateString(state.lang === "ne" ? "ne-NP" : "en-GB")}`; li.append(a, b); ul.append(li);
  }
  $("clear").hidden = state.history.length === 0;
}

async function enqueue(text, userName, pick) {
  const url = parseUrl(text); if (!url) return false;
  const name = userName ? safeFilename(userName) : filenameFromUrl(url);
  let sink = null;
  if (pick && typeof window.showSaveFilePicker === "function") {
    try { const handle = await window.showSaveFilePicker({ suggestedName: name }); sink = await handle.createWritable(); } catch { return true; /* user dismissed the picker */ }
  }
  const dl = new Download(url, name, { sink }); dl.userNamed = Boolean(userName);
  const item = { id: nextId++, dl, el: null }; state.items.set(item.id, item);
  let done = false;
  dl.on(() => { renderCard(item); if (dl.status === "completed" && !done) { done = true; remember(dl); } });
  $("empty").hidden = true; renderCard(item); dl.start(); return true;
}

$("form").addEventListener("submit", async (e) => {
  e.preventDefault(); $("formError").textContent = "";
  const lines = $("urls").value.split(/\r?\n/).map((s) => s.trim()).filter(Boolean);
  if (!lines.length) { $("formError").textContent = tr("invalid"); return; }
  const single = lines.length === 1 ? $("fname").value.trim() : "";
  const bad = [];
  for (const line of lines) { if (!(await enqueue(line, single, $("pickfolder").checked && lines.length === 1))) bad.push(line); }
  if (bad.length) { $("formError").textContent = `${tr("invalid")} (${bad.length})`; $("urls").value = bad.join("\n"); } else { $("urls").value = ""; $("fname").value = ""; }
});
$("paste").addEventListener("click", async () => { try { const text = await navigator.clipboard.readText(); if (text) $("urls").value = text; } catch { /* permission denied: user can paste manually */ } });
$("clear").addEventListener("click", () => { state.history = []; store.set("history", []); renderHistory(); });
$("lang").addEventListener("change", (e) => { state.lang = e.target.value; store.set("lang", state.lang); applyLang(); });
$("theme").addEventListener("change", (e) => { state.theme = e.target.value; store.set("theme", state.theme); applyTheme(); });
$("reduce").addEventListener("change", (e) => { state.reduce = e.target.checked; store.set("reduce", state.reduce); applyTheme(); });

let deferredInstall = null;
window.addEventListener("beforeinstallprompt", (e) => { e.preventDefault(); deferredInstall = e; $("install").hidden = false; });
$("install").addEventListener("click", async () => { if (!deferredInstall) return; deferredInstall.prompt(); await deferredInstall.userChoice; deferredInstall = null; $("install").hidden = true; });

attachTilt(document.querySelector("section.panel"));
applyTheme(); applyLang();
/* ---- calm toast: update-ready popup and offline/online notice (no reload, no error dialogs) ---- */
let toastTimer = 0;
function toast(text, { action, onAction, sticky } = {}) {
  clearTimeout(toastTimer); $("toastText").textContent = text; $("toastClose").textContent = tr("updateLater");
  const act = $("toastAct"); act.hidden = !action; if (action) { act.textContent = action; act.onclick = onAction; }
  $("toast").hidden = false; if (!sticky) toastTimer = setTimeout(() => { $("toast").hidden = true; }, 5000);
}
$("toastClose").addEventListener("click", () => { $("toast").hidden = true; });
window.addEventListener("offline", () => toast(tr("offline"), { sticky: true }));
window.addEventListener("online", () => toast(tr("online")));
if (!navigator.onLine) toast(tr("offline"), { sticky: true });
function offerReload(worker) {
  toast(tr("updateReady"), { action: tr("updateReload"), sticky: true, onAction: () => worker.postMessage("SKIP_WAITING") });
}
if ("serviceWorker" in navigator && location.protocol !== "file:") {
  const hadController = Boolean(navigator.serviceWorker.controller);
  let reloading = false;
  navigator.serviceWorker.addEventListener("controllerchange", () => { if (hadController && !reloading) { reloading = true; location.reload(); } });
  navigator.serviceWorker.register("sw.js").then((reg) => {
    if (reg.waiting && hadController) offerReload(reg.waiting);
    reg.addEventListener("updatefound", () => {
      const w = reg.installing; if (!w) return;
      w.addEventListener("statechange", () => { if (w.state === "installed" && navigator.serviceWorker.controller) offerReload(w); });
    });
    // re-check for a new release every 6 hours while open (silent when offline)
    setInterval(() => { if (navigator.onLine) reg.update().catch(() => {}); }, 6 * 3600 * 1000);
  }).catch(() => {});
}
// Test hook (read-only status for automated checks).
window.__krb = { version: WEB_VERSION, items: () => [...state.items.values()].map((i) => ({ name: i.dl.filename, status: i.dl.status, received: i.dl.received, total: i.dl.total })) };
