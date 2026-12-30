// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
// Every language must define exactly the same keys and placeholders.
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
const load = (l) => JSON.parse(readFileSync(new URL(`./locales/${l}.json`, import.meta.url), "utf8"));
const en = load("en");
for (const lang of ["ne", "hi"]) {
  const other = load(lang);
  assert.deepEqual(Object.keys(other).sort(), Object.keys(en).sort(), `${lang} keys differ from en`);
  for (const [k, v] of Object.entries(en)) {
    const ph = (s) => (s.match(/\{\w+\}/g) || []).sort().join();
    assert.equal(ph(other[k]), ph(v), `${lang}.${k} placeholders`);
  }
}
const src = readFileSync(new URL("./app.ts", import.meta.url), "utf8");
for (const m of src.matchAll(/\bt\("([a-z0-9_]+)"/g)) assert.ok(m[1] in en, `missing key used in app.ts: ${m[1]}`);
for (const m of readFileSync(new URL("../ui/index.html", import.meta.url), "utf8").matchAll(/data-i18n(?:-ph|-title)?="([a-z0-9_]+)"/g))
  assert.ok(m[1] in en, `missing key used in index.html: ${m[1]}`);
console.log(`i18n OK: ${Object.keys(en).length} keys × 3 languages`);
