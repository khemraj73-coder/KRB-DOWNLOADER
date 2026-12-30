// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
// KRB DOWNLOADER UI. Talks to the Rust core only through Tauri commands/events.
// @ts-ignore — generated at build time by build-i18n.mjs
import { LOCALES } from "./i18n.js";

type Lang = "ne" | "en" | "hi";
type State = "queued" | "downloading" | "verifying" | "paused" | "completed" | "failed" | "cancelled";

interface Job {
  id: string; url: string; display_url: string; filename: string; dir: string; path: string | null;
  category: string; state: State; total: number | null; downloaded: number; speed_bps: number;
  eta_secs: number | null; error: string | null; sha256: string | null; connections: number; resumable: boolean;
}
interface HistoryRow {
  id: string; url: string; filename: string; category: string; state: string; total_bytes: number | null;
  downloaded_bytes: number; created_at: string | null; completed_at: string | null; path: string | null; sha256: string | null;
}
interface Settings {
  language: Lang; theme: string; max_concurrent: number; segments: number; speed_limit_bps: number;
  download_directory: string; update_checks: boolean; update_skip_version: string; clipboard_monitor: boolean;
  reduce_motion: boolean; first_run: boolean; schedule_start_at: string; schedule_stop_at: string; retries: number;
  timeout_secs: number; proxy: string; user_agent: string; category_subfolders: boolean;
  category_rules: Record<string, string[]>; site_headers: Record<string, Record<string, string>>;
  notify_on_complete: boolean; [k: string]: unknown;
}
interface UpdateInfo {
  version: string; notes: string; page_url: string; asset_name: string; asset_url: string;
  asset_size: number; sums_url: string; prerelease: boolean;
}
interface AppInfo { name: string; version: string; data_dir: string; migrated_from_v0: string[]; os: string }

interface TauriGlobal {
  core: { invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> };
  event: { listen<T>(name: string, cb: (e: { payload: T }) => void): Promise<() => void> };
  dialog?: { open(opts: Record<string, unknown>): Promise<string | string[] | null> };
}
const T = (window as unknown as { __TAURI__: TauriGlobal }).__TAURI__;
const invoke = <R>(cmd: string, args?: Record<string, unknown>) => T.core.invoke<R>(cmd, args);

const $ = <E extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as E;
const jobs = new Map<string, Job>();
let settings: Settings;
let lang: Lang = "ne";
let pendingUpdate: UpdateInfo | null = null;

// ---------- i18n ----------
function t(key: string, vars: Record<string, string | number> = {}): string {
  const table = (LOCALES as Record<string, Record<string, string>>);
  let s = table[lang]?.[key] ?? table.en?.[key] ?? key;
  for (const [k, v] of Object.entries(vars)) s = s.split(`{${k}}`).join(String(v));
  return s;
}
function applyI18n(): void {
  document.documentElement.lang = lang;
  document.querySelectorAll<HTMLElement>("[data-i18n]").forEach((el) => { el.textContent = t(el.dataset.i18n!); });
  document.querySelectorAll<HTMLInputElement>("[data-i18n-ph]").forEach((el) => { el.placeholder = t(el.dataset.i18nPh!); });
  document.querySelectorAll<HTMLElement>("[data-i18n-title]").forEach((el) => { el.title = t(el.dataset.i18nTitle!); });
  renderJobs();
}

