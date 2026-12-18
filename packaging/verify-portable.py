#!/usr/bin/env python3
"""Exercise the unpacked portable payload, including the actual media programs."""
import argparse
import hashlib
import json
import mmap
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile

sys.dont_write_bytecode = True
from portable import version


def check_dependencies(exe, platform):
    if platform == "windows":
        import pefile
        with pefile.PE(str(exe), fast_load=True) as image:
            assert image.FILE_HEADER.Machine == 0x8664, f"{exe.name} is not x86-64"
            image.parse_data_directories(directories=[
                pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_IMPORT"],
                pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT"],
            ])
            imports = list(image.DIRECTORY_ENTRY_IMPORT)
            imports.extend(getattr(image, "DIRECTORY_ENTRY_DELAY_IMPORT", ()))
            for entry in imports:
                name = entry.dll.decode("ascii").lower()
                if name.startswith(("api-ms-", "ext-ms-")):
                    continue
                assert not name.startswith(("msvcp1", "vcruntime", "concrt1", "vcomp1")), name
                assert (Path(os.environ["SystemRoot"]) / "System32" / name).is_file(), name
            print(f"{exe.name} only imports system DLLs")
    else:
        deps = sp.check_output(["ldd", exe], text=True)
        assert "not found" not in deps, deps
        if exe.name == "murmur":
            for lib in ("libxkbcommon.so.0", "libxkbcommon-x11.so.0", "libxcb-xkb.so.1"):
                assert str(exe.parent / "lib" / lib) in deps, deps
        print(deps)


def play(ffmpeg, probe, sample):
    guards = "-v quiet -max_alloc 67108864 -max_streams 12 -probesize 8388608 " \
             "-analyzeduration 5000000 -protocol_whitelist fd " \
             "-format_whitelist mov,matroska,webm,ogg,avi,mpeg,mp3,flac,wav,aiff,asf,aac"
    for helper in ffmpeg, probe:
        protocols = sp.check_output([helper, "-hide_banner", "-protocols"], text=True)
        assert protocols.split("Input:")[1].split() == ["fd", "pipe", "Output:", "fd", "pipe"]
    with sample.open("rb") as media:
        meta = sp.check_output([probe, *guards.split(), "-show_entries",
                                "stream=codec_type,width,height:format=duration",
                                "-of", "json", "-i", "fd:"], stdin=media, timeout=15)
        assert {track["codec_type"] for track in json.loads(meta)["streams"]} == {"audio", "video"}
    # Use a seekable input handle, BGRA frames on stdout and stereo float
    # samples on stderr, just like src/playback/video/probe.rs.
    with sample.open("rb") as media:
        command = [ffmpeg, *guards.split(), "-nostdin", "-threads", "2", "-filter_threads", "1",
                   "-i", "fd:", "-map", "0:V:0", "-vf",
                   "fps=24:start_time=0,scale=768:432:force_original_aspect_ratio=decrease,"
                   "pad=768:432:(ow-iw)/2:(oh-ih)/2,setsar=1",
                   "-pix_fmt", "bgra", "-f", "rawvideo", "-threads", "1", "pipe:1",
                   "-map", "0:a:0", "-af", "aresample=async=1:first_pts=0",
                   "-ac", "2", "-ar", "48000", "-f", "f32le", "pipe:2"]
        result = sp.run(command, stdin=media, capture_output=True, timeout=30, check=True)
    frame_size = 768 * 432 * 4
    frames, extra = divmod(len(result.stdout), frame_size)
    assert not extra and 12 <= frames <= 16 and result.stdout[:frame_size] != result.stdout[-frame_size:]
    assert 180000 <= len(result.stderr) <= 270000 and any(result.stderr)
    print(f"{sample.name} decoded {frames} frames and {len(result.stderr) // 8} stereo samples")


def verify():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("samples", type=Path, nargs="+")
    args = parser.parse_args()
    exe = args.executable.resolve(strict=True)
    root = exe.parent
    platform = "windows" if os.name == "nt" else "linux"
    release = version()
    bundle = Path("core/certificates/matterleast-ruca-bundle.pem").read_bytes()
    with exe.open("rb") as binary, mmap.mmap(binary.fileno(), 0, access=mmap.ACCESS_READ) as program:
        assert program.find(bundle) >= 0, "Default certificate bundle missing from portable binary"
    commit = sp.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    assert (root / "BUILD.txt").read_text().splitlines() == [
        f"Murmur {release}", f"{platform} x86_64", f"https://github.com/ripopov/murmur/commit/{commit}"]
    for item in ("Read me.txt", "licenses/FFmpeg-LGPL-2.1.txt", "licenses/Rust-components.txt",
                 "licenses/Lucide.txt", "licenses/English-dictionary.txt",
                 "share/hunspell/en_US.aff", "share/hunspell/en_US.dic"):
        assert (root / item).stat().st_size > 100, item
    assert {file.name for file in root.iterdir()} == {
        "BUILD.txt", "Read me.txt", "licenses", "share", "murmur" + exe.suffix,
        "ffmpeg" + exe.suffix, "ffprobe" + exe.suffix} | ({"lib"} if platform == "linux" else set())
    helpers = [root / (name + exe.suffix) for name in ("ffmpeg", "ffprobe")]
    for program in [exe, *helpers]:
        check_dependencies(program, platform)
    with tempfile.TemporaryDirectory() as work:
        result = sp.run([exe, "--version"], cwd=work, text=True, capture_output=True,
                        timeout=15, check=True)
        if platform == "linux" or result.stdout:
            assert result.stdout.strip() == f"Murmur {release}", result
        assert not list(Path(work).iterdir())
    for sample in args.samples:
        play(*helpers, sample.resolve(strict=True))
    digest = hashlib.sha256()
    with exe.open("rb") as binary:
        while chunk := binary.read(1 << 20):
            digest.update(chunk)
    print(f"Murmur {release} for {platform} validated, sha256 {digest.hexdigest()}")


if __name__ == "__main__":
    verify()
