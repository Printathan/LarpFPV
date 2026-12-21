#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Build the in-process Linux simulator and the two optional INAV modules."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import urllib.request
import zipfile

ROOT = Path(__file__).resolve().parents[2]
WING = ROOT / "fpvhost/wing"
ARCHIVE = "LarpFPV-source-v0.15.0.zip"
URL = "https://github.com/Printathan/LarpFPV/releases/download/v0.15.0/" + ARCHIVE
SHA256 = "fc4a5920ba648ec91267f2af5bd7596b8834de406d6d98ff43aa01f5dd2e0de9"
MODELS = ("chupito", "mojito")
LOGIC_TESTS = ("fpv_input_tests", "fpv_wizard_tests", "fpv_rc_link_tests",
               "fpv_replay_tests", "fpv_video_tests", "fpv_synth_tests")


def run(*args, cwd=None):
    subprocess.run(args, check=True, cwd=cwd)


def unpack(archive, dst):
    # The verified release snapshot includes the upstream sources *before*
    # patching. Always get the actual mod, flight adapters and patches locally.
    if hashlib.sha256(archive.read_bytes()).hexdigest() != SHA256:
        raise SystemExit(f"Wrong SHA-256 for {archive}. Expected {ARCHIVE} ({SHA256}).")
    with zipfile.ZipFile(archive) as z:
        for name in z.namelist():
            if not name.startswith(("inav/", "jsbsim/", "LarpFPV/refs/libfpv/")):
                continue
            path = dst / name.removeprefix("LarpFPV/refs/")
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(z.read(name))


def patches():
    for prefix, count, subdir in (
        ("libfpv", 23, ""), ("sdl", 1, "third_party/SDL"),
        ("betaflight", 1, "third_party/betaflight"),
        ("linux-betaflight", 1, "third_party/betaflight"), ("linux-libfpv", 3, ""),
    ):
        files = sorted((ROOT / "patches").glob(prefix + "-*.patch"))
        if len(files) != count:
            raise SystemExit(f"Expected {count} patches for {prefix}, found {len(files)}.")
        for index, path in enumerate(files, 1):
            if not path.name.startswith(f"{prefix}-{index:04d}-"):
                raise SystemExit(f"Unexpected patch number in {path.name}")
            yield subdir, path


def prepare(build, archive, era=True):
    src = build / "src"
    digest = hashlib.sha256(SHA256.encode())
    series = list(patches())
    for _, path in series:
        digest.update(path.name.encode())
        digest.update(path.read_bytes())
    # Use libfpv's preset installer so each pilot can tune the ERAs independently.
    tuning = {}
    if era:
        for name in ("motor/itsfpv-t-hobby-2306-5-1750kv.json",
                     "quad/itsfpv-era-5.json", "quad/itsfpv-era-5-osmo.json"):
            tuning[name] = (ROOT / "tools/era/presets" / name).read_bytes()
            digest.update(name.encode())
            digest.update(tuning[name])
    stamp = ".sim-source"
    if (src / stamp).is_file() and (src / stamp).read_text() == digest.hexdigest():
        return src
    if src.exists():
        raise SystemExit(f"Source inputs differ or {src} already exists. Use a fresh --build directory.")

    # Extract outside the source tree of any previous build. The nested Git
    # indexes keep the upstream CMake patch checks away from the mod checkout.
    with tempfile.TemporaryDirectory(dir=build) as scratch:
        dst = Path(scratch) / "src"
        if archive is None:
            print(f"Downloading {URL}", flush=True)
            archive = Path(scratch) / ARCHIVE
            with urllib.request.urlopen(URL, timeout=90) as response, archive.open("wb") as out:
                shutil.copyfileobj(response, out)
        unpack(archive, dst)
        lib = dst / "libfpv"
        for subdir in ("", "third_party/SDL", "third_party/SimITL", "third_party/betaflight"):
            run("git", "init", "-q", cwd=lib / subdir)
            run("git", "config", "core.autocrlf", "false", cwd=lib / subdir)
        for subdir, path in series:
            run("git", "apply", "--whitespace=nowarn", path, cwd=lib / subdir)
        for name, data in tuning.items():
            with (lib / "assets/presets" / name).open("xb") as f:
                f.write(data)
        for part in ("SimITL", "betaflight"):
            run("git", "add", "-A", cwd=lib / "third_party" / part)
        (dst / stamp).write_text(digest.hexdigest())
        dst.rename(src)
    return src


