# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Nepali-first CustomTkinter desktop application."""
from __future__ import annotations

import queue
import re
import secrets
import sys
import tkinter as tk
import uuid
from pathlib import Path
from tkinter import filedialog, messagebox
from urllib.parse import urlsplit

try:
    import customtkinter as ctk
except ImportError as exc:  # pragma: no cover
    raise SystemExit("Install the GUI with: python -m pip install -e '.[gui]'") from exc

from krb_downloader._meta import __app_name__, __author__, __email__, __version__
from krb_downloader.engine.downloader import DownloadError
from krb_downloader.engine.manager import DownloadManager
from krb_downloader.engine.queue import Schedule
from krb_downloader.engine.metrics import SpeedHistory
from krb_downloader.engine.storage import (
    HistoryStore, load_settings, resolve_data_directory, save_settings,
)
from krb_downloader.i18n import Translator
from krb_downloader.integrations.loopback import start_loopback_server
from krb_downloader.themes import load_theme
from krb_downloader.ui.depth import attach_hover_depth
from krb_downloader.ui.links import download_metadata
from krb_downloader.ui.update_dialog import UpdateController

ICON_DIR = Path(__file__).resolve().parents[1] / "assets" / "icons"


class DownloaderApp(ctk.CTk):
    def __init__(self) -> None:
        super().__init__()
        app_dir = (Path(sys.executable).resolve().parent if getattr(sys, "frozen", False)
                   else Path(__file__).resolve().parents[3])
        self.data_dir = resolve_data_directory(app_dir / "portable.flag")
        self.settings_path = self.data_dir / "settings.json"
        self.settings = load_settings(self.settings_path)
        self.history = HistoryStore(self.data_dir / "history.sqlite3")
        self.translator = Translator(self.settings.get("language", "ne"))
        self.download_dir = Path(self.settings.get("download_directory") or Path.home() / "Downloads")
        self.events: queue.Queue = queue.Queue()
        self._history_unstored: set[str] = set()
        self.handoff_requests: queue.Queue[str] = queue.Queue()
        self.row_by_id: dict[str, ctk.CTkLabel] = {}
        self.progress_bars: dict[str, ctk.CTkProgressBar] = {}
        self.indeterminate_progress: set[str] = set()
        self.action_buttons: dict[str, tuple[ctk.CTkButton, ctk.CTkButton]] = {}
        self.cards: list[ctk.CTkFrame] = []
        self.speed_history = SpeedHistory(60)
        self.theme_name = self.settings.get("theme", "dark")
        try:
            self.theme = load_theme(self.theme_name)
        except (OSError, ValueError):
            self.theme_name = "dark"
            self.theme = load_theme("dark")
        ctk.set_appearance_mode(self.theme["appearance"])
        try:
            schedule = Schedule.from_local_iso(
                self.settings.get("schedule_start_at", ""),
                self.settings.get("schedule_stop_at", ""),
            )
        except ValueError:
            schedule = Schedule()
            self.settings["schedule_start_at"] = ""
            self.settings["schedule_stop_at"] = ""
        self.manager = DownloadManager(
            max_concurrent=int(self.settings.get("max_concurrent", 3)),
            speed_limit_bps=int(self.settings.get("speed_limit_bps", 0)),
            event_callback=self.events.put,
            schedule=schedule,
        )
        self._last_clipboard = ""
        self.handoff_server = None
        self.handoff_thread = None
        self.title(__app_name__)
        self._set_window_icon()
        self.geometry("920x700")
        self.minsize(740, 560)
        self._build()
        self._apply_theme()
        self._restore_history()
        self.manager.start()
        self.bind("<Control-n>", lambda _event: self._add_url())
        self.bind("<Control-q>", lambda _event: self._on_close())
        self.protocol("WM_DELETE_WINDOW", self._on_close)
        self.after(120, self._poll_events)
        if self.settings.get("clipboard_monitor", False):
            self.after(1000, self._poll_clipboard)
        if self.settings.get("first_run", True):
            self.after(500, self._first_run_wizard)
        self.updates = UpdateController(self)
        self.updates.start()

    def tr(self, key: str) -> str:
        return self.translator.gettext(key)

    def _set_window_icon(self) -> None:
        """Show the owner's KRB logo in the title bar, taskbar and dock."""
        try:
            self._icon_image = tk.PhotoImage(file=str(ICON_DIR / "krb-logo-256.png"))
            self.iconphoto(True, self._icon_image)
            if sys.platform == "win32":
                self.iconbitmap(default=str(ICON_DIR / "krb.ico"))
        except (tk.TclError, OSError):
            self._icon_image = None

    def _reduce_motion(self) -> bool:
        return bool(self.settings.get("reduce_motion", False))

    def _make_card(self) -> ctk.CTkFrame:
        colors = self.theme["colors"]
        card = ctk.CTkFrame(self.rows, corner_radius=14, fg_color=colors["surface"])
        card.pack(fill="x", padx=8, pady=6)
        attach_hover_depth(card, colors, reduce_motion=self._reduce_motion)
        self.cards.append(card)
        return card

    def _build(self) -> None:
        self.grid_columnconfigure(0, weight=1)
        self.grid_rowconfigure(3, weight=1)
        self.header = ctk.CTkFrame(self, corner_radius=16)
        self.header.grid(row=0, column=0, sticky="ew", padx=20, pady=(20, 10))
        self.heading = ctk.CTkLabel(self.header, text=__app_name__,
                                    font=ctk.CTkFont(size=26, weight="bold"))
        self.heading.pack(anchor="w", padx=20, pady=(16, 2))
        self.tagline = ctk.CTkLabel(self.header, text=self.tr("tagline"))
        self.tagline.pack(anchor="w", padx=20, pady=(0, 4))
        self.brand = ctk.CTkLabel(self.header, text=self.tr("brand_line"),
                                  font=ctk.CTkFont(size=12, weight="bold"))
        self.brand.pack(anchor="w", padx=20, pady=(0, 14))

        toolbar = ctk.CTkFrame(self, fg_color="transparent")
        toolbar.grid(row=1, column=0, sticky="ew", padx=20, pady=8)
        self.add_button = ctk.CTkButton(toolbar, text=self.tr("add_url"),
                                        command=self._add_url)
        self.add_button.pack(side="left")
        self.handoff_button = ctk.CTkButton(
            toolbar, text=self.tr("browser_handoff"), command=self._configure_handoff)
        self.handoff_button.pack(side="left", padx=10)
        self.settings_button = ctk.CTkButton(
            toolbar, text=self.tr("settings"), command=self._settings_dialog, width=90)
        self.settings_button.pack(side="left", padx=4)
        self.clipboard_checkbox = ctk.CTkCheckBox(
            toolbar, text=self.tr("clipboard_monitor"), command=self._toggle_clipboard)
        self.clipboard_checkbox.pack(side="left", padx=12)
        self.language = ctk.CTkOptionMenu(
            toolbar, values=["नेपाली", "English", "हिन्दी"], command=self._change_language)
        self.language.set({"ne": "नेपाली", "en": "English", "hi": "हिन्दी"}.get(
            self.translator.language, "नेपाली"))
        self.language.pack(side="right")
        self.theme_menu = ctk.CTkOptionMenu(
            toolbar, values=[self.tr("theme_dark"), self.tr("theme_light")],
            command=self._change_theme)
        self.theme_menu.set(self.tr("theme_dark") if self.theme_name == "dark"
                            else self.tr("theme_light"))
        self.theme_menu.pack(side="right", padx=12)
        self.about_button = ctk.CTkButton(
            toolbar, text=self.tr("about"), width=80, command=self._about_dialog)
        self.about_button.pack(side="right", padx=6)
        if self.settings.get("clipboard_monitor", False):
            self.clipboard_checkbox.select()

        self.graph = tk.Canvas(self, height=100, highlightthickness=0, bd=0)
        self.graph.grid(row=2, column=0, sticky="ew", padx=20, pady=(2, 8))
        self.rows = ctk.CTkScrollableFrame(self, label_text=self.tr("downloads"),
                                           corner_radius=16)
        self.rows.grid(row=3, column=0, sticky="nsew", padx=20, pady=8)
        self.footer = ctk.CTkLabel(self, text=self.tr("disclaimer"), wraplength=880)
        self.footer.grid(row=4, column=0, sticky="ew", padx=20, pady=(8, 18))

    def _apply_theme(self) -> None:
        colors = self.theme["colors"]
        self.configure(fg_color=colors["background"])
        self.header.configure(fg_color=colors["surface"])
        self.heading.configure(text_color=colors["text"])
        self.tagline.configure(text_color=colors["muted"])
        self.brand.configure(text_color=colors["accent"])
        self.add_button.configure(fg_color=colors["accent"],
                                  hover_color=colors["accent_hover"])
        self.rows.configure(fg_color=colors["surface"])
        self.footer.configure(text_color=colors["muted"])
        self.graph.configure(background=colors["surface"])
        for card in self.cards:
            attach_hover_depth(card, colors, reduce_motion=self._reduce_motion)
        for bar in self.progress_bars.values():
            bar.configure(progress_color=colors["accent"])
        self._draw_graph()

    def _change_theme(self, value: str) -> None:
        self.theme_name = "dark" if value == self.tr("theme_dark") else "light"
        self.theme = load_theme(self.theme_name)
        ctk.set_appearance_mode(self.theme["appearance"])
        self._apply_theme()

    def _change_language(self, value: str) -> None:
        self.translator.set_language({"नेपाली": "ne", "English": "en", "हिन्दी": "hi"}[value])
        self.rows.configure(label_text=self.tr("downloads"))
        self.brand.configure(text=self.tr("brand_line"))
        self.footer.configure(text=self.tr("disclaimer"))
        self.add_button.configure(text=self.tr("add_url"))
        self.handoff_button.configure(text=self.tr("browser_handoff"))
        self.settings_button.configure(text=self.tr("settings"))
        self.about_button.configure(text=self.tr("about"))
        self.clipboard_checkbox.configure(text=self.tr("clipboard_monitor"))
        self.theme_menu.configure(values=[self.tr("theme_dark"), self.tr("theme_light")])
        self.theme_menu.set(self.tr("theme_dark") if self.theme_name == "dark"
                            else self.tr("theme_light"))

    def _toggle_clipboard(self) -> None:
        enabled = bool(self.clipboard_checkbox.get())
        self.settings["clipboard_monitor"] = enabled
        if enabled:
            self._last_clipboard = ""
            self.after(250, self._poll_clipboard)

    def _poll_clipboard(self) -> None:
        if not self.settings.get("clipboard_monitor", False):
            return
        try:
            value = self.clipboard_get().strip()
        except tk.TclError:
            value = ""
        if value and value != self._last_clipboard:
            self._last_clipboard = value
            if re.match(r"^https?://", value, re.IGNORECASE):
                if messagebox.askyesno(__app_name__, self.tr("clipboard_prompt"), parent=self):
                    self._start_download(value)
        self.after(1000, self._poll_clipboard)

    def _about_dialog(self) -> None:
        dialog = ctk.CTkToplevel(self)
        dialog.title(self.tr("about"))
        dialog.geometry("520x360")
        dialog.transient(self)
        dialog.grab_set()
        ctk.CTkLabel(dialog, text=self.tr("app_title"),
                     font=ctk.CTkFont(size=22, weight="bold")).pack(
            anchor="w", padx=20, pady=(20, 6))
        ctk.CTkLabel(dialog, text=f"Version {__version__}").pack(
            anchor="w", padx=20, pady=3)
        ctk.CTkLabel(dialog, text=self.tr("about_summary"), wraplength=470,
                     justify="left").pack(anchor="w", padx=20, pady=10)
        ctk.CTkLabel(dialog, text=f'{self.tr("maintainer")}: {__author__}').pack(
            anchor="w", padx=20, pady=3)
        ctk.CTkLabel(dialog, text=__email__).pack(anchor="w", padx=20, pady=3)
        ctk.CTkLabel(dialog, text=self.tr("brand_line"),
                     text_color=self.theme["colors"]["accent"]).pack(anchor="w", padx=20, pady=3)
        ctk.CTkLabel(dialog, text=f'{self.tr("license_label")}: MIT').pack(
            anchor="w", padx=20, pady=3)
        ctk.CTkLabel(dialog, text=self.tr("disclaimer"), wraplength=470,
                     justify="left").pack(anchor="w", padx=20, pady=10)

    def _settings_dialog(self) -> None:
        dialog = ctk.CTkToplevel(self)
        dialog.title(self.tr("settings"))
        dialog.geometry("640x500")
        dialog.transient(self)
        dialog.grab_set()
        dialog.grid_columnconfigure(1, weight=1)
        ctk.CTkLabel(dialog, text=self.tr("settings_max_concurrent")).grid(
            row=0, column=0, sticky="w", padx=18, pady=(18, 8))
        concurrent_entry = ctk.CTkEntry(dialog)
        concurrent_entry.insert(0, str(self.settings.get("max_concurrent", 3)))
        concurrent_entry.grid(row=0, column=1, sticky="ew", padx=18, pady=(18, 8))
        ctk.CTkLabel(dialog, text=self.tr("settings_speed_limit")).grid(
            row=1, column=0, sticky="w", padx=18, pady=8)
        speed_entry = ctk.CTkEntry(dialog)
        speed_entry.insert(0, str(self.settings.get("speed_limit_bps", 0)))
        speed_entry.grid(row=1, column=1, sticky="ew", padx=18, pady=8)
        ctk.CTkLabel(dialog, text=self.tr("settings_schedule_start")).grid(
            row=2, column=0, sticky="w", padx=18, pady=8)
        start_entry = ctk.CTkEntry(dialog, placeholder_text="YYYY-MM-DD HH:MM")
        start_entry.insert(0, self.settings.get("schedule_start_at", ""))
        start_entry.grid(row=2, column=1, sticky="ew", padx=18, pady=8)
        ctk.CTkLabel(dialog, text=self.tr("settings_schedule_stop")).grid(
            row=3, column=0, sticky="w", padx=18, pady=8)
        stop_entry = ctk.CTkEntry(dialog, placeholder_text="YYYY-MM-DD HH:MM")
        stop_entry.insert(0, self.settings.get("schedule_stop_at", ""))
        stop_entry.grid(row=3, column=1, sticky="ew", padx=18, pady=8)
        ctk.CTkLabel(dialog, text=self.tr("settings_schedule_help"), wraplength=570).grid(
            row=4, column=0, columnspan=2, sticky="w", padx=18, pady=4)
        motion_checkbox = ctk.CTkCheckBox(dialog, text=self.tr("reduce_motion"))
        if self._reduce_motion():
            motion_checkbox.select()
        motion_checkbox.grid(row=7, column=0, columnspan=2, sticky="w", padx=18, pady=8)
        folder_label = ctk.CTkLabel(dialog, text=str(self.download_dir), wraplength=500)
        folder_label.grid(row=5, column=1, sticky="w", padx=18, pady=8)

        def browse() -> None:
            selected = filedialog.askdirectory(
                title=self.tr("select_folder"), initialdir=str(self.download_dir))
            if selected:
                self.download_dir = Path(selected)
                folder_label.configure(text=selected)

        def save() -> None:
            try:
                concurrent = int(concurrent_entry.get())
                speed = int(speed_entry.get())
                if not 1 <= concurrent <= 16 or not 0 <= speed <= 1_000_000_000:
                    raise ValueError
            except ValueError:
                messagebox.showerror(self.tr("settings"), self.tr("invalid_settings"), parent=dialog)
                return
            schedule_start = start_entry.get().strip()
            schedule_stop = stop_entry.get().strip()
            try:
                Schedule.from_local_iso(schedule_start, schedule_stop)
            except ValueError:
                messagebox.showerror(
                    self.tr("settings"), self.tr("invalid_schedule"), parent=dialog)
                return
            self.settings.update({
                "max_concurrent": concurrent,
                "speed_limit_bps": speed,
                "download_directory": str(self.download_dir),
                "schedule_start_at": schedule_start,
                "schedule_stop_at": schedule_stop,
                "reduce_motion": bool(motion_checkbox.get()),
            })
            save_settings(self.settings_path, self.settings)
            dialog.destroy()
            messagebox.showinfo(
                self.tr("settings_saved"), self.tr("settings_restart_note"), parent=self)

        ctk.CTkButton(dialog, text=self.tr("browse"), command=browse).grid(
            row=5, column=0, padx=18, pady=8)
        ctk.CTkButton(dialog, text=self.tr("save_settings"), command=save).grid(
            row=8, column=1, sticky="e", padx=18, pady=18)

    def _first_run_wizard(self) -> None:
        if not self.winfo_exists():
            return
        dialog = ctk.CTkToplevel(self)
        dialog.title(self.tr("welcome_title"))
        dialog.geometry("560x260")
        dialog.transient(self)
        dialog.grab_set()
        ctk.CTkLabel(dialog, text=self.tr("welcome_title"),
                     font=ctk.CTkFont(size=20, weight="bold")).pack(
            anchor="w", padx=20, pady=(20, 8))
        ctk.CTkLabel(dialog, text=self.tr("welcome_text"),
                     wraplength=510, justify="left").pack(
            anchor="w", padx=20, pady=8)
        ctk.CTkLabel(dialog, text=self.tr("disclaimer"), wraplength=510,
                     justify="left").pack(anchor="w", padx=20, pady=4)
        folder_label = ctk.CTkLabel(dialog, text=str(self.download_dir), wraplength=500)
        folder_label.pack(anchor="w", padx=20, pady=8)

        def choose_folder() -> None:
            selected = filedialog.askdirectory(
                title=self.tr("select_folder"), initialdir=str(self.download_dir))
            if selected:
                self.download_dir = Path(selected)
                folder_label.configure(text=selected)

        def finish() -> None:
            self.settings["first_run"] = False
            self.settings["download_directory"] = str(self.download_dir)
            save_settings(self.settings_path, self.settings)
            dialog.destroy()

        controls = ctk.CTkFrame(dialog, fg_color="transparent")
        controls.pack(fill="x", padx=20, pady=16)
        ctk.CTkButton(controls, text=self.tr("browse"), command=choose_folder).pack(side="left")
        ctk.CTkButton(controls, text=self.tr("continue_setup"), command=finish).pack(side="right")

    def _configure_handoff(self) -> None:
        dialog = ctk.CTkToplevel(self)
        dialog.title(self.tr("browser_handoff"))
        dialog.geometry("560x210")
        dialog.transient(self)
        dialog.grab_set()
        ctk.CTkLabel(dialog, text=self.tr("extension_origin")).pack(
            anchor="w", padx=18, pady=(18, 6))
        origin_entry = ctk.CTkEntry(
            dialog, placeholder_text="chrome-extension://<extension-id>")
        origin_entry.pack(fill="x", padx=18, pady=6)
        if self.handoff_server is not None:
            ctk.CTkLabel(dialog, text="Handoff is currently active on 127.0.0.1:8765").pack(
                anchor="w", padx=18, pady=6)
            ctk.CTkButton(dialog, text=self.tr("stop_handoff"),
                          command=lambda: (self._stop_handoff(), dialog.destroy())).pack(
                anchor="e", padx=18, pady=12)
            return

        def start() -> None:
            origin = origin_entry.get().strip()
            try:
                parsed = urlsplit(origin)
            except ValueError:
                parsed = None
            valid_host = bool(parsed and (
                re.fullmatch(r"[a-p]{32}", parsed.netloc)
                if parsed.scheme == "chrome-extension"
                else re.fullmatch(r"[A-Za-z0-9._{}-]+", parsed.netloc)
                if parsed.scheme == "moz-extension" else None
            ))
            if (parsed is None or not valid_host or parsed.path or parsed.query or parsed.fragment):
                messagebox.showerror(self.tr("app_title"), self.tr("invalid_origin"), parent=dialog)
                return
            token = secrets.token_urlsafe(36)
            try:
                server, thread = start_loopback_server(
                    token, {origin},
                    self._queue_handoff,
                    port=8765,
                )
            except OSError as exc:
                messagebox.showerror(self.tr("app_title"), str(exc), parent=dialog)
                return
            self.handoff_server, self.handoff_thread = server, thread
            self.clipboard_clear()
            self.clipboard_append(token)
            messagebox.showinfo(self.tr("browser_handoff"), self.tr("handoff_ready"), parent=dialog)
            dialog.destroy()

        ctk.CTkButton(dialog, text=self.tr("start_handoff"), command=start).pack(
            anchor="e", padx=18, pady=16)

    def _queue_handoff(self, url: str, _filename: str | None = None) -> str:
        request_id = uuid.uuid4().hex
        self.handoff_requests.put(url)
        return request_id

    def _stop_handoff(self) -> None:
        if self.handoff_server is not None:
            self.handoff_server.shutdown()
            self.handoff_server.server_close()
            if self.handoff_thread is not None:
                self.handoff_thread.join(timeout=2)
        self.handoff_server = None
        self.handoff_thread = None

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
        try:
            if len(url) > 8192 or any(ord(char) < 32 or ord(char) == 127 for char in url):
                raise DownloadError("Invalid download URL.")
            filename_hint, category = download_metadata(url)
        except (DownloadError, ValueError):
            messagebox.showerror(self.tr("app_title"), self.tr("invalid_url"), parent=self)
            return

        colors = self.theme["colors"]
        card = self._make_card()
        ctk.CTkLabel(card, text=filename_hint, anchor="w").pack(
            fill="x", padx=12, pady=(10, 2))
        action_row = ctk.CTkFrame(card, fg_color="transparent")
        action_row.pack(fill="x", padx=12, pady=(0, 10))
        status = ctk.CTkLabel(action_row, text=self.tr("status_queued"), anchor="w")
        status.pack(side="left", fill="x", expand=True)
        progress_bar = ctk.CTkProgressBar(card, progress_color=colors["accent"])
        progress_bar.set(0)
        progress_bar.pack(fill="x", padx=12, pady=(4, 8))
        item_id = self.manager.add(url, self.download_dir, category=category)
        self.progress_bars[item_id] = progress_bar
        pause_button = ctk.CTkButton(
            action_row, text=self.tr("pause"), width=82,
            command=lambda key=item_id: self._pause_download(key))
        pause_button.pack(side="right", padx=(6, 0))
        cancel_button = ctk.CTkButton(
            action_row, text=self.tr("cancel"), width=82,
            fg_color="#8B3030", hover_color="#6F2424",
            command=lambda key=item_id: self._cancel_download(key))
        cancel_button.pack(side="right")
        self.action_buttons[item_id] = (pause_button, cancel_button)
        self.row_by_id[item_id] = status
        try:
            self.history.add({
                "id": item_id,
                "url": url,
                "filename": filename_hint,
                "category": category,
                "state": "queued",
            })
        except ValueError:
            self._history_unstored.add(item_id)
            status.configure(text=self.tr("history_not_saved"))

    def _restore_history(self) -> None:
        records = self.history.list(200)
        colors = self.theme["colors"]
        for record in reversed(records):
            item_id = record["id"]
            card = self._make_card()
            ctk.CTkLabel(card, text=record["url"], anchor="w").pack(
                fill="x", padx=12, pady=(10, 2))
            progress_bar = ctk.CTkProgressBar(card, progress_color=colors["accent"])
            total = record.get("total_bytes")
            downloaded = record.get("downloaded_bytes", 0)
            if total:
                progress_bar.set(min(1.0, downloaded / total))
            else:
                progress_bar.set(1.0 if record["state"] == "completed" else 0.0)
            progress_bar.pack(fill="x", padx=12, pady=(4, 8))
            action_row = ctk.CTkFrame(card, fg_color="transparent")
            action_row.pack(fill="x", padx=12, pady=(0, 10))
            state = record["state"]
            labels = {
                "queued": self.tr("status_queued"),
                "downloading": self.tr("status_queued"),
                "paused": self.tr("pause"),
                "completed": self.tr("status_completed"),
                "failed": self.tr("status_failed"),
                "cancelled": self.tr("cancelled"),
            }
            status = ctk.CTkLabel(action_row, text=labels.get(state, state), anchor="w")
            status.pack(side="left", fill="x", expand=True)
            pause_button = ctk.CTkButton(
                action_row, text=self.tr("resume") if state == "paused" else self.tr("pause"),
                width=82,
                command=(lambda key=item_id: self._resume_download(key))
                if state == "paused" else (lambda key=item_id: self._pause_download(key)))
            pause_button.pack(side="right", padx=(6, 0))
            cancel_button = ctk.CTkButton(
                action_row, text=self.tr("cancel"), width=82,
                fg_color="#8B3030", hover_color="#6F2424",
                command=lambda key=item_id: self._cancel_download(key))
            cancel_button.pack(side="right")
            self.row_by_id[item_id] = status
            self.progress_bars[item_id] = progress_bar
            self.action_buttons[item_id] = (pause_button, cancel_button)
            if state in {"queued", "downloading", "paused"}:
                self.manager.add(
                    record["url"], self.download_dir,
                    category=record["category"], item_id=item_id,
                )
                if state == "paused":
                    self.manager.pause(item_id)
            else:
                pause_button.configure(state="disabled")
                cancel_button.configure(state="disabled")

    def _pause_download(self, item_id: str) -> None:
        self.manager.pause(item_id)

    def _resume_download(self, item_id: str) -> None:
        self.manager.resume(item_id)

    def _cancel_download(self, item_id: str) -> None:
        self.manager.cancel(item_id)

    def _draw_graph(self) -> None:
        if not hasattr(self, "graph"):
            return
        colors = self.theme["colors"]
        self.graph.delete("all")
        points = self.speed_history.snapshot()
        width = max(self.graph.winfo_width(), 200)
        height = 100
        self.graph.create_text(12, 10, anchor="w", text=self.tr("speed"),
                               fill=colors["muted"])
        if len(points) < 2:
            return
        peak = max(self.speed_history.peak(), 1)
        first = points[0].timestamp
        last = max(points[-1].timestamp, first + 1)
        coords = []
        for point in points:
            x = 12 + (point.timestamp - first) / (last - first) * (width - 24)
            y = height - 12 - point.bytes_per_second / peak * (height - 32)
            coords.extend((x, y))
        self.graph.create_line(*coords, fill=colors["accent"], width=2, smooth=True)

    def _update_history(self, item_id: str, state: str, downloaded: int,
                        total: int | None = None, error: str | None = None) -> None:
        if item_id in self._history_unstored:
            return
        self.history.update(item_id, state, downloaded, total, error)

    def _poll_events(self) -> None:
        try:
            while True:
                url = self.handoff_requests.get_nowait()
                self._start_download(url)
        except queue.Empty:
            pass
        try:
            while True:
                event = self.events.get_nowait()
                item_id = event.get("id")
                widget = self.row_by_id.get(item_id)
                if widget is None:
                    continue
                state = event.get("status")
                if state == "downloading":
                    speed = event.get("speed", 0)
                    progress_bar = self.progress_bars.get(item_id)
                    total = event.get("total")
                    if progress_bar:
                        if total:
                            if item_id in self.indeterminate_progress:
                                progress_bar.stop()
                                self.indeterminate_progress.discard(item_id)
                            progress_bar.set(min(1.0, event.get("downloaded", 0) / total))
                        elif item_id not in self.indeterminate_progress:
                            progress_bar.start()
                            self.indeterminate_progress.add(item_id)
                    self.speed_history.add(float(speed))
                    self._draw_graph()
                    eta = event.get("eta_seconds")
                    eta_text = f" · ETA {eta:.0f}s" if eta is not None else ""
                    total = event.get("total")
                    percent_text = (f" · {event.get('downloaded', 0) / total:.0%}"
                                    if total else "")
                    widget.configure(text=f'{self.tr("status_downloading")}{percent_text} · '
                                           f'{speed:.0f} B/s{eta_text}')
                    self._update_history(item_id, "downloading", event.get("downloaded", 0),
                                        event.get("total"))
                elif state == "completed":
                    progress_bar = self.progress_bars.get(item_id)
                    if progress_bar:
                        progress_bar.stop()
                        self.indeterminate_progress.discard(item_id)
                        progress_bar.set(1)
                    widget.configure(text=f'{self.tr("status_completed")}: {event.get("path", "")}')
                    buttons = self.action_buttons.get(item_id)
                    if buttons:
                        buttons[0].configure(state="disabled")
                        buttons[1].configure(state="disabled")
                    self.history.update(item_id, "completed", event.get("downloaded", 0),
                                        event.get("total"))
                elif state == "paused":
                    progress_bar = self.progress_bars.get(item_id)
                    if progress_bar:
                        progress_bar.stop()
                        self.indeterminate_progress.discard(item_id)
                    widget.configure(text=self.tr("pause"))
                    buttons = self.action_buttons.get(item_id)
                    if buttons:
                        buttons[0].configure(text=self.tr("resume"),
                                             command=lambda key=item_id: self._resume_download(key))
                    self.history.update(item_id, "paused", event.get("downloaded", 0),
                                        event.get("total"))
                elif state == "resumed":
                    widget.configure(text=self.tr("status_downloading"))
                    buttons = self.action_buttons.get(item_id)
                    if buttons:
                        buttons[0].configure(text=self.tr("pause"),
                                             command=lambda key=item_id: self._pause_download(key))
                elif state == "cancelled":
                    progress_bar = self.progress_bars.get(item_id)
                    if progress_bar:
                        progress_bar.stop()
                        self.indeterminate_progress.discard(item_id)
                    widget.configure(text=self.tr("cancelled"))
                    buttons = self.action_buttons.get(item_id)
                    if buttons:
                        buttons[0].configure(state="disabled")
                        buttons[1].configure(state="disabled")
                    self.history.update(item_id, "cancelled", event.get("downloaded", 0),
                                        event.get("total"))
                elif state == "failed":
                    progress_bar = self.progress_bars.get(item_id)
                    if progress_bar:
                        progress_bar.stop()
                        self.indeterminate_progress.discard(item_id)
                    widget.configure(text=f'{self.tr("status_failed")}: {event.get("error", "")}')
                    buttons = self.action_buttons.get(item_id)
                    if buttons:
                        buttons[0].configure(state="disabled")
                        buttons[1].configure(state="disabled")
                    self.history.update(item_id, "failed", event.get("downloaded", 0),
                                        event.get("total"), error=event.get("error"))
        except queue.Empty:
            pass
        self.after(120, self._poll_events)

    def _on_close(self) -> None:
        self.settings.update({
            "language": self.translator.language,
            "theme": self.theme_name,
            "download_directory": str(self.download_dir),
        })
        save_settings(self.settings_path, self.settings)
        self._stop_handoff()
        self.manager.close(wait=False)
        self.destroy()


def main() -> None:
    ctk.set_appearance_mode("dark")
    ctk.set_default_color_theme("green")
    DownloaderApp().mainloop()
