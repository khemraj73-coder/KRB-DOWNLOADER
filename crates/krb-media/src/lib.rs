// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

//! Multimedia metadata inspection (`ffprobe`), conversion/trimming/audio extraction
//! (`ffmpeg`), thumbnail generation, and subtitle parsing/synchronization.

pub mod ffmpeg;
pub mod probe;
pub mod subtitles;

pub use ffmpeg::{ConversionRequest, FfmpegJob};
pub use probe::{probe_media, MediaMetadata};
pub use subtitles::{parse_srt, shift_subtitle_delay, SubtitleCue};
