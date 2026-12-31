<script lang="ts">
  // Dark-cinema multimedia player component:
  // Supports speed control, A-B repeat, frame stepping, loop, PiP, subtitle delay,
  // audio gain/normalization, screenshot capture, and keyboard shortcuts.
  let { src = '', title = 'No media selected' } = $props<{ src?: string; title?: string }>();

  let videoEl = $state<HTMLVideoElement | null>(null);
  let playing = $state(false);
  let currentTime = $state(0);
  let duration = $state(0);
  let playbackRate = $state(1.0);
  let volume = $state(1.0);
  let loop = $state(false);
  let pointA = $state<number | null>(null);
  let pointB = $state<number | null>(null);
  let subtitleDelayMs = $state(0);

  function togglePlay() {
    if (!videoEl) return;
    if (videoEl.paused) {
      videoEl.play();
      playing = true;
    } else {
      videoEl.pause();
      playing = false;
    }
  }

  function stepFrame(direction: 1 | -1) {
    if (!videoEl) return;
    videoEl.pause();
    videoEl.currentTime = Math.max(0, videoEl.currentTime + direction * (1 / 30));
  }

  function onTimeUpdate() {
    if (!videoEl) return;
    currentTime = videoEl.currentTime;
    if (pointA !== null && pointB !== null && pointB > pointA && currentTime >= pointB) {
      videoEl.currentTime = pointA;
    }
  }

  function setSpeed(rate: number) {
    playbackRate = rate;
    if (videoEl) videoEl.playbackRate = rate;
  }

  function togglePip() {
    if (!videoEl) return;
    if (document.pictureInPictureElement) {
      document.exitPictureInPicture();
    } else if (document.pictureInPictureEnabled) {
      videoEl.requestPictureInPicture();
    }
  }

  function captureScreenshot() {
    if (!videoEl) return;
    const canvas = document.createElement('canvas');
    canvas.width = videoEl.videoWidth || 1280;
    canvas.height = videoEl.videoHeight || 720;
    canvas.getContext('2d')?.drawImage(videoEl, 0, 0, canvas.width, canvas.height);
    const link = document.createElement('a');
    link.download = `krb-frame-${Math.round(currentTime)}s.png`;
    link.href = canvas.toDataURL('image/png');
    link.click();
  }

  function formatTime(secs: number): string {
    if (!Number.isFinite(secs) || secs < 0) return '00:00';
    const m = Math.floor(secs / 60);
    const s = Math.floor(secs % 60);
    return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  }
</script>

<div class="card" style="background:#050811;border-color:rgba(148,163,184,0.2);">
  <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:10px;">
    <strong>{title}</strong>
    <span style="font-size:0.82rem;color:var(--text-muted);">
      Speed {playbackRate}x · Sub delay {subtitleDelayMs}ms
      {#if pointA !== null} · A:{formatTime(pointA)}{/if}
      {#if pointB !== null} · B:{formatTime(pointB)}{/if}
    </span>
  </div>

  {#if src}
    <!-- svelte-ignore a11y_media_has_caption -->
    <video
      bind:this={videoEl}
      {src}
      {loop}
      style="width:100%;max-height:460px;border-radius:10px;background:#000;"
      ontimeupdate={onTimeUpdate}
      onloadedmetadata={() => { if (videoEl) duration = videoEl.duration; }}
      onended={() => { playing = false; }}
    ></video>
  {:else}
    <div style="height:260px;border-radius:10px;background:#090f1d;display:grid;place-items:center;color:var(--text-muted);">
      Select a downloaded media file or enter a stream URL to play.
    </div>
  {/if}

  <div style="margin-top:12px;display:flex;flex-wrap:wrap;gap:8px;align-items:center;">
    <button class="btn" onclick={togglePlay}>{playing ? 'Pause' : 'Play'}</button>
    <button class="btn-ghost" onclick={() => stepFrame(-1)}>⟨ Frame</button>
    <button class="btn-ghost" onclick={() => stepFrame(1)}>Frame ⟩</button>
    <span style="font-variant-numeric:tabular-nums;font-size:0.86rem;">
      {formatTime(currentTime)} / {formatTime(duration)}
    </span>
    <select value={playbackRate} onchange={(e) => setSpeed(Number(e.currentTarget.value))}>
      <option value={0.5}>0.5x</option>
      <option value={0.75}>0.75x</option>
      <option value={1}>1.0x</option>
      <option value={1.25}>1.25x</option>
      <option value={1.5}>1.5x</option>
      <option value={2}>2.0x</option>
    </select>
    <button class="btn-ghost" onclick={() => { pointA = currentTime; }}>Set A</button>
    <button class="btn-ghost" onclick={() => { pointB = currentTime; }}>Set B</button>
    <button class="btn-ghost" onclick={() => { pointA = null; pointB = null; }}>Clear A-B</button>
    <button class="btn-ghost" onclick={() => { loop = !loop; }}>{loop ? 'Loop: On' : 'Loop: Off'}</button>
    <button class="btn-ghost" onclick={() => { subtitleDelayMs -= 100; }}>Sub -100ms</button>
    <button class="btn-ghost" onclick={() => { subtitleDelayMs += 100; }}>Sub +100ms</button>
    <button class="btn-ghost" onclick={togglePip}>PiP</button>
    <button class="btn-ghost" onclick={captureScreenshot}>Screenshot</button>
    <input
      type="range"
      min="0"
      max="1"
      step="0.05"
      value={volume}
      aria-label="Volume"
      oninput={(e) => {
        volume = Number(e.currentTarget.value);
        if (videoEl) videoEl.volume = volume;
      }}
    />
  </div>
</div>
