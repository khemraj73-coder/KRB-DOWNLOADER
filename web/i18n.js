// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai
export const STRINGS = {
  ne: {
    app: "KRB DOWNLOADER", tagline: "लिङ्क टाँस्नुहोस्, एउटै बटन थिच्नुहोस्, फाइल उड्छ।",
    add: "डाउनलोड थप्नुहोस्", urls: "डाउनलोड लिङ्क (एक लाइनमा एउटा)", name: "फाइलको नाम (ऐच्छिक)", start: "सुरु गर्नुहोस्",
    paste: "क्लिपबोर्डबाट टाँस्नुहोस्", downloads: "डाउनलोडहरू", history: "इतिहास", settings: "सेटिङ", empty: "अहिले कुनै डाउनलोड छैन।",
    pause: "रोक्नुहोस्", resume: "जारी राख्नुहोस्", cancel: "रद्द", save: "फाइल सुरक्षित गर्नुहोस्", remove: "हटाउनुहोस्", retry: "फेरि प्रयास",
    queued: "लाइनमा", downloading: "डाउनलोड हुँदै", paused: "रोकिएको", completed: "सकियो", failed: "असफल", cancelled: "रद्द भयो",
    speed: "गति", eta: "बाँकी समय", language: "भाषा", theme: "थिम", dark: "गाढा", light: "उज्यालो", system: "प्रणाली", reduce: "गति घटाउनुहोस् (animation बन्द)",
    invalid: "मान्य HTTP वा HTTPS लिङ्क राख्नुहोस्।", cors: "यो सर्भरले वेब पेजबाट डाउनलोड रोक्छ (CORS)। डेस्कटप वा मोबाइल एप प्रयोग गर्नुहोस्।",
    disclaimer: "आफूलाई अनुमति भएका फाइल मात्र डाउनलोड गर्नुहोस्। प्रतिलिपि अधिकार र वेबसाइटका नियम मान्नुहोस्।",
    privacy: "कुनै telemetry, विज्ञापन वा खाता छैन। इतिहासमा लिङ्कको query भाग राखिँदैन।", install: "एप इन्स्टल गर्नुहोस्", clear: "इतिहास खाली गर्नुहोस्",
    folder: "सुरक्षित गर्ने ठाउँ छान्नुहोस्", folderNote: "ब्राउजरले अनुमति दिए सिधै फाइलमा लेखिन्छ, नत्र डाउनलोड सकिएपछि सुरक्षित गर्न सकिन्छ।",
    updateReady: "नयाँ संस्करण तयार छ", updateReload: "रिलोड गर्नुहोस्", updateLater: "पछि", offline: "इन्टरनेट छैन — जोडिएपछि आफैं हुन्छ। सबै मुख्य काम चलिरहन्छन्।", online: "इन्टरनेट फेरि जोडियो।",
    maker: "KRB · Khemraj Bhattarai", added: "थपियो", http: "सर्भर त्रुटि", range_mismatch: "सर्भरले रेन्ज मिलाएन", size_mismatch: "साइज मिलेन"
  },
  en: {
    app: "KRB DOWNLOADER", tagline: "Paste a link, press one button, watch it fly.",
    add: "Add download", urls: "Download links (one per line)", name: "File name (optional)", start: "Start",
    paste: "Paste from clipboard", downloads: "Downloads", history: "History", settings: "Settings", empty: "No downloads yet.",
    pause: "Pause", resume: "Resume", cancel: "Cancel", save: "Save file", remove: "Remove", retry: "Retry",
    queued: "Queued", downloading: "Downloading", paused: "Paused", completed: "Completed", failed: "Failed", cancelled: "Cancelled",
    speed: "Speed", eta: "ETA", language: "Language", theme: "Theme", dark: "Dark", light: "Light", system: "System", reduce: "Reduce motion (no animation)",
    invalid: "Enter a valid HTTP or HTTPS link.", cors: "This server blocks downloads from web pages (CORS). Use the desktop or mobile app instead.",
    disclaimer: "Download only files you are authorised to access. Respect copyright and website terms.",
    privacy: "No telemetry, ads or accounts. History never keeps a link's query string.", install: "Install app", clear: "Clear history",
    folder: "Choose where to save", folderNote: "When the browser allows it the file is written straight to disk; otherwise you save it when the download finishes.",
    updateReady: "A new version is ready", updateReload: "Reload", updateLater: "Later", offline: "No internet. It will resume by itself when connected. Everything else keeps working.", online: "Back online.",
    maker: "KRB · Khemraj Bhattarai", added: "Added", http: "Server error", range_mismatch: "Server range mismatch", size_mismatch: "Size mismatch"
  }
};
export function t(lang, key) { return (STRINGS[lang] && STRINGS[lang][key]) || STRINGS.en[key] || key; }
