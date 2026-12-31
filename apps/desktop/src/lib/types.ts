export type DownloadState =
  | 'queued'
  | 'connecting'
  | 'downloading'
  | 'paused'
  | 'waiting_retry'
  | 'merging'
  | 'verifying'
  | 'completed'
  | 'failed'
  | 'cancelled';

export interface DownloadItem {
  id: string;
  url: string;
  filename: string;
  destination_dir: string;
  category: string;
  state: DownloadState;
  total_bytes: number | null;
  downloaded_bytes: number;
  speed_bps: number;
  eta_seconds: number | null;
  error: string | null;
  created_at: string;
}

export interface MediaItem {
  id: string;
  path: string;
  title: string;
  media_type: string;
  duration_seconds: number | null;
  width: number | null;
  height: number | null;
  video_codec: string | null;
  audio_codec: string | null;
  size_bytes: number;
  last_position_seconds: number;
  favorite: boolean;
}

export interface AppSettings {
  language: 'ne' | 'en' | 'hi';
  theme: 'dark'|'light'|'system'|'midnight'|'arctic'|'ocean'|'emerald'|'aurora'|'sunset'|'graphite'|'glass';
  accent_color: string;
  max_concurrent: number;
  segments: number;
  speed_limit_bps: number;
  download_directory: string;
  clipboard_monitor: boolean;
  reduce_motion: boolean;
  auto_categorize: boolean;
  auto_add_to_library: boolean;
  browser_handoff_enabled: boolean;
  update_checks: boolean;
  first_run: boolean;
  shutdown_when_done: boolean;
  buffer_size_kib: number;
  max_retries: number;
  browser_handoff_port: number;
  schedule_start_at: string | null;
  schedule_stop_at: string | null;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  const i = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  return `${(bytes / 1024 ** i).toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}