def configure(source, output, *flags):
    run("cmake", "-G", "Ninja", "-S", source, "-B", output, "-DCMAKE_BUILD_TYPE=Release",
        "-DCMAKE_EXPORT_NO_PACKAGE_REGISTRY=ON", *flags)


def build_simulator(src, build, stage, jobs, test):
    output = build / "sim"
    # Private SDL polls radio/gamepad state. Rendering and sound belong to
    # PengVIn, so this instance needs neither a window nor an audio device.
    configure(src / "libfpv", output, "-DLIBFPV_SPLIT_PROCESS=OFF",
              "-DLIBFPV_WITH_SDL=ON", "-DLIBFPV_WITH_OVERLAY=ON",
              "-DLIBFPV_BUILD_EXAMPLES=OFF", "-DLIBFPV_BUILD_TESTS=" + ("ON" if test else "OFF"),
              "-DSDL_VIDEO=OFF", "-DSDL_AUDIO=OFF", "-DSDL_UNIX_CONSOLE_BUILD=ON")
    run("cmake", "--build", output, "--parallel", jobs, "--target", "fpv",
        *(LOGIC_TESTS if test else ()))
    if test:
        run("ctest", "--test-dir", output, "--output-on-failure", "--no-tests=error",
            "-R", "^(" + "|".join(LOGIC_TESTS) + ")$")
    shutil.copy2(output / "libfpv.so", stage)


def build_wings(src, build, stage, jobs):
    jsb = src / "jsbsim"
    inav = src / "inav"
    shared = src / "libfpv/src/shared"
    configure(jsb, build / "jsb", "-DBUILD_SHARED_LIBS=OFF", "-DBUILD_DOCS=OFF",
              "-DBUILD_PYTHON_MODULE=OFF", "-DCMAKE_DISABLE_FIND_PACKAGE_CxxTest=ON",
              "-DCMAKE_CXX_FLAGS=-fno-gnu-unique")
    run("cmake", "--build", build / "jsb", "--parallel", jobs, "--target", "libJSBSim")

    licenses = stage / "wing/licenses"
    licenses.mkdir(parents=True, exist_ok=True)
    for source, notice in (
        (inav / "LICENSE", "INAV-LICENSE"), (inav / "AUTHORS", "INAV-AUTHORS"),
        (jsb / "COPYING", "JSBSim-LGPL-2.1"),
        (jsb / "src/GeographicLib/LICENSE.txt", "JSBSim-GeographicLib"),
        (jsb / "src/simgear/xml/COPYING", "JSBSim-Expat"),
    ):
        shutil.copyfile(source, licenses / (notice + ".txt"))

    # Build two independent controller histories. Limit each ELF module to
    # one entry point so neither INAV nor JSBSim can interpose the other.
    for model in MODELS:
        variant = ["-DLARP_MOJITO_GT"] if model == "mojito" else []
        flags = ["-O2", "-fPIC", "-fvisibility=hidden", "-Wall", "-Wextra", *variant]
        controller = build / f"{model}_inav.o"
        dynamics = build / f"{model}_dynamics.o"
        run("gcc", "-std=gnu11", *flags, "-fwhole-program", "-fno-strict-aliasing",
            "-ffp-contract=off", "-I", WING / "inav", "-I", inav / "src/test/unit",
            "-I", inav / "src/main", "-c", WING / "inav/inav.c", "-o", controller)
        cpp = ["g++", "-std=gnu++17", *flags, "-fvisibility-inlines-hidden",
               "-fno-gnu-unique", "-fno-fast-math"]
        run(*cpp, "-DNDEBUG", "-DJSBSIM_STATIC_LINK", "-DXML_STATIC", "-isystem", jsb / "src",
            "-c", WING / "dynamics/dynamics.cpp", "-o", dynamics)
        run(*cpp, "-I", shared, "-shared", "-Wl,-z,defs", "-Wl,--exclude-libs,ALL",
            f"-Wl,--version-script={WING / 'export.map'}", WING / "module.cpp", controller,
            dynamics, build / "jsb/src/libJSBSim.a", "-lm", "-pthread",
            "-o", stage / "wing" / (model + ".so"))
        shutil.copy2(WING / "dynamics" / (model + ".xml"), stage / "wing")


