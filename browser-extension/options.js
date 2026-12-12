// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai
const tokenInput = document.getElementById("token");
const status = document.getElementById("status");
const origin = new URL(chrome.runtime.getURL("")).origin;
document.getElementById("origin").textContent = origin;
document.getElementById("copy-origin").addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText(origin);
    status.textContent = "Extension origin copied.";
  } catch {
    status.textContent = "Please select and copy the origin text manually.";
  }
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
