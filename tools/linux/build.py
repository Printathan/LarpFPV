#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Build and package the native x86-64 PengVIn port. Never install or launch the game."""
import argparse
import hashlib
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
import urllib.request
import zipfile

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import package
import sim

ROOT = sim.ROOT
SDK = ROOT / "tools/dl/pengvin"
REVISION = "bd66bedcb0c35edd55cee7e90a3a0a9e207dce47"
SDK_SHA256 = "4d4df4e0f4f0785728a568706fe590d716eadcbc104dcef56c0fea4f56ae0668"
TARGET = "x86_64-unknown-linux-gnu"


def prepare_sdk(source):
    # Copy only the out-of-tree mod API and workspace metadata. The title,
    # PengVIn loader, other mods and their build outputs are never inputs.
    api = source / "crates/pengvin-mod"
    paths = [source / "Cargo.toml", api / "Cargo.toml", api / "include/pengvin_mod.h",
             *(api / "src").glob("*.rs")]
    digest = hashlib.sha256()
    inputs = {}
    for path in sorted(paths, key=lambda x: x.relative_to(source).as_posix()):
        rel = path.relative_to(source).as_posix()
        data = path.read_bytes().replace(b"\r\n", b"\n")
        digest.update(rel.encode() + b"\0" + data + b"\0")
        inputs[rel] = data
    if digest.hexdigest() != SDK_SHA256:
        raise SystemExit(f"Use the PengVIn SDK at commit {REVISION} (ABI 1.4).")
    for name, data in inputs.items():
        supply(SDK / name, data)


def supply(path, data):
    if path.exists():
        if path.read_bytes().replace(b"\r\n", b"\n") != data.replace(b"\r\n", b"\n"):
            raise SystemExit(f"Conflicting dependency at {path}. Use a clean checkout.")
    else:
        path.parent.mkdir(exist_ok=True, parents=True)
        with path.open("xb") as out:
            out.write(data)


def prepare_archive(source, build):
    source = source or (build / sim.ARCHIVE)
    if not source.exists() and source == build / sim.ARCHIVE:
        with tempfile.TemporaryDirectory(dir=build) as work:
            part = Path(work) / sim.ARCHIVE
            with urllib.request.urlopen(sim.URL, timeout=90) as stream, part.open("wb") as dest:
                shutil.copyfileobj(stream, dest)
            if hashlib.sha256(part.read_bytes()).hexdigest() != sim.SHA256:
                raise SystemExit("Unexpected release source checksum")
            part.rename(source)
    if hashlib.sha256(source.read_bytes()).hexdigest() != sim.SHA256:
        raise SystemExit(f"Expected the original {sim.ARCHIVE}")
    core = Path("tools/dl/vicerpf-quad/core")
    with zipfile.ZipFile(source) as z:
        for name in z.namelist():
            if name.startswith(f"LarpFPV/{core.as_posix()}/") and not name.endswith("/"):
                supply(ROOT / name.removeprefix("LarpFPV/"), z.read(name))
    return source


def run(*args, cwd=ROOT):
    subprocess.run(args, cwd=cwd, check=True)


def host(build, stage, lib, tests):
    common = ["gcc", "-std=gnu11", "-O2", "-I", lib / "include",
              "-I", SDK / "crates/pengvin-mod/include"]
    links = ["-L", stage, "-lfpv", "-lm", "-ldl", "-pthread"]
    run(*common, "-Wall", "-Wextra", "-Wno-format-truncation", "-fPIC", "-fvisibility=hidden",
        "-shared", "-s", "-Wl,-z,defs", "-Wl,-z,relro,-z,now", "-Wl,-rpath,$ORIGIN",
        "fpvhost/fpvhost.c", *links, "-o", stage / "libfpvhost.so")
    if not tests:
        return
    with tempfile.TemporaryDirectory(dir=build) as temp:
        test = Path(temp) / "check"
        for src in ("fpvhost/camera_step_test.c", "fpvhost/linux/platform_test.c",
                    "fpvhost/santa_voice_test.c"):
            run(*common, "-ffunction-sections", "-fdata-sections", src,
                "-Wl,--gc-sections", "-lm", "-ldl", "-pthread", "-o", test)
            run(test, cwd=temp)
        for src in ("fpvhost/linux/session_test.c", "fpvhost/replay_test.c"):
            run(*common, "-DGetCurrentProcessId=getpid", src, *links,
                "-Wl,-rpath," + str(stage), "-o", test)
            run(test, cwd=temp)
        run(*common, "tools/linux/offline.c", "-ldl", "-o", test)
        run(test, stage, cwd=temp)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sdk", type=Path, default=SDK, help="PengVIn checkout at " + REVISION)
    parser.add_argument("--build", type=Path, default=ROOT / "build/linux")
    parser.add_argument("--source-zip", type=Path, help=f"local {sim.ARCHIVE}")
    parser.add_argument("--out", type=Path, default=ROOT / "dist" / package.ARCHIVE)
    parser.add_argument("--prepare-only", action="store_true", help="check SDK, sources and patch series")
    parser.add_argument("--test", action="store_true", help="run CPU tests including the plugin entry smoke test")
    parser.add_argument("--test-vulkan", action="store_true", help="also run Vulkan tests (requires an ICD)")
    parser.add_argument("--era", action=argparse.BooleanOptionalAction, default=True,
                        help="include both editable itsFPV ERA presets (default on)")
    parser.add_argument("-j", "--jobs", type=int, default=min(6, os.cpu_count() or 1))
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("jobs must be positive")
    # Both INAV and JSBSim use GCC-specific options. Keep CMake consistent.
    os.environ.update(CC="gcc", CXX="g++")
    if not args.prepare_only and (sys.platform != "linux" or platform.machine() != "x86_64"):
        parser.error("build on Linux x86-64, or use --prepare-only")
    root = args.build.resolve()
    root.mkdir(parents=True, exist_ok=True)
    if not (args.sdk / "crates/pengvin-mod/include/pengvin_mod.h").is_file():
        parser.error("pass --sdk /path/to/PengVIn")
    prepare_sdk(args.sdk.resolve())
    archive = prepare_archive(args.source_zip, root)
    simulator = root / "sim"
    stage = root / "mods/LarpFPV"
    tests = args.test or args.test_vulkan
    run(sys.executable, ROOT / "tools/linux/sim.py", "--sdk", SDK, "--build", simulator,
        "--stage", stage, "--source-zip", archive.resolve(), "-j", str(args.jobs),
        *(["--test"] if tests else []), *(["--prepare-only"] if args.prepare_only else []),
        "--era" if args.era else "--no-era")
    if args.prepare_only:
        return
    lib = simulator / "src/libfpv"
    run("sh", ROOT / "tools/linux/analog.sh", stage, SDK / "crates/pengvin-mod/include",
        *(["--test"] if args.test_vulkan else []))
    cargo = ["--locked", "--release", "--target", TARGET, "--target-dir", root / "cargo",
             "--manifest-path", ROOT / "linux/Cargo.toml", "-j", str(args.jobs)]
    run("cargo", "build", *cargo)
    shutil.copy2(root / "cargo" / TARGET / "release/liblarpfpv_pengvin.so", stage)
    if tests:
        run("cargo", "test", *cargo)
        run("rustc", "--test", "--edition=2021", "zrox/crates/zrox-rt/src/linux.rs",
            "-o", root / "platform-test")
        run(root / "platform-test")
    host(root, stage, lib, tests)
    for name in ("mod.toml", "README.md"):
        shutil.copy2(ROOT / "linux" / name, stage)
    package.package(stage, lib, args.out.resolve())


if __name__ == "__main__":
    main()
