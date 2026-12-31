// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai
chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({
    id: "krb-download-selected-link",
    title: "Download link with KRB DOWNLOADER",
    contexts: ["link"]
  });
});

chrome.contextMenus.onClicked.addListener(async (info) => {
  if (info.menuItemId !== "krb-download-selected-link" || !info.linkUrl) return;
  let url;
  try {
    url = new URL(info.linkUrl);
  } catch {
    return;
  }
  if (!["http:", "https:"].includes(url.protocol) || url.username || url.password) return;
  const { token } = await chrome.storage.local.get("token");
  if (!token) {
    chrome.runtime.openOptionsPage();
    return;
  }
  try {
    const response = await fetch("http://127.0.0.1:8765/download", {
      method: "POST",
      headers: {
        "Authorization": `Bearer ${token}`,
        "Content-Type": "application/json"
      },
      body: JSON.stringify({ url: url.href })
    });
    if (!response.ok) console.warn("KRB handoff rejected:", response.status);
  } catch {
    console.warn("KRB DOWNLOADER desktop app is not reachable.");
  }
});
