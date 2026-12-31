// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

//! Persistent storage backed by SQLite (WAL, secure_delete, versioned migrations)
//! plus atomic JSON settings and safe read-only migration from Python v0.5 data.

pub mod db;
pub mod legacy_python;
pub mod queue_store;

pub use db::Database;
pub use legacy_python::{migrate_python_data, MigrationReport};
pub use queue_store::{load_settings, save_settings};
