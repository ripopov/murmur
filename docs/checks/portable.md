# Portable desktop builds

Choose one x86-64 download from the [Murmur 0.1.1 release](https://github.com/ripopov/murmur/releases/tag/v0.1.1). The application includes the English dictionary and the FFmpeg programs it uses for playback. You can run it from your home directory without an installer, administrator access or a Rust toolchain.

The 0.1.1 builds include the same [three Russian CA certificates](transport.md#certificate-trust) as MatterLeast. This expands trust for all hostnames in Murmur. Your operating system and browser trust stores remain unchanged.

## Windows ZIP

1. Download `murmur-0.1.1-windows-x86_64.zip` and `SHA256SUMS`. In PowerShell, compare the hash from `Get-FileHash .\murmur-0.1.1-windows-x86_64.zip -Algorithm SHA256` with the corresponding entry.
2. Use **Extract All**. Open the **Murmur** folder and run **murmur.exe**. Leave the other files in place. The build is unsigned and Windows may display a publisher warning.
3. Enter your Mattermost server address and sign in. The portable client leaves the default `mattermost://` handler unchanged. If your identity provider returns a desktop link, use the [browser sign-in instructions](signin.md).

## Linux AppImage

Download `murmur-0.1.1-linux-x86_64.AppImage` and `SHA256SUMS` to the same directory. Check for an `OK` result for the file you chose.

```sh
sha256sum --check --ignore-missing SHA256SUMS
chmod +x murmur-0.1.1-linux-x86_64.AppImage
./murmur-0.1.1-linux-x86_64.AppImage
```

If the desktop cannot mount AppImages, start this build with `APPIMAGE_EXTRACT_AND_RUN=1 ./murmur-0.1.1-linux-x86_64.AppImage` or use the tarball.

## Linux tarball

Download `murmur-0.1.1-linux-x86_64.tar.gz` and `SHA256SUMS`. Use an empty directory to avoid mixing two versions.

```sh
sha256sum --check --ignore-missing SHA256SUMS
tar -xzf murmur-0.1.1-linux-x86_64.tar.gz
./Murmur/murmur
```

The Linux builds target glibc 2.35 or later on a graphical Wayland or X11 desktop. They use the desktop's graphics drivers, fonts, ALSA, D-Bus and Secret Service. Unlock the keyring to save logins and encrypted drafts. The AppImage and tarball use the same local profile.

On X11 desktops without a GPU, the Ubuntu 22.04 Mesa software Vulkan driver can accept input while displaying an entirely black window. Murmur recognizes the affected Lavapipe manifest and selects EGL on those systems. Hardware render nodes, Wayland sessions and explicit driver selections keep their usual behavior. No system settings change. If another software renderer shows a blank window, try `VK_ICD_FILENAMES='' ./Murmur/murmur` to use OpenGL for this launch.

## Using and updating Murmur

Use **Ctrl+K** to switch conversations, **Ctrl+F** to search and **Ctrl+Alt+L** to change the [workspace layout](workspace.md). The window controls follow the desktop. On a desktop with a system tray, Close can leave the client running. To change it, toggle **Keep running on close** in the [tray menu](tray.md).

Choose **Quit** or press **Ctrl+Shift+Q** before replacing the application. Extract a new version into its own folder. The client stores credentials and local data under the current OS account, outside the application folder. Copying an archive to another computer does not transfer your session. Sign out first on shared machines. Keep your existing client and profiles while evaluating Murmur. There is no automatic updater or importer for other applications’ profiles.

If upgrading from 0.1.0-alpha, use the same OS account and unlock its keyring. Connect to the original server once before changing the server address. The [sign-in guide](signin.md) explains copyable errors, retry, disconnect and server editing. **Ctrl+Alt+W** opens the connection settings for the current account.

## Building and checking

[Portable builds](../../.github/workflows/portable.yml) runs only on explicit dispatch. The workflow has read-only repository access. It never creates tags or publishes releases. Push and pull request checks are independent. Publication requires a separate release decision.

The workflow builds the locked Rust workspace with the pinned toolchain. It compiles the Linux binary on Ubuntu 22.04 and the Windows binary with the static MSVC runtime. [build-common](../../packaging/build-common) collects dictionary data, icon notices and the licenses for both dependency graphs. [build-media](../../packaging/build-media) checks the source archive and signature file hashes, then builds the standalone programs from [FFmpeg source](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz). The release includes the matching tarball and detached upstream signature. The helper build enables only file descriptor and pipe protocols.

[portable.py](../../packaging/portable.py) stages each distribution. The AppImage uses the pinned [type 2 runtime](https://github.com/AppImage/type2-runtime/releases/tag/20251108). The Linux binary loads a matched pair of `libxkbcommon` and `libxkbcommon-x11` together with `libxcb-xkb` from the adjacent `lib` directory. The packaging check rejects mismatched versions. No library search path is exported to other programs.

Each job opens the extracted product from a directory with spaces and Unicode characters. [verify-portable.py](../../packaging/verify-portable.py) checks the source revision, version, bundled files, shared libraries and decoding of MP4 and MPEG program streams. [check-desktop-chat](../../scripts/check-desktop-chat) signs in to an isolated loopback service, switches channels, restores drafts, posts, pastes rich and plain text, displays both frames of an authenticated GIF, switches layouts, edits a theme, reconnects and posts after quitting and reopening with the saved token. Windows also checks native window placement, caption controls, tray behavior and Quit. [check-appimage](../../scripts/check-appimage) signs in to a local Mattermost Preview server, saves a draft, quits, relaunches and verifies one delivery through the server API.

A second Linux job downloads the Ubuntu 22.04 packages on Ubuntu 24.04. It runs the tarball through the X11 chat and keyboard tests and the AppImage through the Wayland title bar test. This checks distribution compatibility beyond the build host.
