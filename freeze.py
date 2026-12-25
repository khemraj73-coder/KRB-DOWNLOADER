# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
"""Explicit cx_Freeze build script; never imported by normal package installs."""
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
