// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
// Bundles the locale JSON files into ui/i18n.js (offline, no fetch at runtime).
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
const here = dirname(fileURLToPath(import.meta.url));
const out = {};
for (const lang of ["ne", "en", "hi"]) out[lang] = JSON.parse(readFileSync(join(here, "locales", `${lang}.json`), "utf8"));
writeFileSync(join(here, "..", "ui", "i18n.js"), `// Generated from ui-src/locales — do not edit.\nexport const LOCALES = ${JSON.stringify(out)};\n`);