def test_wings(src, build, stage, sdk, era=True):
    # A writable registry after .text would make the ELF code segment writable.
    for library in [stage / "libfpv.so", *(stage / "wing" / (name + ".so") for name in MODELS)]:
        segments = subprocess.check_output(["readelf", "-lW", library],
                                           env={**os.environ, "LC_ALL": "C"})
        if b" RWE " in segments:
            raise SystemExit(f"Writable executable segment in {library}")
    lib = src / "libfpv"
    flags = ["g++", "-std=c++17", "-O2", "-I", lib / "src/shared"]
    run(*flags, WING / "inav/inav_test.cpp", build / "chupito_inav.o", "-o", build / "inav_test")
    run(build / "inav_test")
    run("gcc", "-std=c11", "-O2", "-c", WING / "dynamics/dynamics_test.c",
        "-o", build / "dynamics_test.o")
    run(*flags, build / "dynamics_test.o", build / "chupito_dynamics.o",
        build / "jsb/src/libJSBSim.a", "-pthread", "-o", build / "dynamics_test")
    run(build / "dynamics_test", stage / "wing")
    for test in ("loop_test", "guidance_test", "switch_test", "mojito_test"):
        run(*flags, WING / (test + ".cpp"), "-ldl", "-o", build / test)
        run(build / test, cwd=stage)

    # Test in a fresh profile from an unrelated working directory. Loading a
    # partial wing set must leave every other preset available.
    with tempfile.TemporaryDirectory(dir=build) as tmp:
        work = Path(tmp)
        test = work / "session_test"
        run("gcc", "-std=gnu11", "-O2", "-I", sdk / "crates/pengvin-mod/include",
            "-I", lib / "include", WING / "session_test.c", "-L", stage, "-lfpv",
            "-pthread", "-lm", "-ldl", "-Wl,-rpath,$ORIGIN", "-o", test, cwd=ROOT)
        shutil.copy2(stage / "libfpv.so", work)
        profiles = work / "profiles"
        profiles.mkdir()
        folder = work / "wing"
        folder.mkdir()
        run(test, "1000", "only-none", cwd=profiles)
        for model, other in (MODELS, MODELS[::-1]):
            shutil.copy2(stage / "wing" / (model + ".so"), folder)
            xml = model + ".xml"
            shutil.copy2(stage / "wing" / xml, folder)
            run(test, "1000", "only-" + model, cwd=profiles)
            # Also reject a present module with the other model's XML.
            shutil.copy2(stage / "wing" / (other + ".so"), folder)
            shutil.copy2(folder / xml, folder / (other + ".xml"))
            run(test, "1000", "only-" + model, cwd=profiles)
            for file in folder.iterdir():
                file.unlink()
        for model in MODELS:
            for ext in (".so", ".xml"):
                shutil.copy2(stage / "wing" / (model + ext), folder)
        if era:
            run(test, "1000", "era", cwd=profiles)
        for hz in ("500", "1000", "8000"):
            for case in ("switch", "elevons", "contact", "mojito", "santa"):
                run(test, hz, case, cwd=profiles)
        for case in ("glide", "modes", "osd", "santa-off"):
            run(test, "1000", case, cwd=profiles)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-zip", type=Path, help=f"local {ARCHIVE} for offline builds")
    parser.add_argument("--build", type=Path, default=ROOT / "build/linux/sim")
    parser.add_argument("--stage", type=Path, help="scratch mods/LarpFPV destination")
    parser.add_argument("--sdk", type=Path, help="PengVIn source root, required for --test")
    parser.add_argument("--test", action="store_true")
    parser.add_argument("--era", action=argparse.BooleanOptionalAction, default=True,
                        help="include both editable itsFPV ERA presets (default on)")
    parser.add_argument("--prepare-only", action="store_true", help="only unpack and patch the sources")
    parser.add_argument("-j", "--jobs", type=int, default=min(6, os.cpu_count() or 1))
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("jobs must be positive")
    if not args.prepare_only:
        if sys.platform != "linux":
            parser.error("build on Linux, or use --prepare-only to check the patch series")
        if args.test and (not args.sdk or not (args.sdk / "crates/pengvin-mod/include/pengvin_mod.h").is_file()):
            parser.error("--test needs --sdk pointing to the PengVIn source root")
    build = args.build.resolve()
    stage = (args.stage or build / "mods/LarpFPV").resolve()
    build.mkdir(parents=True, exist_ok=True)
    src = prepare(build, args.source_zip, args.era)
    print(f"Simulator sources prepared in {src}", flush=True)
    if args.prepare_only:
        return
    stage.mkdir(parents=True, exist_ok=True)
    build_simulator(src, build, stage, str(args.jobs), args.test)
    build_wings(src, build, stage, str(args.jobs))
    if args.test:
        test_wings(src, build, stage, args.sdk.resolve(), args.era)
    print(f"Built libfpv.so and wing/ in {stage}")


if __name__ == "__main__":
    main()
