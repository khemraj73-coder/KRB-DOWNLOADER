<script lang="ts">
  import { onMount } from 'svelte';
  import MediaPlayer from './lib/components/MediaPlayer.svelte';
  import { SUPPORTED_LOCALES, t } from './lib/i18n';
  import { formatBytes, type AppSettings, type DownloadItem, type MediaItem } from './lib/types';

  type Tab = 'dashboard' | 'downloads' | 'player' | 'library' | 'converter' | 'settings' | 'about';
  let activeTab = $state<Tab>('downloads');
  let urlInput = $state('');
  let filenameInput = $state('');
  let segmentsInput = $state(8);
  let errorMsg = $state('');
  let statusMsg = $state('');
  let downloads = $state<DownloadItem[]>([]);
  let mediaLibrary = $state<MediaItem[]>([]);
  let activeMediaSrc = $state('');
  let activeMediaTitle = $state('');

  // Converter state
  let convInput = $state('');
  let convOutput = $state('');
  let convAudioOnly = $state(false);
  let probeResult = $state('');

  // Browser handoff pairing state
  let extensionOrigin = $state('');
  let pairingToken = $state('');
  let speedHistory = $state<number[]>([]);
  let showFirstRun = $state(false);

  // Migration / backup state
  let legacyDir = $state('');
  let backupPath = $state('');

  let settings = $state<AppSettings>({
    language: 'ne',
    theme: 'dark',
    accent_color: '#38bdf8',
    max_concurrent: 3,
    segments: 8,
    speed_limit_bps: 0,
    download_directory: '',
    clipboard_monitor: false,
    reduce_motion: false,
    auto_categorize: true,
    auto_add_to_library: true,
    browser_handoff_enabled: false,
    schedule_start_at: null,
    schedule_stop_at: null,
    update_checks: false,
    first_run: true,
    shutdown_when_done: false,
    buffer_size_kib: 64,
    max_retries: 6,
    browser_handoff_port: 8765,
  });

  const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

  async function invokeSafe<T>(cmd: string, args?: Record<string, unknown>): Promise<T | null> {
    if (!isTauri) return null;
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }

  onMount(async () => {
    const loaded = await invokeSafe<AppSettings>('get_settings');
    if (loaded) { settings = { ...settings, ...loaded }; showFirstRun = !!loaded.first_run; applyTheme(); }
    const list = await invokeSafe<DownloadItem[]>('list_downloads');
    if (list) downloads = list;
    const media = await invokeSafe<MediaItem[]>('list_media');
    if (media) mediaLibrary = media;

    if (isTauri) {
      const { listen } = await import('@tauri-apps/api/event');
      // Clipboard monitor: Rust emits newly copied download URLs.
      listen<string>('clipboard-download-url', async (event) => {
        const url = event.payload;
        if (url && window.confirm(`${t(settings.language, 'clipboard_prompt')}\n${url}`)) {
          urlInput = url;
          await addDownload();
        }
      });
      try {
        const notif = await import('@tauri-apps/plugin-notification');
        if (!(await notif.isPermissionGranted())) await notif.requestPermission();
      } catch {}
      listen<{
        id: string;
        state: DownloadItem['state'];
        downloaded_bytes: number;
        total_bytes: number | null;
        speed_bps: number;
        eta_seconds: number | null;
        error: string | null;
      }>('download-progress', (event) => {
        const p = event.payload;
        downloads = downloads.map((d) =>
          d.id === p.id ? { ...d, ...p } : d
        );
        if (p.state === 'downloading') speedHistory = [...speedHistory.slice(-59), p.speed_bps];
      });
    }
  });

  function applyTheme() {
    document.documentElement.setAttribute('data-theme', settings.theme === 'system' ? (window.matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark') : settings.theme);
  }
  async function browseFolder() {
    if (!isTauri) return;
    const { open } = await import('@tauri-apps/plugin-dialog');
    const dir = await open({ directory: true, multiple: false });
    if (typeof dir === 'string') settings.download_directory = dir;
  }
  async function finishFirstRun() {
    settings.first_run = false; showFirstRun = false; await savePreferences();
  }
  async function checkUpdate() {
    const info = await invokeSafe<{version?: string} | null>('check_for_update');
    statusMsg = info?.version ? `Update available: ${info.version}` : 'No update available / update checks off.';
  }
  function onKey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'n') { e.preventDefault(); activeTab='downloads'; document.querySelector<HTMLInputElement>('input[type=url]')?.focus(); }
  }
  async function addDownload() {
    errorMsg = '';
    if (!urlInput.trim()) {
      errorMsg = t(settings.language, 'invalid_url');
      return;
    }
    try {
      const created = await invokeSafe<DownloadItem>('enqueue_download', {
        url: urlInput.trim(),
        filename: filenameInput.trim() || null,
        segments: segmentsInput,
      });
      if (created) {
        downloads = [created, ...downloads];
        urlInput = '';
        filenameInput = '';
        activeTab = 'downloads';
      } else {
        errorMsg = 'Tauri runtime unavailable; use the Web PWA for browser-native downloads.';
      }
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function removeDownload(id: string) {
    await invokeSafe('delete_download', { id });
    downloads = downloads.filter((d) => d.id !== id);
  }

  async function savePreferences() {
    document.documentElement.setAttribute(
      'data-theme',
      settings.theme === 'system' ? (window.matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark') : settings.theme
    );
    await invokeSafe('update_settings', { newSettings: settings });
    statusMsg = t(settings.language, 'settings_saved');
  }

  async function startPairing() {
    errorMsg = '';
    try {
      const token = await invokeSafe<string>('start_browser_handoff', {
        extensionOrigin: extensionOrigin.trim(),
      });
      if (token) {
        pairingToken = token;
        await navigator.clipboard?.writeText(token).catch(() => {});
        statusMsg = t(settings.language, 'handoff_ready');
      }
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function runProbe() {
    probeResult = '';
    try {
      const meta = await invokeSafe<unknown>('probe_media_file', { path: convInput.trim() });
      probeResult = meta ? JSON.stringify(meta, null, 2) : 'Tauri runtime unavailable.';
    } catch (err) {
      probeResult = String(err);
    }
  }

  async function runConvert() {
    statusMsg = '';
    try {
      const out = await invokeSafe<string>('convert_media', {
        req: {
          input_path: convInput.trim(),
          output_path: convOutput.trim(),
          extract_audio_only: convAudioOnly,
        },
      });
      if (out) statusMsg = `Converted: ${out}`;
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function runBackup() {
    if (!backupPath.trim()) return;
    await invokeSafe('backup_database', { destPath: backupPath.trim() });
    statusMsg = `Backup saved: ${backupPath.trim()}`;
  }

  async function runMigration() {
    if (!legacyDir.trim()) return;
    const report = await invokeSafe<unknown>('migrate_legacy_python', {
      pythonDataDir: legacyDir.trim(),
    });
    if (report) statusMsg = `Migration complete: ${JSON.stringify(report)}`;
  }

  const activeCount = $derived(
    downloads.filter((d) => d.state === 'downloading' || d.state === 'connecting').length
  );
  const completedCount = $derived(downloads.filter((d) => d.state === 'completed').length);
  const totalSpeed = $derived(
    downloads.reduce((sum, d) => sum + (d.state === 'downloading' ? d.speed_bps : 0), 0)
  );
</script>

<svelte:window onkeydown={onKey} />
<div class="app-shell">
  <aside class="sidebar">
    <div class="brand">
      <div class="brand-mark">K</div>
      <div>
        <div style="font-weight:700;font-size:0.95rem;">{t(settings.language, 'app_title')}</div>
        <div style="font-size:0.74rem;color:var(--text-muted);">KRB · Developer • Builder • Innovator · v2.2.0</div>
      </div>
    </div>

    <button class="nav-btn" class:active={activeTab === 'dashboard'} onclick={() => (activeTab = 'dashboard')}>
      {t(settings.language, 'add_url')}
    </button>
    <button class="nav-btn" class:active={activeTab === 'downloads'} onclick={() => (activeTab = 'downloads')}>
      {t(settings.language, 'downloads')} ({downloads.length})
    </button>
    <button class="nav-btn" class:active={activeTab === 'player'} onclick={() => (activeTab = 'player')}>
      Media Player
    </button>
    <button class="nav-btn" class:active={activeTab === 'library'} onclick={() => (activeTab = 'library')}>
      Library ({mediaLibrary.length})
    </button>
    <button class="nav-btn" class:active={activeTab === 'converter'} onclick={() => (activeTab = 'converter')}>
      Converter
    </button>
    <button class="nav-btn" class:active={activeTab === 'settings'} onclick={() => (activeTab = 'settings')}>
      {t(settings.language, 'settings')}
    </button>
    <button class="nav-btn" class:active={activeTab === 'about'} onclick={() => (activeTab = 'about')}>
      {t(settings.language, 'about')}
    </button>
    <label style="display:flex;gap:6px;align-items:center;font-size:0.85rem;">
      <input type="checkbox" bind:checked={settings.clipboard_monitor} onchange={savePreferences} />
      {t(settings.language, 'clipboard_monitor')}
    </label>
    <select bind:value={settings.language} onchange={savePreferences} aria-label="Language">
      <option value="ne">नेपाली</option><option value="en">English</option><option value="hi">हिन्दी</option>
    </select>
    <select bind:value={settings.theme} onchange={() => { applyTheme(); savePreferences(); }} aria-label="Theme">
      <option value="dark">{t(settings.language, 'dark')}</option>
      <option value="light">{t(settings.language, 'light')}</option>
      <option value="system">{t(settings.language, 'system')}</option>
      <option value="midnight">Midnight</option><option value="arctic">Arctic</option>
      <option value="ocean">Ocean</option><option value="emerald">Emerald</option>
      <option value="aurora">Aurora</option><option value="sunset">Sunset</option>
      <option value="graphite">Graphite</option><option value="glass">Glass</option>
    </select>
  </aside>

  <main class="main">
    {#if statusMsg}
      <div class="card" style="border-color:rgba(52,211,153,0.4);color:var(--success);font-size:0.86rem;">
        {statusMsg}
      </div>
    {/if}

    {#if activeTab === 'dashboard'}
      <h1>{t(settings.language, 'app_title')}</h1>
      <p style="color:var(--text-muted);margin-top:-12px;">{t(settings.language, 'tagline')}</p>
      <div class="stats-grid">
        <div class="card"><div style="color:var(--text-muted);font-size:0.82rem;">{t(settings.language, 'status_downloading')}</div><div style="font-size:1.7rem;font-weight:700;">{activeCount}</div></div>
        <div class="card"><div style="color:var(--text-muted);font-size:0.82rem;">{t(settings.language, 'status_completed')}</div><div style="font-size:1.7rem;font-weight:700;">{completedCount}</div></div>
        <div class="card"><div style="color:var(--text-muted);font-size:0.82rem;">{t(settings.language, 'speed')}</div><div style="font-size:1.7rem;font-weight:700;">{formatBytes(totalSpeed)}/s</div></div>
        <div class="card"><div style="color:var(--text-muted);font-size:0.82rem;">Segments</div><div style="font-size:1.7rem;font-weight:700;">{settings.segments}</div></div>
      </div>

      <section class="card">
        <h2 style="margin-bottom:12px;">{t(settings.language, 'add_url')}</h2>
        <div style="display:grid;grid-template-columns:1fr 220px 100px auto;gap:10px;">
          <input type="url" placeholder="https://example.org/file.iso" bind:value={urlInput} />
          <input type="text" placeholder="Optional filename" bind:value={filenameInput} />
          <input type="number" min="1" max="32" bind:value={segmentsInput} aria-label="Segments" />
          <button class="btn" onclick={addDownload}>{t(settings.language, 'start')}</button>
        </div>
        {#if errorMsg}
          <p style="color:var(--danger);margin-top:8px;font-size:0.86rem;">{errorMsg}</p>
        {/if}
      </section>
    {/if}

    {#if activeTab === 'downloads'}
      <section class="card">
        <div style="display:grid;grid-template-columns:1fr 200px 90px auto;gap:10px;">
          <input type="url" placeholder="https://example.org/file.iso" bind:value={urlInput} />
          <input type="text" placeholder="Optional filename" bind:value={filenameInput} />
          <input type="number" min="1" max="32" bind:value={segmentsInput} aria-label="Segments" />
          <button class="btn" onclick={addDownload}>{t(settings.language, 'add_url')}</button>
        </div>
        {#if errorMsg}<p style="color:var(--danger);margin-top:8px;font-size:0.86rem;">{errorMsg}</p>{/if}
      </section>
      <section class="card" aria-label="Speed graph">
        <div style="color:var(--text-muted);font-size:0.82rem;">{t(settings.language, 'speed')} · {formatBytes(totalSpeed)}/s</div>
        <svg viewBox="0 0 600 80" style="width:100%;height:80px;" preserveAspectRatio="none">
          {#if speedHistory.length > 1}
            {@const peak = Math.max(...speedHistory, 1)}
            <polyline fill="none" stroke="var(--accent)" stroke-width="2"
              points={speedHistory.map((v,i)=>`${(i/(speedHistory.length-1))*600},${74-(v/peak)*64}`).join(' ')} />
          {/if}
        </svg>
      </section>
      <h1>{t(settings.language, 'downloads')}</h1>
      {#if downloads.length === 0}
        <div class="card" style="color:var(--text-muted);">No downloads yet.</div>
      {:else}
        {#each downloads as item (item.id)}
          {@const pct = item.total_bytes ? Math.min(100, (item.downloaded_bytes / item.total_bytes) * 100) : 0}
          <div class="card" style="display:flex;flex-direction:column;gap:8px;">
            <div style="display:flex;justify-content:space-between;align-items:center;">
              <div>
                <strong>{item.filename}</strong>
                <div style="font-size:0.8rem;color:var(--text-muted);">{item.category} · {item.state}</div>
              </div>
              <div style="display:flex;gap:8px;">
                {#if item.state === 'downloading' || item.state === 'connecting' || item.state === 'queued'}
                  <button class="btn-ghost" onclick={() => invokeSafe('pause_download', { id: item.id })}>{t(settings.language, 'pause')}</button>
                {/if}
                {#if item.state === 'paused' || item.state === 'failed'}
                  <button class="btn-ghost" onclick={() => invokeSafe('resume_download', { id: item.id })}>{t(settings.language, 'resume')}</button>
                {/if}
                {#if item.state !== 'completed' && item.state !== 'cancelled'}
                  <button class="btn-ghost" onclick={() => invokeSafe('cancel_download', { id: item.id })}>{t(settings.language, 'cancel')}</button>
                {/if}
                <button class="btn-ghost" onclick={() => removeDownload(item.id)}>Delete</button>
              </div>
            </div>
            <div class="progress-track"><div class="progress-fill" style={`width:${pct.toFixed(1)}%`}></div></div>
            <div style="font-size:0.8rem;color:var(--text-muted);display:flex;justify-content:space-between;">
              <span>{formatBytes(item.downloaded_bytes)} / {item.total_bytes ? formatBytes(item.total_bytes) : t(settings.language, 'unknown')}</span>
              <span>{formatBytes(item.speed_bps)}/s {item.eta_seconds != null ? `· ${t(settings.language, 'eta')} ${item.eta_seconds}s` : ''}</span>
            </div>
          </div>
        {/each}
      {/if}
    {/if}

    {#if activeTab === 'player'}
      <h1>Media Player</h1>
      <MediaPlayer src={activeMediaSrc} title={activeMediaTitle || 'KRB Cinema Player'} />
    {/if}

    {#if activeTab === 'library'}
      <h1>Media Library</h1>
      {#if mediaLibrary.length === 0}
        <div class="card" style="color:var(--text-muted);">Completed video and audio files appear here automatically.</div>
      {:else}
        <div class="stats-grid">
          {#each mediaLibrary as media (media.id)}
            <div class="card">
              <strong>{media.title}</strong>
              <div style="font-size:0.8rem;color:var(--text-muted);margin:6px 0;">
                {media.media_type} · {formatBytes(media.size_bytes)}
              </div>
              <button class="btn" onclick={() => { activeMediaSrc = media.path; activeMediaTitle = media.title; activeTab = 'player'; }}>
                Play
              </button>
            </div>
          {/each}
        </div>
      {/if}
    {/if}

    {#if activeTab === 'converter'}
      <h1>Media Converter & Inspector</h1>
      <section class="card" style="display:grid;gap:12px;max-width:680px;">
        <input type="text" placeholder="Input media path" bind:value={convInput} />
        <input type="text" placeholder="Output media path" bind:value={convOutput} />
        <label style="display:flex;gap:8px;align-items:center;">
          <input type="checkbox" bind:checked={convAudioOnly} />
          <span>Extract audio only (AAC)</span>
        </label>
        <div style="display:flex;gap:10px;">
          <button class="btn-ghost" onclick={runProbe}>Inspect (ffprobe)</button>
          <button class="btn" onclick={runConvert}>Convert (ffmpeg)</button>
        </div>
        {#if probeResult}
          <pre style="font-size:0.78rem;overflow:auto;background:#050811;padding:12px;border-radius:8px;">{probeResult}</pre>
        {/if}
      </section>
    {/if}

    {#if activeTab === 'settings'}
      <h1>{t(settings.language, 'settings')}</h1>
      <section class="card" style="display:grid;gap:14px;max-width:680px;">
        <label style="display:flex;justify-content:space-between;align-items:center;">
          <span>{t(settings.language, 'language')}</span>
          <select bind:value={settings.language}>
            {#each SUPPORTED_LOCALES as loc}
              <option value={loc.code}>{loc.label}</option>
            {/each}
          </select>
        </label>
        <label style="display:flex;justify-content:space-between;align-items:center;">
          <span>{t(settings.language, 'theme')}</span>
          <select bind:value={settings.theme}>
            <option value="dark">{t(settings.language, 'dark')}</option>
            <option value="light">{t(settings.language, 'light')}</option>
            <option value="system">{t(settings.language, 'system')}</option>
            <option value="midnight">Midnight Black</option>
            <option value="arctic">Arctic White</option>
            <option value="ocean">Ocean Blue</option>
            <option value="emerald">Emerald</option>
            <option value="aurora">Aurora</option>
            <option value="sunset">Sunset</option>
            <option value="graphite">Graphite</option>
            <option value="glass">Glass Fluent</option>
          </select>
        </label>
        <label style="display:flex;justify-content:space-between;align-items:center;">
          <span>{t(settings.language, 'settings_max_concurrent')}</span>
          <input type="number" min="1" max="16" bind:value={settings.max_concurrent} />
        </label>
        <label style="display:flex;justify-content:space-between;align-items:center;">
          <span>Segments per download (1–32)</span>
          <input type="number" min="1" max="32" bind:value={settings.segments} />
        </label>
        <label style="display:flex;justify-content:space-between;align-items:center;">
          <span>{t(settings.language, 'settings_speed_limit')}</span>
          <input type="number" min="0" bind:value={settings.speed_limit_bps} />
        </label>
        <label style="display:flex;justify-content:space-between;align-items:center;">
          <span>{t(settings.language, 'settings_schedule_start')}</span>
          <input type="text" placeholder="YYYY-MM-DD HH:MM" bind:value={settings.schedule_start_at} />
        </label>
        <label style="display:flex;justify-content:space-between;align-items:center;">
          <span>{t(settings.language, 'settings_schedule_stop')}</span>
          <input type="text" placeholder="YYYY-MM-DD HH:MM" bind:value={settings.schedule_stop_at} />
        </label>
        <label style="display:flex;gap:8px;align-items:center;">
          <input type="checkbox" bind:checked={settings.clipboard_monitor} />
          <span>{t(settings.language, 'clipboard_monitor')}</span>
        </label>
        <label style="display:flex;gap:8px;align-items:center;">
          <input type="checkbox" bind:checked={settings.reduce_motion} />
          <span>{t(settings.language, 'reduce_motion')}</span>
        </label>
        <label style="display:flex;gap:8px;align-items:center;">
          <input style="flex:1;" type="text" bind:value={settings.download_directory} placeholder="Download folder" />
          <button class="btn-ghost" onclick={browseFolder}>{t(settings.language, 'browse')}</button>
        </label>
        <label style="display:flex;gap:8px;align-items:center;"><input type="checkbox" bind:checked={settings.auto_categorize} /><span>Auto categorize</span></label>
        <label style="display:flex;gap:8px;align-items:center;"><input type="checkbox" bind:checked={settings.auto_add_to_library} /><span>Auto add to media library</span></label>
        <label style="display:flex;gap:8px;align-items:center;"><input type="checkbox" bind:checked={settings.update_checks} /><span>Update checks</span></label>
        <label style="display:flex;gap:8px;align-items:center;"><input type="checkbox" bind:checked={settings.shutdown_when_done} /><span>Shutdown when done</span></label>
        <div style="display:flex;gap:10px;">
          <button class="btn" onclick={savePreferences}>{t(settings.language, 'save_settings')}</button>
          <button class="btn-ghost" onclick={checkUpdate}>Check update</button>
        </div>
      </section>

      <section class="card" style="display:grid;gap:10px;max-width:680px;">
        <h2>{t(settings.language, 'browser_handoff')}</h2>
        <div style="display:flex;gap:8px;">
          <input style="flex:1;" type="text" placeholder="chrome-extension://..." bind:value={extensionOrigin} />
          <button class="btn" onclick={startPairing}>{t(settings.language, 'start_handoff')}</button>
        </div>
        {#if pairingToken}
          <code style="font-size:0.76rem;word-break:break-all;background:#050811;padding:8px;border-radius:6px;">{pairingToken}</code>
        {/if}
      </section>

      <section class="card" style="display:grid;gap:10px;max-width:680px;">
        <h2>Database Backup & Legacy Python Migration</h2>
        <div style="display:flex;gap:8px;">
          <input style="flex:1;" type="text" placeholder="Backup destination path (.db)" bind:value={backupPath} />
          <button class="btn-ghost" onclick={runBackup}>Backup DB</button>
        </div>
        <div style="display:flex;gap:8px;">
          <input style="flex:1;" type="text" placeholder="Legacy Python data folder" bind:value={legacyDir} />
          <button class="btn-ghost" onclick={runMigration}>Migrate Python v0.5</button>
        </div>
      </section>
    {/if}

    {#if activeTab === 'about'}
      <h1>{t(settings.language, 'about')}</h1>
      <section class="card" style="display:grid;gap:8px;max-width:620px;">
        <strong>{t(settings.language, 'app_title')} · v2.2.0</strong>
        <p style="color:var(--text-muted);font-size:0.9rem;">{t(settings.language, 'about_summary')}</p>
        <p style="font-size:0.86rem;"><strong>KRB</strong><br />Developer • Builder • Innovator</p>
        <p style="font-size:0.86rem;"><strong>Khemraj Bhattarai</strong><br />Founder &amp; Independent Software Developer<br />Khemraj73@gmail.com</p>
        <p style="font-size:0.86rem;font-style:italic;">Building Innovative Digital Experiences</p>
        <p style="font-size:0.86rem;">{t(settings.language, 'license_label')}: MIT</p>
        <p style="color:var(--warn);font-size:0.82rem;">{t(settings.language, 'disclaimer')}</p>
      </section>
    {/if}
    <footer style="color:var(--text-muted);font-size:0.82rem;">{t(settings.language, 'disclaimer')}</footer>
  </main>
</div>
{#if showFirstRun}
  <div style="position:fixed;inset:0;background:rgba(0,0,0,.55);display:grid;place-items:center;z-index:50;">
    <section class="card" style="max-width:560px;display:grid;gap:12px;">
      <h2>{t(settings.language, 'welcome_title')}</h2>
      <p>{t(settings.language, 'welcome_text')}</p>
      <p style="color:var(--text-muted);font-size:0.85rem;">{t(settings.language, 'disclaimer')}</p>
      <div style="display:flex;gap:8px;">
        <input style="flex:1;" type="text" bind:value={settings.download_directory} placeholder="Download folder" />
        <button class="btn-ghost" onclick={browseFolder}>{t(settings.language, 'browse')}</button>
      </div>
      <button class="btn" onclick={finishFirstRun}>{t(settings.language, 'continue_setup')}</button>
    </section>
  </div>
{/if}
