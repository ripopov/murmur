#!/usr/bin/env python3
"""Stage versioned, installation-free desktop releases from a locked build."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import tarfile
import tempfile
import zipfile

APP_ID = "io.github.ripopov.Murmur"
RUNTIME_SHA256 = "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"
RUNTIME_URL = "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64"


def version():
    data = json.loads(sp.check_output([
        "cargo", "metadata", "--locked", "--no-deps", "--format-version", "1",
    ]))
    root, = [pkg for pkg in data["packages"] if pkg["name"] == "murmur"]
    return root["version"]


def stage(args, directory, release):
    ext = ".exe" if os.name == "nt" else ""
    shutil.copytree(args.support / "common", directory)
    for name in ("ffmpeg", "ffprobe"):
        helper = name + ext
        shutil.copyfile(args.support / args.platform / helper, directory / helper)
        (directory / helper).chmod(0o755)
    shutil.copytree(args.support / args.platform / "licenses", directory / "licenses",
                    dirs_exist_ok=True)
    exe = directory / ("murmur" + ext)
    shutil.copyfile(args.binary, exe)
    exe.chmod(0o755)
    commit = sp.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    (directory / "BUILD.txt").write_text(
        f"Murmur {release}\n{args.platform} x86_64\nhttps://github.com/ripopov/murmur/commit/{commit}\n",
        encoding="utf-8")
    if os.name != "nt":
        include_x11(directory, exe)
        output = sp.check_output([exe, "--version"], text=True).strip()
        if output != f"Murmur {release}":
            raise ValueError(f"Unexpected binary version {output!r}")


def include_x11(directory, exe):
    # xkbcommon-x11 and xkbcommon share internal keymap structures. Mixing
    # versions can crash on the first keyboard event even when ldd succeeds.
    # A relative RUNPATH keeps these libraries private to Murmur.
    versions = sp.check_output(["dpkg-query", "-W", "-f=${Version}\n",
                                "libxkbcommon0", "libxkbcommon-x11-0"], text=True).splitlines()
    if len(versions) != 2 or versions[0] != versions[1]:
        raise RuntimeError(f"Incompatible xkbcommon packages {versions}")
    libs = directory / "lib"
    libs.mkdir()
    for package, library in (("libxkbcommon0", "libxkbcommon.so.0"),
                             ("libxkbcommon-x11-0", "libxkbcommon-x11.so.0"),
                             ("libxcb-xkb1", "libxcb-xkb.so.1")):
        path = Path("/usr/lib/x86_64-linux-gnu") / library
        shutil.copyfile(path, libs / library)
        shutil.copyfile(Path("/usr/share/doc") / package / "copyright",
                        directory / "licenses" / (package + ".txt"))
    sp.run(["patchelf", "--set-rpath", "$ORIGIN/lib", exe], check=True)
    sp.run(["patchelf", "--set-rpath", "$ORIGIN", libs / "libxkbcommon-x11.so.0"], check=True)
    deps = sp.check_output(["ldd", exe], text=True)
    if "not found" in deps or any(str(lib) not in deps for lib in libs.iterdir()):
        raise RuntimeError(deps)


def appimage(directory, destination, runtime):
    if not runtime:
        runtime = directory.parent / "runtime"
        sp.run(["curl", "--proto", "=https", "-fsSL", "--retry", "4", RUNTIME_URL,
                "-o", runtime], check=True)
    data = runtime.read_bytes()
    if hashlib.sha256(data).hexdigest() != RUNTIME_SHA256:
        raise ValueError("Unexpected AppImage type 2 runtime checksum")
    shutil.copyfile("packaging/linux/AppImage-runtime.txt", directory / "licenses/AppImage-runtime.txt")
    desktop = f"{APP_ID}.desktop"
    icon = f"{APP_ID}.svg"
    shutil.copyfile(Path("packaging/linux") / desktop, directory / desktop)
    shutil.copyfile(Path("assets") / icon, directory / icon)
    (directory / ".DirIcon").symlink_to(icon)
    (directory / "AppRun").symlink_to("murmur")
    sp.run(["desktop-file-validate", directory / desktop], check=True)
    image = directory.parent / "new.AppImage"
    sp.run(["mksquashfs", directory, image, "-all-root", "-noappend", "-no-xattrs",
            "-no-progress", "-comp", "zstd", "-offset", str(len(data))], check=True)
    with image.open("r+b") as output:
        output.write(data)
        if output.read(4) != b"hsqs":
            raise ValueError("Missing embedded SquashFS")
    image.chmod(0o755)
    shutil.move(image, destination)


def root_member(info):
    info.uid = info.gid = 0
    info.uname = info.gname = "root"
    return info


def build():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--support", required=True, type=Path)
    parser.add_argument("--out", type=Path, default=Path("target/releases"))
    parser.add_argument("--runtime", type=Path, help="Pre-fetched AppImage runtime")
    args = parser.parse_args()
    args.platform = "windows" if os.name == "nt" else "linux"
    release = version()
    args.out.mkdir(exist_ok=True, parents=True)
    name = f"murmur-{release}-{args.platform}-x86_64"
    with tempfile.TemporaryDirectory(prefix="Murmur portable ") as tmp:
        app = Path(tmp) / "Murmur"
        stage(args, app, release)
        if os.name == "nt":
            with zipfile.ZipFile(args.out / f"{name}.zip", "w", zipfile.ZIP_DEFLATED) as archive:
                for file in sorted(app.rglob("*")):
                    if file.is_file():
                        archive.write(file, file.relative_to(app.parent))
        else:
            with tarfile.open(args.out / f"{name}.tar.gz", "w:gz", compresslevel=6) as archive:
                archive.add(app, arcname=app.name, filter=root_member)
            appimage(app, args.out / f"{name}.AppImage", args.runtime)


if __name__ == "__main__":
    build()
