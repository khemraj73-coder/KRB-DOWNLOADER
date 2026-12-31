// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
// Pure ESM browser-safe download utilities shared across Web PWA & tests.

const WINDOWS_RESERVED = new Set([
  'CON', 'PRN', 'AUX', 'NUL',
  'COM1', 'COM2', 'COM3', 'COM4', 'COM5', 'COM6', 'COM7', 'COM8', 'COM9',
  'LPT1', 'LPT2', 'LPT3', 'LPT4', 'LPT5', 'LPT6', 'LPT7', 'LPT8', 'LPT9',
]);

export function parseUrl(raw) {
  const trimmed = String(raw || '').trim();
  if (!trimmed || trimmed.length > 8192) throw new Error('Invalid URL length');
  const url = new URL(trimmed);
  if (url.username || url.password) throw new Error('Embedded credentials are not allowed');
  if (url.protocol !== 'http:' && url.protocol !== 'https:') {
    throw new Error('Only HTTP/HTTPS URLs are supported in the browser');
  }
  return url;
}

export function redactUrl(raw) {
  try {
    const url = new URL(raw);
    url.username = '';
    url.password = '';
    url.search = '';
    url.hash = '';
    return url.toString();
  } catch {
    return '<invalid-url>';
  }
}

export function safeFilename(input) {
  const base = String(input || 'download.bin').split(/[/\\]/).pop() || 'download.bin';
  let cleaned = base.replace(/[<>:"/\\|?*\x00-\x1f]/g, '_').replace(/^[.\s]+|[.\s]+$/g, '');
  if (!cleaned) cleaned = 'download.bin';
  if (cleaned.length > 180) cleaned = cleaned.slice(0, 180);
  const stem = cleaned.split('.')[0].toUpperCase();
  if (WINDOWS_RESERVED.has(stem)) cleaned = `_${cleaned}`;
  return cleaned;
}

export function formatBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  const i = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  return `${(bytes / 1024 ** i).toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

export function formatEta(remainingBytes, speedBps) {
  if (!Number.isFinite(remainingBytes) || !Number.isFinite(speedBps) || speedBps <= 0) return '—';
  const secs = Math.max(0, Math.round(remainingBytes / speedBps));
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return m > 0 ? `${m}m ${s}s` : `${s}s`;
}

export function parseContentRange(header) {
  const m = /^bytes\s+(\d+)-(\d+)\/(\d+|\*)$/i.exec(String(header || '').trim());
  if (!m) return null;
  return {
    start: Number(m[1]),
    end: Number(m[2]),
    total: m[3] === '*' ? null : Number(m[3]),
  };
}
