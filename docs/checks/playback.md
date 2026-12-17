# Attachment playback

![Paused audio after seeking](audio.png)

Click Play on a recording. The card expands in the conversation with the current position, playback speed, mute and volume. Drag the seek bar or use its keyboard arrows. Close the card to release the file. Playback is tied to the account, conversation and source post.

The Rust client uses Rodio and Symphonia for local decoding. It fetches the original with the active session only on request, checks HTTP status and size, and spools at most 512 MiB to an anonymous temporary file. The decoder only receives the file handle. Pause releases the sound device. Replay reopens the decoder against the existing copy.

## Linux checks

Run `xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-playback` with a disposable Mattermost Preview server. It uploads a synthetic WAV, verifies lazy loading, cancels a late response, simulates HTTP 403, retries and checks that seeking, volume and replay reuse the authenticated copy. Deleting the post closes the player. The test uses an isolated ALSA null device and has run with Noto and DejaVu Sans. Physical speaker quality requires a separate device check.

`cargo test -p murmur --lib playback` compares a sample after seeking with its value in a real PCM file written using Hound. `cargo test -p murmur-core media::playback` checks authorization, invalid identifiers, bounds, truncated data and cancellation.
