# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Update popup + background checker for the desktop app (never blocks startup)."""
from __future__ import annotations

import os
import queue
import subprocess
import sys
import tempfile
import threading
import urllib.request
import webbrowser
from pathlib import Path

import customtkinter as ctk

from krb_downloader.updater import RECHECK_MS, UpdateInfo, check_for_update

FIRST_CHECK_MS = 4000      # after the window is up; startup never waits on the network
RETRY_MS = (60_000, 300_000)  # back-off when offline, then the 6-hour cycle


class UpdateController:
    def __init__(self, app) -> None:
        self.app = app
        self.results: queue.Queue = queue.Queue()
        self.shown: str = ""
        self.failures = 0

    def start(self) -> None:
        if self.app.settings.get("update_checks", True):
            self.app.after(FIRST_CHECK_MS, self._spawn)

    def _spawn(self) -> None:
        threading.Thread(target=lambda: self.results.put(check_for_update()), daemon=True).start()
        self.app.after(700, self._poll)

    def _poll(self) -> None:
        try:
            info = self.results.get_nowait()
        except queue.Empty:
            self.app.after(700, self._poll)
            return
        if info is not None:
            self.failures = 0
            skipped = self.app.settings.get("update_skip_version", "")
            if info.version != skipped and info.version != self.shown:
                self.shown = info.version
                self.show(info)
            self.app.after(RECHECK_MS, self._spawn)
        else:
            # up to date and offline look the same here: retry twice soon, then every 6 h
            delay = RETRY_MS[self.failures] if self.failures < len(RETRY_MS) else RECHECK_MS
            self.failures += 1
            self.app.after(delay, self._spawn)

    def show(self, info: UpdateInfo) -> None:
        app = self.app
        tr = app.tr
        dialog = ctk.CTkToplevel(app)
        dialog.title(tr("update_title"))
        dialog.geometry("460x380")
        dialog.minsize(340, 300)
        dialog.transient(app)
        dialog.grid_columnconfigure(0, weight=1)
        dialog.grid_rowconfigure(2, weight=1)
        ctk.CTkLabel(dialog, text=tr("update_title"), font=ctk.CTkFont(size=20, weight="bold")).grid(
            row=0, column=0, sticky="w", padx=20, pady=(18, 2))
        ctk.CTkLabel(dialog, text=tr("update_available").replace("{version}", info.version),
                     text_color=app.theme["colors"]["accent"], wraplength=400, justify="left").grid(
            row=1, column=0, sticky="ew", padx=20, pady=(0, 8))
        notes = ctk.CTkTextbox(dialog, wrap="word")
        notes.insert("1.0", info.notes or tr("update_no_notes"))
        notes.configure(state="disabled")
        notes.grid(row=2, column=0, sticky="nsew", padx=20, pady=4)
        status = ctk.CTkLabel(dialog, text="", wraplength=400, justify="left")
        status.grid(row=3, column=0, sticky="ew", padx=20, pady=2)
        buttons = ctk.CTkFrame(dialog, fg_color="transparent")
        buttons.grid(row=4, column=0, sticky="ew", padx=20, pady=(6, 16))
        buttons.grid_columnconfigure((0, 1, 2), weight=1, uniform="b")

        def later() -> None:
            dialog.destroy()

        def skip() -> None:
            app.settings["update_skip_version"] = info.version
            dialog.destroy()

        def now() -> None:
            install_btn.configure(state="disabled")
            self._install(info, status, dialog)

        install_btn = ctk.CTkButton(buttons, text=tr("update_now"), command=now)
        install_btn.grid(row=0, column=0, sticky="ew", padx=3)
        ctk.CTkButton(buttons, text=tr("update_later"), command=later, fg_color="transparent",
                      border_width=1).grid(row=0, column=1, sticky="ew", padx=3)
        ctk.CTkButton(buttons, text=tr("update_skip"), command=skip, fg_color="transparent",
                      border_width=1).grid(row=0, column=2, sticky="ew", padx=3)

    def _install(self, info: UpdateInfo, status, dialog) -> None:
        tr = self.app.tr
        if not (sys.platform.startswith("win") and info.asset_url):
            webbrowser.open(info.asset_url or info.page_url)
            dialog.destroy()
            return
        status.configure(text=tr("update_downloading"))
        outcome: queue.Queue = queue.Queue()

        def work() -> None:
            try:
                target = Path(tempfile.mkdtemp(prefix="krb-update-")) / info.asset_name
                request = urllib.request.Request(info.asset_url, headers={"User-Agent": "KRB-DOWNLOADER-updater"})  # noqa: S310 - url validated by pick_asset (https, this repo)
                with urllib.request.urlopen(request, timeout=30) as src, open(target, "wb") as out:  # noqa: S310
                    while chunk := src.read(256 * 1024):
                        out.write(chunk)
                outcome.put(target)
            except Exception:  # noqa: BLE001
                outcome.put(None)

        threading.Thread(target=work, daemon=True).start()

        def poll() -> None:
            try:
                target = outcome.get_nowait()
            except queue.Empty:
                self.app.after(400, poll)
                return
            if target is None:
                status.configure(text=tr("update_failed"))
                webbrowser.open(info.page_url)
                return
            try:
                subprocess.Popen([str(target)], close_fds=True)  # noqa: S603 - signed-by-us release asset
            except OSError:
                os.startfile(str(target))  # type: ignore[attr-defined]  # noqa: S606
            self.app._on_close()

        poll()
