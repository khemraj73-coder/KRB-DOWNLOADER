# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Explicit cx_Freeze build script; never imported by normal package installs.

Windows: ``python freeze.py build_exe`` (then Inno Setup).
Linux:   ``python freeze.py build_exe`` (then tar.gz in CI).
macOS:   ``python freeze.py bdist_mac`` (unsigned .app, zipped in CI).
"""
import ast
import sys
from pathlib import Path

from cx_Freeze import Executable, setup

metadata_path = Path("src/krb_downloader/_meta.py")
module = ast.parse(metadata_path.read_text(encoding="utf-8"))
metadata = {
    target.id: ast.literal_eval(value)
    for node in module.body
    if isinstance(node, ast.Assign)
    for target in node.targets
    if isinstance(target, ast.Name) and target.id in {"__app_name__", "__version__"}
    for value in [node.value]
}
IS_WINDOWS = sys.platform == "win32"
IS_MAC = sys.platform == "darwin"
ICONS = Path("src/krb_downloader/assets/icons")
if IS_WINDOWS:
    target_name, icon = "KRB DOWNLOADER.exe", ICONS / "krb.ico"
elif IS_MAC:
    target_name, icon = "KRB DOWNLOADER", ICONS / "krb.icns"
else:
    target_name, icon = "krb-downloader", ICONS / "krb-logo-256.png"

setup(
    name=metadata["__app_name__"],
    version=metadata["__version__"],
    description="Privacy-first general-purpose download manager",
    options={
        "build_exe": {
            "build_exe": "build/KRB-DOWNLOADER",
            "packages": ["krb_downloader", "customtkinter", "darkdetect", "packaging"],
            "path": [*sys.path, str(Path("src").resolve())],
            "include_files": [
                ("src/krb_downloader/locales", "lib/krb_downloader/locales"),
                ("src/krb_downloader/themes", "lib/krb_downloader/themes"),
                ("src/krb_downloader/assets/icons", "lib/krb_downloader/assets/icons"),
            ],
            "include_msvcr": IS_WINDOWS,
        },
        "bdist_mac": {
            "bundle_name": "KRB DOWNLOADER",
            "iconfile": str(ICONS / "krb.icns"),
            "custom_info_plist": None,
            "plist_items": [
                ("CFBundleIdentifier", "io.github.khemraj73-coder.krb-downloader"),
                ("CFBundleShortVersionString", metadata["__version__"]),
                ("NSHumanReadableCopyright", "Copyright (c) 2026 Khemraj Bhattarai"),
                ("NSHighResolutionCapable", True),
            ],
        },
    },
    executables=[
        Executable(
            "launcher.py",
            base="gui" if (IS_WINDOWS or IS_MAC) else None,
            target_name=target_name,
            icon=str(icon),
            copyright="Copyright (c) 2026 Khemraj Bhattarai",
        )
    ],
)
