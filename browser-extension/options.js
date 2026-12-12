// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai
const tokenInput = document.getElementById("token");
const status = document.getElementById("status");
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
