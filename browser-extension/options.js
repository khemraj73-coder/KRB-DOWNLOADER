// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai
const tokenInput = document.getElementById("token");
const status = document.getElementById("status");
const origin = new URL(chrome.runtime.getURL("")).origin;
const originInput = document.getElementById("origin");
originInput.value = origin;
document.getElementById("select-origin").addEventListener("click", () => {
  originInput.focus();
  originInput.select();
  status.textContent = "Origin selected. Copy it and paste it into the desktop app.";
});
chrome.storage.local.get("token").then(({ token }) => {
  if (token) tokenInput.value = token;
});
document.getElementById("save").addEventListener("click", async () => {
  const token = tokenInput.value.trim();
  if (token.length < 32) {
    status.textContent = "The pairing token must be at least 32 characters.";
    return;
  }
  await chrome.storage.local.set({ token });
  status.textContent = "Pairing token saved locally.";
});
