<script lang="ts">
  import { formatBytes, parseUrl, redactUrl, safeFilename } from './engine.mjs';

  interface WebJob {
    id: string;
    url: string;
    filename: string;
    status: 'queued' | 'handed-to-browser' | 'error';
    bytes: number;
    error?: string;
  }

  let rawUrl = $state('');
  let customName = $state('');
  let formError = $state('');
  let jobs = $state<WebJob[]>([]);

  function startBrowserDownload() {
    formError = '';
    try {
      const parsed = parseUrl(rawUrl);
      const inferred = parsed.pathname.split('/').pop() || 'download.bin';
      const filename = safeFilename(customName.trim() || inferred);
      const a = document.createElement('a');
      a.href = parsed.toString();
      a.download = filename;
      a.rel = 'noopener noreferrer';
      a.click();
      jobs = [
        {
          id: crypto.randomUUID(),
          url: redactUrl(parsed.toString()),
          filename,
          status: 'handed-to-browser',
          bytes: 0,
        },
        ...jobs,
      ];
      rawUrl = '';
      customName = '';
    } catch (err) {
      formError = err instanceof Error ? err.message : String(err);
    }
  }
</script>

<main style="max-width:760px;margin:40px auto;padding:20px;font-family:system-ui,sans-serif;color:#f1f5f9;">
  <h1>KRB DOWNLOADER · Web PWA</h1>
  <p style="color:#94a3b8;"><strong>KRB</strong> · Developer • Builder • Innovator<br />Khemraj Bhattarai · Founder &amp; Independent Software Developer<br /><em>Building Innovative Digital Experiences</em></p>
  <p style="color:#94a3b8;margin-bottom:20px;">
    Browser-sandboxed direct downloads. For multi-connection segmented downloads, FTP/FTPS, HLS, and FFmpeg tools, use the native desktop app.
  </p>

  <form onsubmit={(e) => { e.preventDefault(); startBrowserDownload(); }} style="display:grid;gap:10px;margin-bottom:24px;">
    <input type="url" bind:value={rawUrl} placeholder="https://example.org/file.zip" style="padding:10px;border-radius:8px;border:1px solid #334155;background:#0f172a;color:#fff;" />
    <input type="text" bind:value={customName} placeholder="Optional filename" style="padding:10px;border-radius:8px;border:1px solid #334155;background:#0f172a;color:#fff;" />
    <button type="submit" style="padding:10px 16px;border-radius:8px;border:none;background:#38bdf8;color:#082f49;font-weight:600;cursor:pointer;">Download</button>
    {#if formError}
      <p style="color:#f87171;">{formError}</p>
    {/if}
  </form>

  <h2>Recent ({jobs.length})</h2>
  <ul style="list-style:none;padding:0;display:grid;gap:8px;">
    {#each jobs as job (job.id)}
      <li style="padding:12px;border-radius:8px;background:#1e293b;">
        <strong>{job.filename}</strong>
        <div style="font-size:0.82rem;color:#94a3b8;">{job.url} · {job.status} · {formatBytes(job.bytes)}</div>
      </li>
    {/each}
  </ul>
</main>
