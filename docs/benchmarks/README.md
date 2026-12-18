# Linux desktop measurements

## First matched run, 17 December 2026

Intel Core Ultra 7 265K, 91 GiB RAM, Ubuntu 26.04, kernel 7.0.0-48, Xvfb 1280×900×24. Release builds of MatterLeast a6ca36e7 (Qt 6.10.2 Widgets, bundled QCA and QtKeychain, no Hunspell or multimedia) and Murmur c86110b (Rust 1.100.1, GPUI 0.3.0, Kit 1.0.0). Both used the same disposable local Mattermost 12.2.0 Preview server. [MatterLeast conversation](matterleast.png) and [initial Murmur conversation](murmur-before.png) use synthetic data.

For each empty-profile startup measurement the reference harness alternated clients over ten runs, sampled every 20 ms, polled for a visible window every 200 ms, settled for two seconds and observed for three more. Startup is time to the first observed window. It does not measure when the user can interact. RSS includes shared mappings. Do not compare proportional or private memory across runs with different concurrent desktop processes.

Configuration | Client | Startup median | Steady RSS median | 140% startup / RSS target
---|---|---:|---:|---
[Default drivers](startup.json) | MatterLeast | 0.21 s | 137.44 MiB | reference
Default drivers | Murmur | 0.64 s | 274.36 MiB | fail / fail
[Mesa software control](mesa.json) | MatterLeast | 0.22 s | 137.98 MiB | reference
Mesa software control | Murmur | 0.22 s | 185.41 MiB | pass / pass

The default Murmur process mapped both Mesa and NVIDIA drivers. A separate inspection of resident mappings at the login screen found 54,424 KiB of LLVM, 52,368 KiB of NVIDIA GPU compiler, 20,980 KiB of NVIDIA control mappings and 34,532 KiB of heap. MatterLeast had 44,196 KiB of LLVM and 10,872 KiB of heap. Constraining the drivers in both test processes reduced the startup difference to below the harness polling resolution. The accepted ceiling is 40% over the reference. The default configuration remains above that limit. The control is diagnostic only. Murmur does not change the user's graphics driver selection.

### Signed-in test

A local test account with one team, three members, seven public channels, one direct message channel and 600 seeded historical posts scrolled up and down in Design. The test recorded elapsed time from each injected wheel notch to the first change in a 327×290 area in the post body. This includes input handling, frame scheduling, rendering and sampling. It is distinct from the 16.7 ms p95 frame time target. The test returned to the bottom, interrupted only this client's traffic for two seconds, inserted one post from a second account during the outage, restored connectivity, and timed the first successful WebSocket authentication response, hello or replayed post. Both recovered messages appeared in the final screenshots. The comparison used successive runs on the same account, so the second client saw the first client's recovery marker in history.

Client | Changed samples | Wheel latency median | p95 | Reconnect | 10 s reconnect target
---|---:|---:|---:|---:|---
MatterLeast | 120/120 | 4.42 ms | 5.94 ms | 3.43 s | pass
Murmur | 120/120 | 29.15 ms | 47.20 ms | 0.96 s | pass

The gap in scroll latency warrants profiling. A single sequence cannot establish a stable distribution of reconnect times.

## Portable alpha candidate, 18 December 2026

The same host, Xvfb settings and reference binary were used for a local optimized build of [2cc2992](https://github.com/ripopov/murmur/commit/2cc2992). These measurements describe the local build. The published Linux packages are built on Ubuntu 22.04. Each startup figure is the median of ten launches.

Configuration | MatterLeast startup | Murmur startup | MatterLeast steady RSS | Murmur steady RSS
---|---:|---:|---:|---:
[Default drivers](alpha-startup.json) | 0.22 s | 0.64 s | 138.28 MiB | 291.54 MiB
[Mesa software control](alpha-mesa.json) | 0.21 s | 0.22 s | 138.21 MiB | 208.31 MiB

Restricting both test processes to Mesa reduced Murmur's startup time by about 0.42 s and steady RSS by 83 MiB. Default startup and memory remain above the 40% budget. Memory also exceeded it under Mesa. Both measurements use the host's available render devices. The [legacy software rendering workaround](../checks/portable.md#linux-tarball) does not apply on this machine.

In the 600-post test, both clients produced all 120 visible changes and displayed the message sent while disconnected. Murmur's wheel-to-pixel latency was 28.27 ms at the median and 44.71 ms at p95. MatterLeast measured 4.52 and 6.27 ms. Murmur reconnected in 0.93 s and MatterLeast in 3.33 s. The single reconnect sample and virtual display limit comparisons with everyday desktop use.

## Reproduce

Use the disposable server and Linux test dependencies from the [build guide](../../README.md), plus python3-xlib and python3-pil. Run from the Murmur root with an independent release build of the baseline. Use a new work directory for each run. Set `MURMUR_TEST_PORT` to the disposable server's port (default 18065). Leave the test server's Site URL empty so it accepts the loopback relay's WebSocket origin. The scripts exercise the sign-in layout and coordinates at these revisions. A local wallet prompt can require dismissal on desktops with KDE Wallet.

```sh
cargo build --locked --release
out=$(mktemp -d)
export QT_QPA_PLATFORM=xcb
unset WAYLAND_DISPLAY
xvfb-run -a -s '-screen 0 1280x900x24' scripts/isolated-test \
  python3 ../matterleast/scripts/memory-regression.py \
    --binary MatterLeast "$ML_BINARY" --binary Murmur "$PWD/target/release/murmur" \
    --repeat 10 --hold 3 --settle 2 --output "$out/startup"
scripts/scenario "$out/data.json"
xvfb-run -a -s '-screen 0 1280x900x24' scripts/isolated-test scripts/measure-session \
  --reference "$ML_BINARY" "$out/data.json" "$out/qt"
xvfb-run -a -s '-screen 0 1280x900x24' scripts/isolated-test scripts/measure-session \
  target/release/murmur "$out/data.json" "$out/rust"
```

For the software control, repeat the startup test in a subshell with these settings on a matching Mesa installation.

```sh
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
export __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json
export LIBGL_ALWAYS_SOFTWARE=1 LP_NUM_THREADS=4
```
