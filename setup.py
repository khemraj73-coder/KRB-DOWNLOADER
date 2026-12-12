# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
"""cx_Freeze build configuration for Windows desktop releases."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent / "src"))

from cx_Freeze import Executable, setup

from krb_downloader._meta import __app_name__, __version__

setup(
    name=__app_name__,
    version=__version__,
    description="Privacy-first general-purpose download manager",
    options={
        "build_exe": {
            "build_exe": "build/KRB-DOWNLOADER",
            "packages": ["krb_downloader", "customtkinter", "darkdetect"],
            "include_files": [
                ("src/krb_downloader/locales", "locales"),
                ("src/krb_downloader/themes", "themes"),
            ],
            "include_msvcr": True,
        }
    },
    executables=[
        Executable(
            "launcher.py",
            base="gui",
            target_name="KRB DOWNLOADER.exe",
            copyright="Copyright (c) 2026 Khemraj Bhattarai",
        )
    ],
)