// ---------- formatting ----------
const UNITS = ["B", "KB", "MB", "GB", "TB"];
function bytes(n: number | null | undefined): string {
  if (n == null) return t("unknown");
  let i = 0; let v = n;
  while (v >= 1024 && i < UNITS.length - 1) { v /= 1024; i++; }
  return `${v.toFixed(i === 0 ? 0 : v < 10 ? 2 : 1)} ${UNITS[i]}`;
}
function duration(s: number | null): string {
  if (s == null || !isFinite(s)) return "—";
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m ${s % 60}s`;
  return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
}
function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls = "", text = ""): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text) e.textContent = text;
  return e;
}
function toast(msg: string, action?: { label: string; run: () => void }, ms = 5000): void {
  const box = el("div", "toast glass");
  box.append(el("span", "", msg));
  if (action) {
    const b = el("button", "btn sm primary", action.label);
    b.onclick = () => { action.run(); box.remove(); };
    box.append(b);
  }
  const x = el("button", "btn sm ghost", "✕");
  x.setAttribute("aria-label", t("close"));
  x.onclick = () => box.remove();
  box.append(x);
  $("toasts").append(box);
  setTimeout(() => box.remove(), ms);
}
function setMsg(id: string, text: string, kind: "ok" | "err" | "" = ""): void {
  const m = $(id); m.textContent = text; m.className = `msg ${kind}`;
}

// ---------- theme / motion ----------
const darkQuery = window.matchMedia("(prefers-color-scheme: dark)");
function applyTheme(): void {
  const th = settings.theme === "system" ? (darkQuery.matches ? "dark" : "light") : settings.theme;
  document.body.dataset.theme = th;
  document.body.classList.toggle("reduce-motion", !!settings.reduce_motion);
}
darkQuery.addEventListener("change", () => settings && applyTheme());

// ---------- tabs ----------
function showTab(name: string): void {
  document.querySelectorAll<HTMLButtonElement>(".tabs button").forEach((b) => b.setAttribute("aria-selected", String(b.dataset.tab === name)));
  document.querySelectorAll<HTMLElement>(".tab").forEach((s) => { s.hidden = s.id !== `tab-${name}`; });
  if (name === "history") void loadHistory();
  if (name === "about") animateVersion();
  window.scrollTo({ top: 0 });
}

// ---------- jobs ----------
function stateLabel(s: State): string {
  return t(s === "cancelled" ? "status_cancelled" : `status_${s}`);
}
function jobCard(j: Job): HTMLLIElement {
  const li = el("li", "job glass");
  li.dataset.id = j.id;
  const head = el("div", "job-head");
  head.append(el("span", "job-name", j.filename), el("span", `badge ${j.state}`, stateLabel(j.state)));
  const url = el("div", "job-url", j.display_url);
  url.title = j.display_url;
  const bar = el("div", "bar");
  const fill = el("i");
  const indet = j.state === "downloading" && !j.total;
  bar.classList.toggle("indet", indet);
  const p = j.total ? Math.min(1, j.downloaded / j.total) : j.state === "completed" ? 1 : 0;
  fill.style.setProperty("--p", String(p));
  bar.append(fill);
  bar.setAttribute("role", "progressbar");
  bar.setAttribute("aria-valuenow", String(Math.round(p * 100)));
  const meta = el("div", "job-meta");
  const pct = j.total ? ` (${Math.floor(p * 100)}%)` : "";
  meta.append(el("span", "", `${bytes(j.downloaded)} ${t("of")} ${bytes(j.total)}${pct}`));
  if (j.state === "downloading") {
    meta.append(el("span", "", `${t("speed")}: ${bytes(j.speed_bps)}/s`), el("span", "", `${t("eta")}: ${duration(j.eta_secs)}`));
    if (j.connections) meta.append(el("span", "", `${j.connections} ${t("connections")}`));
  }
  meta.append(el("span", "", j.category));
  if (j.state === "completed" && j.sha256) {
    const sha = el("span", "mono", `SHA-256 ${j.sha256.slice(0, 16)}…`);
    sha.title = j.sha256;
    meta.append(sha);
  }
  const actions = el("div", "job-actions");
  const act = (label: string, action: string, cls = "btn sm") => {
    const b = el("button", cls, label);
    b.onclick = () => void invoke("job_action", { id: j.id, action }).catch((e) => toast(String(e)));
    actions.append(b);
  };
  if (j.state === "downloading" || j.state === "queued") act(t("pause"), "pause");
  if (j.state === "paused") act(t("resume"), "resume", "btn sm primary");
  if (j.state === "failed" || j.state === "cancelled") act(t("retry"), "retry", "btn sm primary");
  if (j.state === "completed") {
    for (const [label, folder] of [[t("open_file"), false], [t("open_folder"), true]] as const) {
      const b = el("button", "btn sm", label);
      b.onclick = () => void invoke("open_job", { id: j.id, folder }).catch((e) => toast(String(e)));
      actions.append(b);
    }
  }
  if (!["completed", "cancelled"].includes(j.state)) act(t("cancel"), "cancel", "btn sm ghost");
  act(t("remove"), "remove", "btn sm ghost");
  li.append(head, url, bar, meta);
  if (j.error && j.state !== "completed") li.append(el("div", "job-err", `${t("error_label")}: ${j.error}`));
  li.append(actions);
  return li;
}
let renderQueued = false;
function renderJobs(): void {
  if (renderQueued) return;
  renderQueued = true;
  requestAnimationFrame(() => {
    renderQueued = false;
    const list = $("jobs");
    const all = [...jobs.values()].reverse();
    list.replaceChildren(...all.map(jobCard));
    $("empty").hidden = all.length > 0;
    const active = all.filter((j) => j.state === "downloading" || j.state === "verifying");
    $("activeCount").textContent = active.length ? t("active_count", { n: active.length }) : "";
    const speed = active.reduce((a, j) => a + j.speed_bps, 0);
    $("speedTotal").textContent = speed ? `⇣ ${bytes(speed)}/s` : "";
    pushSpeed(speed, active.length > 0);
  });
}

// ---------- speed graph (last 60 samples, ~1/s) ----------
const samples: number[] = [];
let lastSample = 0;
function pushSpeed(speed: number, active: boolean): void {
  const now = Date.now();
  if (now - lastSample >= 1000) { samples.push(speed); if (samples.length > 60) samples.shift(); lastSample = now; }
  const c = $<HTMLCanvasElement>("spark");
  c.hidden = !active && samples.every((v) => v === 0);
  if (c.hidden) return;
  const g = c.getContext("2d");
  if (!g) return;
  const max = Math.max(1, ...samples);
  g.clearRect(0, 0, c.width, c.height);
  g.beginPath();
  samples.forEach((v, i) => {
    const x = (i / 59) * c.width;
    const y = c.height - 2 - (v / max) * (c.height - 4);
    if (i === 0) g.moveTo(x, y); else g.lineTo(x, y);
  });
  g.strokeStyle = getComputedStyle(document.body).getPropertyValue("--accent").trim() || "#ff7a3d";
  g.lineWidth = 2;
  g.stroke();
}

// ---------- add ----------
function parseHeaders(text: string): [string, string][] {
  return text.split("\n").map((l) => l.trim()).filter(Boolean).map((l) => {
    const i = l.indexOf(":");
    if (i < 1) throw new Error(`${t("headers_optional")}: ${l}`);
    return [l.slice(0, i).trim(), l.slice(i + 1).trim()] as [string, string];
  });
}
async function addOne(ev: Event): Promise<void> {
  ev.preventDefault();
  const url = $<HTMLInputElement>("url").value.trim();
  const sha = $<HTMLInputElement>("sha").value.trim();
  if (sha && !/^(sha256:)?[0-9a-fA-F]{64}$/.test(sha)) { setMsg("formMsg", t("invalid_sha"), "err"); return; }
  try {
    await invoke<string>("check_url", { url });
  } catch { setMsg("formMsg", t("invalid_url"), "err"); return; }
  try {
    const spec = {
      url,
      dir: $<HTMLInputElement>("dir").value.trim() || null,
      filename: $<HTMLInputElement>("fname").value.trim() || null,
      sha256: sha || null,
      headers: parseHeaders($<HTMLTextAreaElement>("hdrs").value),
      start_paused: $<HTMLInputElement>("paused").checked,
    };
    const job = await invoke<Job>("add_download", { spec });
    jobs.set(job.id, job);
    renderJobs();
    if (job.url.includes("?") || job.url.includes("@")) toast(t("history_not_saved"));
    $<HTMLInputElement>("url").value = "";
    $<HTMLInputElement>("fname").value = "";
    $<HTMLInputElement>("sha").value = "";
    setMsg("formMsg", "");
  } catch (e) { setMsg("formMsg", String(e), "err"); }
}
async function addMany(): Promise<void> {
  const text = $<HTMLTextAreaElement>("many").value;
  const [added, skipped] = await invoke<[Job[], number]>("add_batch", { text, dir: $<HTMLInputElement>("dir").value.trim() || null });
  added.forEach((j) => jobs.set(j.id, j));
  renderJobs();
  setMsg("formMsg", [t("added_n", { n: added.length }), skipped ? t("skipped_n", { n: skipped }) : ""].filter(Boolean).join(" · "), added.length ? "ok" : "err");
  if (added.length) $<HTMLTextAreaElement>("many").value = "";
}
async function pickFolder(target: string): Promise<void> {
  if (!T.dialog) return;
  const dir = await T.dialog.open({ directory: true, title: t("select_folder") });
  if (typeof dir === "string") $<HTMLInputElement>(target).value = dir;
}

// ---------- history ----------
async function loadHistory(): Promise<void> {
  const rows = await invoke<HistoryRow[]>("history", { search: $<HTMLInputElement>("hsearch").value, limit: 500 });
  const list = $("hist");
  list.replaceChildren(...rows.map((r) => {
    const li = el("li", "job glass");
    const head = el("div", "job-head");
    head.append(el("span", "job-name", r.filename), el("span", `badge ${r.state}`, stateLabel(r.state as State)));
    const meta = el("div", "job-meta");
    meta.append(el("span", "", bytes(r.total_bytes ?? r.downloaded_bytes)), el("span", "", r.category), el("span", "", r.completed_at ?? r.created_at ?? ""));
    if (r.sha256) { const s = el("span", "mono", `SHA-256 ${r.sha256.slice(0, 16)}…`); s.title = r.sha256; meta.append(s); }
    const url = el("div", "job-url", r.url);
    const again = el("button", "btn sm", t("add_url"));
    again.onclick = async () => {
      const job = await invoke<Job>("add_download", { spec: { url: r.url, headers: [] } });
      jobs.set(job.id, job); renderJobs(); showTab("downloads");
    };
    const actions = el("div", "job-actions");
    actions.append(again);
    li.append(head, url, meta, actions);
    return li;
  }));
  $("hempty").hidden = rows.length > 0;
}

// ---------- settings ----------
const toLocalInput = (s: string) => s ? s.replace(" ", "T").slice(0, 16) : "";
const fromLocalInput = (s: string) => s ? s.replace("T", " ").slice(0, 16) : "";
function fillSettings(): void {
  const s = settings;
  const set = (id: string, v: unknown) => {
    const e = $<HTMLInputElement>(`s_${id}`);
    if (e.type === "checkbox") e.checked = Boolean(v); else e.value = String(v ?? "");
  };
  for (const k of ["language", "theme", "download_directory", "max_concurrent", "segments", "speed_limit_bps", "retries",
    "proxy", "timeout_secs", "user_agent", "clipboard_monitor", "category_subfolders", "notify_on_complete", "update_checks", "reduce_motion"]) set(k, s[k]);
  set("schedule_start_at", toLocalInput(s.schedule_start_at));
  set("schedule_stop_at", toLocalInput(s.schedule_stop_at));
  $<HTMLTextAreaElement>("s_site_headers").value = Object.keys(s.site_headers || {}).length ? JSON.stringify(s.site_headers, null, 1) : "";
}
async function saveSettings(ev: Event): Promise<void> {
  ev.preventDefault();
  const v = (id: string) => $<HTMLInputElement>(`s_${id}`).value;
  const c = (id: string) => $<HTMLInputElement>(`s_${id}`).checked;
  const n = (id: string) => Number(v(id));
  let siteHeaders: Settings["site_headers"] = {};
  try { siteHeaders = v("site_headers").trim() ? JSON.parse(v("site_headers")) : {}; }
  catch { setMsg("setMsg", `${t("invalid_settings")} (${t("settings_site_headers")})`, "err"); return; }
  const next: Settings = {
    ...settings, language: v("language") as Lang, theme: v("theme"), download_directory: v("download_directory").trim(),
    max_concurrent: n("max_concurrent"), segments: n("segments"), speed_limit_bps: n("speed_limit_bps"), retries: n("retries"),
    proxy: v("proxy").trim(), timeout_secs: n("timeout_secs"), user_agent: v("user_agent").trim(),
    clipboard_monitor: c("clipboard_monitor"), category_subfolders: c("category_subfolders"),
    notify_on_complete: c("notify_on_complete"), update_checks: c("update_checks"), reduce_motion: c("reduce_motion"),
    schedule_start_at: fromLocalInput(v("schedule_start_at")), schedule_stop_at: fromLocalInput(v("schedule_stop_at")),
    site_headers: siteHeaders,
  };
  if ([next.max_concurrent, next.segments, next.speed_limit_bps, next.retries, next.timeout_secs].some((x) => !Number.isFinite(x) || x < 0)) {
    setMsg("setMsg", t("invalid_settings"), "err"); return;
  }
  try {
    settings = await invoke<Settings>("save_settings", { settings: next });
    lang = settings.language; applyTheme(); applyI18n(); fillSettings();
    setMsg("setMsg", `${t("settings_saved")} ${t("settings_live_note")}`, "ok");
  } catch (e) { setMsg("setMsg", `${t("invalid_settings")} ${e}`, "err"); }
}
async function refreshCookies(): Promise<void> {
  const n = await invoke<number>("cookie_count");
  $("cookiesInfo").textContent = n ? t("cookies_loaded", { n }) : "";
}

// ---------- updates ----------
let lastCheck = 0;
async function checkUpdate(force: boolean): Promise<void> {
  if (!force && (!navigator.onLine || Date.now() - lastCheck < 30 * 60 * 1000)) return;
  lastCheck = Date.now();
  try {
    const info = await invoke<UpdateInfo | null>("check_update", { force });
    if (info) showUpdate(info);
    else if (force) setMsg("updMsg", t("up_to_date"), "ok");
  } catch {
    if (force) setMsg("updMsg", navigator.onLine ? t("update_check_failed") : t("offline_note"), "err");
  }
}
function showUpdate(info: UpdateInfo): void {
  pendingUpdate = info;
  $("updVer").textContent = t("update_available", { version: info.version }) + (info.prerelease ? ` (${t("prerelease")})` : "");
  $("updNotes").textContent = info.notes.trim() || t("update_no_notes");
  $("updProg").hidden = true;
  $<HTMLButtonElement>("updNow").disabled = false;
  const dlg = $<HTMLDialogElement>("updDlg");
  if (!dlg.open) dlg.showModal();
}
async function installUpdate(): Promise<void> {
  if (!pendingUpdate) return;
  $<HTMLButtonElement>("updNow").disabled = true;
  $("updProg").hidden = false;
  $("updVer").textContent = t("update_downloading");
  try {
    await invoke<string>("install_update", { info: pendingUpdate });
    $<HTMLDialogElement>("updDlg").close();
  } catch (e) {
    toast(`${t("update_failed")} (${e})`);
    await invoke("open_link", { url: pendingUpdate.page_url }).catch(() => undefined);
    $<HTMLDialogElement>("updDlg").close();
  }
}

// ---------- about ----------
let appVersion = "0.0.0";
function animateVersion(): void {
  const target = $("aboutVersion");
  const reduce = settings?.reduce_motion || window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (reduce) { target.textContent = appVersion; return; }
  const parts = appVersion.split(/([.-])/);
  const start = performance.now();
  const step = (now: number) => {
    const k = Math.min(1, (now - start) / 700);
    target.textContent = parts.map((p) => /^\d+$/.test(p) ? String(Math.round(Number(p) * k)) : p).join("");
    if (k < 1) requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}
function wireTilt(): void {
  const fine = window.matchMedia("(hover: hover) and (pointer: fine)");
  document.querySelectorAll<HTMLElement>(".tilt").forEach((card) => {
    card.addEventListener("pointermove", (e) => {
      if (!fine.matches || settings?.reduce_motion) return;
      const r = card.getBoundingClientRect();
      const x = (e.clientX - r.left) / r.width - 0.5;
      const y = (e.clientY - r.top) / r.height - 0.5;
      card.style.setProperty("--ry", `${(x * 6).toFixed(2)}deg`);
      card.style.setProperty("--rx", `${(-y * 6).toFixed(2)}deg`);
      card.style.setProperty("--lx", `${(x * 40).toFixed(0)}%`);
    });
    card.addEventListener("pointerleave", () => { card.style.setProperty("--rx", "0deg"); card.style.setProperty("--ry", "0deg"); });
  });
}

// ---------- network status ----------
function netChanged(): void {
  const off = !navigator.onLine;
  $("net").hidden = !off;
  if (!off) { toast(t("online_back"), undefined, 2500); void checkUpdate(false); }
}

// ---------- boot ----------
async function boot(): Promise<void> {
  const [info, s, list] = await Promise.all([
    invoke<AppInfo>("app_info"), invoke<Settings>("get_settings"), invoke<Job[]>("list_jobs"),
  ]);
  settings = s; lang = s.language; appVersion = info.version;
  list.forEach((j) => jobs.set(j.id, j));
  applyTheme(); applyI18n(); fillSettings(); wireTilt();
  $("aboutVersion").textContent = info.version;
  $("dataDir").textContent = info.data_dir;
  $<HTMLInputElement>("dir").placeholder = await invoke<string>("default_download_dir");
  $("net").hidden = navigator.onLine;
  if (info.migrated_from_v0.length) toast(t("migrated_note"), undefined, 8000);

  document.querySelectorAll<HTMLButtonElement>(".tabs button").forEach((b) => b.onclick = () => showTab(b.dataset.tab!));
  $("addForm").addEventListener("submit", (e) => void addOne(e));
  $("addMany").onclick = () => void addMany();
  $("browse").onclick = () => void pickFolder("dir");
  $("s_browse").onclick = () => void pickFolder("s_download_directory");
  $("w_browse").onclick = () => void pickFolder("w_dir");
  document.querySelectorAll<HTMLButtonElement>("[data-bulk]").forEach((b) => b.onclick = () => void invoke("bulk_action", { action: b.dataset.bulk }).then(async () => {
    jobs.clear(); (await invoke<Job[]>("list_jobs")).forEach((j) => jobs.set(j.id, j)); renderJobs();
  }));
  $("setForm").addEventListener("submit", (e) => void saveSettings(e));
  $("themeBtn").onclick = async () => {
    const order = ["dark", "light", "system"];
    settings = await invoke<Settings>("save_settings", { settings: { ...settings, theme: order[(order.indexOf(settings.theme) + 1) % 3] } });
    applyTheme(); fillSettings();
  };
  let hTimer = 0;
  $("hsearch").addEventListener("input", () => { clearTimeout(hTimer); hTimer = window.setTimeout(() => void loadHistory(), 200); });
  $("hclear").onclick = () => void invoke("clear_history").then(loadHistory);
  $("cookiesImport").onclick = async () => {
    if (!T.dialog) return;
    const path = await T.dialog.open({ multiple: false, filters: [{ name: "cookies.txt", extensions: ["txt"] }] });
    if (typeof path !== "string") return;
    try { const n = await invoke<number>("import_cookies", { path }); toast(t("cookies_loaded", { n })); }
    catch (e) { toast(String(e)); }
    void refreshCookies();
  };
  $<HTMLInputElement>("h_origin").value = String(settings.extension_origin ?? "");
  const handoffUi = async () => {
    const on = await invoke<boolean>("handoff_status");
    $<HTMLButtonElement>("h_stop").disabled = !on;
  };
  $("h_start").onclick = async () => {
    try {
      await invoke<string>("start_handoff", { origin: $<HTMLInputElement>("h_origin").value });
      setMsg("h_msg", t("handoff_ready"), "ok");
    } catch (e) {
      const msg = String(e);
      setMsg("h_msg", msg.includes("origin") ? t("invalid_origin") : msg, "err");
    }
    void handoffUi();
  };
  $("h_stop").onclick = async () => { await invoke("stop_handoff"); setMsg("h_msg", ""); void handoffUi(); };
  void handoffUi();
  $("cookiesForget").onclick = () => void invoke("forget_cookies").then(refreshCookies);
  document.querySelectorAll<HTMLButtonElement>("[data-link]").forEach((b) => b.onclick = () => void invoke("open_link", { url: b.dataset.link }));
  $("checkUpd").onclick = () => void checkUpdate(true);
  $("updNow").onclick = () => void installUpdate();
  $("updLater").onclick = () => $<HTMLDialogElement>("updDlg").close();
  $("updSkip").onclick = async () => {
    if (pendingUpdate) await invoke("skip_update", { version: pendingUpdate.version });
    $<HTMLDialogElement>("updDlg").close();
  };
  // Keyboard: Ctrl/Cmd+N new download, Ctrl/Cmd+, settings, Ctrl/Cmd+1..4 tabs.
  document.addEventListener("keydown", (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    const tabs = ["downloads", "history", "settings", "about"];
    if (e.key === "n" || e.key === "N") { e.preventDefault(); showTab("downloads"); $<HTMLInputElement>("url").focus(); }
    else if (e.key === ",") { e.preventDefault(); showTab("settings"); }
    else if (/^[1-4]$/.test(e.key)) { e.preventDefault(); showTab(tabs[Number(e.key) - 1]); }
  });
  setInterval(() => { if ([...jobs.values()].some((j) => j.state === "downloading")) renderJobs(); }, 1000);
  window.addEventListener("online", netChanged);
  window.addEventListener("offline", netChanged);

  await T.event.listen<Job>("job", (e) => { jobs.set(e.payload.id, e.payload); renderJobs(); });
  await T.event.listen<null>("jobs-resync", async () => { (await invoke<Job[]>("list_jobs")).forEach((j) => jobs.set(j.id, j)); renderJobs(); });
  await T.event.listen<[number, number | null]>("update-progress", (e) => {
    const [done, total] = e.payload; const p = $<HTMLProgressElement>("updProg");
    if (total) { p.max = total; p.value = done; } else p.removeAttribute("value");
  });
  await T.event.listen<string[]>("clipboard-urls", (e) => {
    const urls = e.payload;
    toast(`${t("clipboard_prompt")} ${urls[0]}${urls.length > 1 ? ` (+${urls.length - 1})` : ""}`, {
      label: t("clipboard_add"),
      run: () => void invoke<[Job[], number]>("add_batch", { text: urls.join("\n"), dir: null }).then(([added]) => { added.forEach((j) => jobs.set(j.id, j)); renderJobs(); }),
    }, 12000);
  });

  if (settings.first_run) {
    $<HTMLInputElement>("w_dir").value = settings.download_directory || await invoke<string>("default_download_dir");
    $<HTMLDialogElement>("welcome").showModal();
    $("w_go").onclick = async () => {
      settings = await invoke<Settings>("save_settings", { settings: { ...settings, first_run: false, download_directory: $<HTMLInputElement>("w_dir").value.trim() } });
      fillSettings(); $<HTMLDialogElement>("welcome").close();
    };
  }
  void refreshCookies();
  // Never block startup on the network: first check after 4 s, then every 6 h.
  setTimeout(() => void checkUpdate(false), 4000);
  setInterval(() => { lastCheck = 0; void checkUpdate(false); }, 6 * 60 * 60 * 1000);
}

boot().catch((e) => { document.body.prepend(el("p", "msg err", String(e))); });
