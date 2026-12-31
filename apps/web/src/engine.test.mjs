import test from 'node:test';
import assert from 'node:assert/strict';
import {
  formatBytes,
  formatEta,
  parseContentRange,
  parseUrl,
  redactUrl,
  safeFilename,
} from './engine.mjs';

test('parseUrl accepts HTTPS and rejects embedded credentials and file://', () => {
  const ok = parseUrl('https://example.org/archive.zip');
  assert.equal(ok.hostname, 'example.org');
  assert.throws(() => parseUrl('https://user:pass@example.org/a'));
  assert.throws(() => parseUrl('file:///etc/passwd'));
});

test('redactUrl strips query, fragment, and credentials', () => {
  assert.equal(
    redactUrl('https://user:secret@example.org/file.bin?token=abc#top'),
    'https://example.org/file.bin'
  );
});

test('safeFilename sanitizes path traversal and Windows reserved names', () => {
  assert.equal(safeFilename('../../secret?.txt'), 'secret_.txt');
  assert.equal(safeFilename('CON.txt'), '_CON.txt');
  assert.equal(safeFilename(''), 'download.bin');
});

test('formatBytes and formatEta return human-readable output', () => {
  assert.equal(formatBytes(0), '0 B');
  assert.equal(formatBytes(2048), '2.0 KiB');
  assert.equal(formatEta(1000, 100), '10s');
  assert.equal(formatEta(1000, 0), '—');
});

test('parseContentRange parses valid HTTP 206 headers', () => {
  assert.deepEqual(parseContentRange('bytes 0-1023/4096'), {
    start: 0,
    end: 1023,
    total: 4096,
  });
  assert.equal(parseContentRange('invalid'), null);
});
