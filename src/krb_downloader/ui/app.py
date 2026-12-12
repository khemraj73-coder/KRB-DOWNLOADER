# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
"""CustomTkinter desktop application; network work always runs in workers."""
from __future__ import annotations

import queue
import re
import threading
from pathlib import Path
from tkinter import filedialog, messagebox

try:
    import customtkinter as ctk
except ImportError as exc:  # pragma: no cover - depends on optional GUI extra
    raise SystemExit("Install the GUI with: python -m pip install -e '.[gui]'") from exc

from krb_downloader._meta import __app_name__
from krb_downloader.engine.downloader import HttpDownloader
from krb_downloader.i18n import Translator


class DownloaderApp(ctk.CTk):
    def __init__(self) -> None:
        super().__init__()
        self.translator = Translator("ne")
        self.events: queue.Queue = queue.Queue()
        self.download_dir = Path.home() / "Downloads"
        self.title(__app_name__)
        self.geometry("900x620")
        self.minsize(720, 480)
        self._build()
        self.after(120, self._poll_events)

    def tr(self, key: str, **values: object) -> str:
        return self.translator.gettext(key, **values)

    def _build(self) -> None:
        self.grid_columnconfigure(0, weight=1)
        self.grid_rowconfigure(2, weight=1)
        header = ctk.CTkFrame(self, corner_radius=16)
        header.grid(row=0, column=0, sticky="ew", padx=20, pady=(20, 10))
        ctk.CTkLabel(header, text=__app_name__, font=ctk.CTkFont(size=26, weight="bold")).pack(
            anchor="w", padx=20, pady=(16, 2))
        ctk.CTkLabel(header, text=self.tr("tagline")).pack(anchor="w", padx=20, pady=(0, 16))
        toolbar = ctk.CTkFrame(self, fg_color="transparent")
        toolbar.grid(row=1, column=0, sticky="ew", padx=20, pady=8)
        ctk.CTkButton(toolbar, text=self.tr("add_url"), command=self._add_url).pack(side="left")
        self.language = ctk.CTkOptionMenu(toolbar, values=["नेपाली", "English"],
                                          command=self._change_language)
        self.language.set("नेपाली")
        self.language.pack(side="right")
        self.rows = ctk.CTkScrollableFrame(self, label_text=self.tr("downloads"), corner_radius=16)
        self.rows.grid(row=2, column=0, sticky="nsew", padx=20, pady=8)
        self.footer = ctk.CTkLabel(self, text=self.tr("disclaimer"), wraplength=850,
                                   text_color="#9CA3AF")
        self.footer.grid(row=3, column=0, sticky="ew", padx=20, pady=(8, 18))

    def _change_language(self, value: str) -> None:
        self.translator.set_language("ne" if value == "नेपाली" else "en")
        self.rows.configure(label_text=self.tr("downloads"))
        self.footer.configure(text=self.tr("disclaimer"))

    def _add_url(self) -> None:
        dialog = ctk.CTkToplevel(self)
        dialog.title(self.tr("add_url"))
        dialog.geometry("560x220")
        dialog.transient(self)
        dialog.grab_set()
        dialog.grid_columnconfigure(1, weight=1)
        ctk.CTkLabel(dialog, text=self.tr("url")).grid(row=0, column=0, padx=16, pady=16)
        url_entry = ctk.CTkEntry(dialog, placeholder_text="https://example.com/file.zip")
        url_entry.grid(row=0, column=1, sticky="ew", padx=16, pady=16)
        path_label = ctk.CTkLabel(dialog, text=str(self.download_dir), wraplength=360)
        path_label.grid(row=1, column=1, sticky="w", padx=16)

        def browse() -> None:
            selected = filedialog.askdirectory(title=self.tr("select_folder"))
            if selected:
                self.download_dir = Path(selected)
                path_label.configure(text=selected)

        ctk.CTkButton(dialog, text=self.tr("browse"), command=browse, width=90).grid(
            row=1, column=0, padx=16)

        def start() -> None:
            url = url_entry.get().strip()
            if not re.match(r"^https?://", url, re.IGNORECASE):
                messagebox.showerror(self.tr("app_title"), self.tr("invalid_url"), parent=dialog)
                return
            dialog.destroy()
            self._start_download(url)

        ctk.CTkButton(dialog, text=self.tr("start"), command=start).grid(
            row=2, column=1, sticky="e", padx=16, pady=20)
        url_entry.focus_set()

    def _start_download(self, url: str) -> None:
        row = ctk.CTkFrame(self.rows, corner_radius=10)
        row.pack(fill="x", padx=8, pady=6)
        ctk.CTkLabel(row, text=url, anchor="w").pack(fill="x", padx=12, pady=(10, 2))
        status = ctk.CTkLabel(row, text=self.tr("status_queued"), anchor="w")
        status.pack(fill="x", padx=12, pady=(0, 10))

        def worker() -> None:
            try:
                path = HttpDownloader(progress_callback=lambda event: self.events.put(("progress", status, event))).download(url, self.download_dir)
                self.events.put(("saved", status, str(path)))
            except Exception as exc:
                self.events.put(("failed", status, str(exc)))

        threading.Thread(target=worker, daemon=True).start()

    def _poll_events(self) -> None:
        try:
            while True:
                state, widget, detail = self.events.get_nowait()
                if state == "progress":
                    speed = detail.get("speed", 0)
                    eta = detail.get("eta_seconds")
                    eta_text = f" · ETA {eta:.0f}s" if eta is not None else ""
                    widget.configure(text=f'{self.tr("status_downloading")} · {speed:.0f} B/s{eta_text}')
                elif state == "saved":
                    widget.configure(text=f'{self.tr("status_completed")}: {detail}')
                else:
                    widget.configure(text=f'{self.tr("status_failed")}: {detail}')
        except queue.Empty:
            pass
        self.after(120, self._poll_events)


def main() -> None:
    ctk.set_appearance_mode("dark")
    ctk.set_default_color_theme("green")
    app = DownloaderApp()
    app.mainloop()
