# Attachment playback

![Paused audio after seeking](audio.png)

Click Play on a recording. The card expands in the conversation with the current position, playback speed, mute and volume. Drag the seek bar or use its keyboard arrows. Close the card to release the file. Playback is tied to the account, conversation and source post.

The Rust client uses Rodio and Symphonia for local decoding. It fetches the original with the active session only on request, checks HTTP status and size, and spools at most 512 MiB to an anonymous temporary file. The decoder only receives the file handle. Pause releases the sound device. Replay reopens the decoder against the existing copy.

## Linux checks

Run `xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-playback` with a disposable Mattermost Preview server. It uploads a synthetic WAV, verifies lazy loading, cancels a late response, simulates HTTP 403, retries and checks that seeking, volume and replay reuse the authenticated copy. Opening a second account, switching tabs or deleting the post closes the player. Returning to a tab requires an explicit new playback request. The test uses an isolated ALSA null device and has run with Noto and DejaVu Sans. Physical speaker quality requires a separate device check.

`cargo test -p murmur --lib playback` compares a sample after seeking with its value in a real PCM file written using Hound. `cargo test -p murmur-core media::playback` checks authorization, invalid identifiers, bounds, truncated data and cancellation.

## Video and other codecs

![Video playing inside the conversation](video.png)

The [portable desktop packages](portable.md) include FFmpeg and ffprobe for video and for audio formats unavailable in Symphonia. For a source build, provide both programs (6.1 or later) on PATH or alongside Murmur. Supported formats depend on the available codecs. Use the pop-out button or double-click the video. Space toggles playback, Left and Right move five seconds, F11 toggles fullscreen, Ctrl+S saves a copy and Esc returns to the conversation. Right-click a video for Save as.

The FFmpeg subprocess only accepts an inherited file descriptor. Format, allocation, stream count and probe time are bounded. The player decodes up to 768 × 432 at 24 frames per second for inline and detached playback. It retains two queued frames, limits the audio queue, and releases replaced frames from GPUI's atlas. Seeking restarts the decoder on the same local file. The signed request is never given to FFmpeg.

`scripts/check-video` runs in the same Xvfb setup as the audio test. The test uploads an MP4 with sound, checks the changing pixels, pauses and seeks, transfers playback into a GPUI window and back, verifies one server request and deletes the original while playing in the separate window. The separate window closes. The Save as menu was inspected manually. Fullscreen needs a desktop window manager for verification.

`scripts/isolated-test cargo test -p murmur --lib isolated_media_formats -- --ignored` encodes and decodes synthetic MP3, M4A, AAC, FLAC, OGG, WAV, WMA, Opus, MP4, AVI, MKV, MOV, MPG, WebM and WMV files. Local Linux checks used FFmpeg 8.0.1. Tests verify completion and changing video frames. Checking these codecs on Windows and listening for sync on real output devices remain open.

## Voice messages

![Holding the microphone in an empty composer](voice.png)

Hold the microphone at the right of an empty composer to record, release to send or drag away and release to cancel. With the composer focused, Ctrl+Shift+R starts keyboard recording, Enter sends and Esc discards. Switching away from the account, conversation or window cancels capture. The icon is unavailable while editing, sending or preparing another attachment, or when uploads are disabled.

CPAL captures the default device. A bounded ring buffer from `rtrb` separates the audio callback from Hound's mono PCM WAV writer. Recordings shorter than 350 ms are discarded. The recorder stops at the smaller of the server upload limit and 95,000,000 bytes. It checks the finalized file against the server limit and requires fewer than 100,000,000 bytes. An anonymous temporary file exists during capture. Encrypted retry data uses the RustCrypto STREAM construction with 64 KiB authenticated chunks and a key stored inside the account's encrypted state. A successful upload becomes an ordinary Mattermost file attachment.

`scripts/check-voice` uses isolated ALSA input. It exercises short press, drag away, Esc, window focus loss, release to send and keyboard delivery. The test server rejects the first upload. After a process restart the retry produced a byte-identical WAV on the real server. `scripts/isolated-test cargo test -p murmur --lib isolated_voice -- --ignored` verifies the PCM container. Unit tests cover recording limits, duration formatting, chunk boundaries, altered files and account isolation. None of these tests needs permission to record a physical microphone.
