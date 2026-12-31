// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

//! Shutdown-after-complete decision logic.
//!
//! Pure and testable: the engine supplies queue counts, this module decides
//! whether the user's opt-in `shutdown_when_done` flag should fire and which
//! OS command would run. Execution lives in the engine behind an injectable
//! hook, so tests never power anything off. The flag defaults to off and
//! only fires after at least one download completed in this session with
//! nothing queued, active, or paused remaining — enabling it with an empty
//! queue must not shut the machine down.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct QueueCounts {
    pub queued: usize,
    pub active: usize,
    pub paused: usize,
    pub completed_this_session: usize,
}

pub fn should_shutdown(enabled: bool, counts: QueueCounts) -> bool {
    enabled
        && counts.completed_this_session > 0
        && counts.queued == 0
        && counts.active == 0
        && counts.paused == 0
}

/// OS shutdown command (program, args) for `platform`
/// (`std::env::consts::OS` values). `None` on unsupported platforms.
pub fn shutdown_command(platform: &str) -> Option<(&'static str, &'static [&'static str])> {
    match platform {
        "windows" => Some(("shutdown", &["/s", "/t", "60"])),
        "macos" => Some((
            "osascript",
            &["-e", "tell application \"System Events\" to shut down"],
        )),
        "linux" => Some(("systemctl", &["poweroff"])),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(q: usize, a: usize, p: usize, done: usize) -> QueueCounts {
        QueueCounts {
            queued: q,
            active: a,
            paused: p,
            completed_this_session: done,
        }
    }

    #[test]
    fn fires_only_when_enabled_drained_and_something_completed() {
        assert!(should_shutdown(true, counts(0, 0, 0, 1)));
        assert!(!should_shutdown(false, counts(0, 0, 0, 1)));
        assert!(!should_shutdown(true, counts(0, 0, 0, 0))); // empty at startup
        assert!(!should_shutdown(true, counts(1, 0, 0, 1)));
        assert!(!should_shutdown(true, counts(0, 1, 0, 1)));
        assert!(!should_shutdown(true, counts(0, 0, 1, 1)));
    }

    #[test]
    fn command_per_platform() {
        assert_eq!(shutdown_command("windows").unwrap().0, "shutdown");
        assert_eq!(
            shutdown_command("linux").unwrap(),
            ("systemctl", &["poweroff"][..])
        );
        assert!(shutdown_command("macos").is_some());
        assert!(shutdown_command("freebsd").is_none());
    }
}
