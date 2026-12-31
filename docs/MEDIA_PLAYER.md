# Media Player & FFmpeg Utilities

- **Player UI**: `apps/desktop/src/lib/components/MediaPlayer.svelte` provides dark-cinema mode, play/pause, frame stepping, playback speed (`0.5x–2.0x`), A-B repeat, loop, millisecond subtitle delay adjustment, Picture-in-Picture, volume, and PNG frame screenshot capture.
- **Metadata (`ffprobe`)**: `crates/krb-media/src/probe.rs` extracts container format, duration, bitrate, resolution, codecs, and audio/subtitle track counts as JSON.
- **Conversion (`ffmpeg`)**: `crates/krb-media/src/ffmpeg.rs` executes explicit argument arrays (zero shell interpolation) with cancellation support, LGPL-friendly `mpeg4` default video codec, trimming, audio extraction, and JPEG thumbnail extraction.
- **Subtitles**: `crates/krb-media/src/subtitles.rs` parses SRT cues and applies positive/negative delay shifts safely clamped at 0 ms.
