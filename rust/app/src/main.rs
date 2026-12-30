// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    krb_downloader_lib::run();
}
