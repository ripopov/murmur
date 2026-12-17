# Attachment playback

![Paused audio after seeking](audio.png)

Click Play on a recording. The card expands in the conversation with the current position, playback speed, mute and volume. Drag the seek bar or use its keyboard arrows. Close the card to release the file. Playback is tied to the account, conversation and source post.

The Rust client uses Rodio and Symphonia for local decoding. It fetches the original with the active session only on request, checks HTTP status and size, and spools at most 512 MiB to an anonymous temporary file. The decoder only receives the file handle. Pause releases the sound device. Replay reopens the decoder against the existing copy.

## Linux checks

Run `xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-playback` with a disposable Mattermost Preview server. It uploads a synthetic WAV, verifies lazy loading, cancels a late response, simulates HTTP 403, retries and checks that seeking, volume and replay reuse the authenticated copy. Deleting the post closes the player. The test uses an isolated ALSA null device and has run with Noto and DejaVu Sans. Physical speaker quality requires a separate device check.

`cargo test -p murmur --lib playback` compares a sample after seeking with its value in a real PCM file written using Hound. `cargo test -p murmur-core media::playback` checks authorization, invalid identifiers, bounds, truncated data and cancellation.

## Video and other codecs

![Video playing inside the conversation](video.png)

For video and audio formats unavailable in Symphonia, install FFmpeg with ffprobe (6.1 or later) on PATH or next to Murmur. No runtime installer is used. Supported formats depend on installed codecs. Use the pop-out button or double-click the video. Space toggles playback, Left and Right move five seconds, F11 toggles fullscreen, Ctrl+S saves a copy and Esc returns to the conversation. Right-click a video for Save as.

The FFmpeg subprocess only accepts an inherited file descriptor. Format, allocation, stream count and probe time are bounded. The player decodes up to 768 × 432 at 24 frames per second for inline and detached playback. It retains two queued frames, limits the audio queue, and releases replaced frames from GPUI's atlas. Seeking restarts the decoder on the same local file. The signed request is never given to FFmpeg.

`scripts/check-video` runs in the same Xvfb setup as the audio test. The test uploads an MP4 with sound, checks the changing pixels, pauses and seeks, transfers playback into a GPUI window and back, verifies one server request and deletes the original while playing in the separate window. The separate window closes. The Save as menu was inspected manually. Fullscreen needs a desktop window manager for verification.

`scripts/isolated-test cargo test -p murmur --lib isolated_media_formats -- --ignored` encodes and decodes synthetic MP3, M4A, AAC, FLAC, OGG, WAV, WMA, Opus, MP4, AVI, MKV, MOV, MPG, WebM and WMV files. Local Linux checks used FFmpeg 8.0.1. Tests verify completion and changing video frames. Checking these codecs on Windows and listening for sync on real output devices remain open.
