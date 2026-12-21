#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Assemble a PengVIn ZIP from the known build products only."""
import argparse
import hashlib
from pathlib import Path
import struct
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
ARCHIVE = "LarpFPV-v0.16.0-Linux-PengVIn-x86_64.zip"
BINARIES = ("liblarpfpv_pengvin.so", "libfpvhost.so", "libanalog.so", "libfpv.so",
            "wing/chupito.so", "wing/mojito.so")
WING_LICENSES = ("INAV-AUTHORS", "INAV-LICENSE", "JSBSim-LGPL-2.1", "JSBSim-Expat",
                 "JSBSim-GeographicLib")
NOTICES = {
    "Santa-audio.txt": "tools/santa/SOUND-NOTICES.txt",
    "GPL-3.0.txt": "LICENSE",
    "vicerpf-MIT.txt": "tools/zdr/LICENSE.vicerpf",
    "quad-dependencies.txt": "tools/quad/NOTICE.txt",
    "vise-skate-MIT.txt": "tools/zdr/LICENSE.third-party",
    "quad-CC0.md": "tools/quad/README.md",
    "DejaVu-LICENSE.txt": "mod/movie/DejaVu-LICENSE",
    "Betaflight-font.md": "mod/movie/BFONT-README.md",
}
SIM_LICENSES = {
    "libfpv-MIT.txt": "LICENSE-MIT",
    "libfpv-GPL.txt": "LICENSE",
    "zstd-BSD.txt": "third_party/zstd/LICENSE",
    "SDL.txt": "third_party/SDL/LICENSE.txt",
    "betaflight.txt": "third_party/betaflight/LICENSE",
    "SimITL.txt": "third_party/SimITL/LICENSE",
    "fmt.txt": "third_party/fmt/LICENSE.rst",
    "imgui.txt": "third_party/imgui/LICENSE.txt",
    "libwebsockets.txt": "third_party/libwebsockets/LICENSE",
    "nlohmann.txt": "third_party/nlohmann/LICENSE.MIT",
}


def validate_elf(data, name):
    # ELF64 little endian, ET_DYN, EM_X86_64. Reject writable code or stack.
    if data[:7] != b"\x7fELF\x02\x01\x01" or data[16:20] != b"\x03\x00\x3e\x00":
        raise ValueError(f"{name} is not an x86-64 Linux shared library")
    phoff, = struct.unpack_from("<Q", data, 32)
    size, count = struct.unpack_from("<HH", data, 54)
    if size != 56 or count < 1 or phoff + size * count > len(data):
        raise ValueError(f"invalid program headers in {name}")
    for i in range(count):
        kind, flags = struct.unpack_from("<II", data, phoff + i * size)
        if (kind == 1 and flags & 3 == 3) or (kind == 0x6474e551 and flags & 1):
            raise ValueError(f"unexpected executable permissions in {name}")


def package(stage, lib_source, dest):
    files = {"mod.toml": ROOT / "linux/mod.toml", "README.md": ROOT / "linux/README.md"}
    files.update({n: stage / n for n in BINARIES})
    for wing in ("chupito", "mojito"):
        name = wing + ".xml"
        if (stage / "wing" / name).read_bytes() != (ROOT / "fpvhost/wing/dynamics" / name).read_bytes():
            raise ValueError(f"Mismatched aircraft XML: {name}")
        files["wing/" + name] = stage / "wing" / name
    for license_id in WING_LICENSES:
        path = f"wing/licenses/{license_id}.txt"
        files[path] = stage / path
    files.update({"licenses/" + name: ROOT / source for name, source in NOTICES.items()})
    files.update({"licenses/" + name: lib_source / source for name, source in SIM_LICENSES.items()})

    dest.parent.mkdir(parents=True, exist_ok=True)
    prefix = "mods/LarpFPV/"
    sums = {}
    with tempfile.TemporaryDirectory(dir=dest.parent) as work:
        output = Path(work) / ARCHIVE
        with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_DEFLATED) as z:
            for name, src in sorted(files.items()):
                if src.is_symlink() or not src.is_file():
                    raise ValueError(f"Missing or linked package input: {src}")
                data = src.read_bytes()
                if not data:
                    raise ValueError(f"Empty input: {name}")
                if name.endswith(".so"):
                    validate_elf(data, name)
                info = zipfile.ZipInfo(prefix + name)
                info.create_system = 3
                info.external_attr = (0o100755 if name.endswith(".so") else 0o100644) << 16
                z.writestr(info, data, compress_type=zipfile.ZIP_DEFLATED)
                sums[prefix + name] = hashlib.sha256(data).digest()
        with zipfile.ZipFile(output) as z:
            if z.namelist() != list(sums) or any(hashlib.sha256(z.read(n)).digest() != d for n, d in sums.items()):
                raise ValueError("ZIP verification failed")
        output.replace(dest)
    digest = hashlib.sha256(dest.read_bytes()).hexdigest()
    dest.with_name(dest.name + ".sha256").write_bytes(f"{digest}  {dest.name}\n".encode("utf-8"))
    print(f"{dest} ({len(sums)} files) SHA256 {digest}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stage", type=Path, required=True)
    parser.add_argument("--lib-source", type=Path, required=True)
    parser.add_argument("--out", type=Path, default=ROOT / "dist" / ARCHIVE)
    args = parser.parse_args()
    package(args.stage, args.lib_source, args.out)
