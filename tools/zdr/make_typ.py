"""Write a loose am_shop_fixings.ztyp: the stock type file with spare archetype records overwritten by
copies of the donor's record under new names and with the bounds of our .zdr. Same size as stock.
usage: make_typ.py <stock body> <out.ztyp> <spare_idx>=<name>=<file.zdr>[=<asset stem>][@hd=<m>][@lod=<m>] ...
       make_typ.py --list <stock body>    records that are cheap to give up (posters), with their index
(asset stem: the drawable the archetype loads, default <name>; stock records always have asset == name.
 A new stem needs the .zdr in mods/stream/<pack>/addon/ with tools/vise-vfs-early, which registers it before
 the type files are read; a stock stem replaces that stock drawable instead.
 @hd / @lod: the record's hdTextureDist (+0x70) / lodDist (+0x38) instead of the donor's 8.956 m / 60 m;
 field names checked by joaat in sixng lodlinks.rs. Two runs showed the donor's 8.956 m records in colour at
 11-90 m, but each had a stock prop with the same atlas in the scene; models seen black at distance in one
 earlier run are not explained yet.)
stock body: `vicerpf cat` of the type file in am_shop_fixings_metadata.rpf, see README.md step 2.
--list also needs am_shop_fixings-entries.jsonl beside the body, with entry names: run `vicerpf names build "$GAME"`
 once, then `vicerpf ls -l --json "$GAME/levels.rpf/levels/americas/props/commercial/am_shop_fixings.rpf"`.
vicerpf: found on PATH, or set VICERPF to its path.
"""
import json, os, struct, subprocess, sys

VICERPF = os.environ.get("VICERPF", "vicerpf")
ARR, STRIDE, N, DONOR = 0x41FA0, 0xB8, 464, 300        # CBaseArchetypeDef array (block 0x82d6fc83)
VFLAGS, PFLAGS = 0x90000, 0x3                           # from the TOC row of am_shop_fixings_metadata.rpf


def hashes(name):
    try:
        out = subprocess.run([VICERPF, "hash", name], capture_output=True, text=True, check=True).stdout
    except FileNotFoundError:
        sys.exit(f"vicerpf not found ({VICERPF}): put it on PATH or set VICERPF (README.md, step 1)")
    j = int(out.split("joaat")[1].split()[0], 16)
    n = int(out.split("name64")[1].split()[0], 16)
    return j, n


def joaat(s):  # own check of vicerpf's joaat
    h = 0
    for c in s.encode():
        h = (h + c) & 0xFFFFFFFF; h = (h + (h << 10)) & 0xFFFFFFFF; h ^= h >> 6
    h = (h + (h << 3)) & 0xFFFFFFFF; h ^= h >> 11
    return (h + (h << 15)) & 0xFFFFFFFF


def zdr_bounds(path):
    d = open(path, "rb").read()
    assert d[:4] == b"RSC8"
    sphere = struct.unpack_from("<4f", d, 16 + 0x20)
    lo = struct.unpack_from("<3f", d, 16 + 0x30)
    hi = struct.unpack_from("<3f", d, 16 + 0x40)
    return lo, hi, sphere


def list_spare(body):
    """Posters (drawable records with 'poster' in the name, no _batchlod): missing a few shop posters is the only cost."""
    b = open(body, "rb").read()
    assert len(b) == VFLAGS and b[0x10:0x14] == b"0DRP"
    entries = os.path.join(os.path.dirname(os.path.abspath(body)), "am_shop_fixings-entries.jsonl")
    names = {int(e["hash"], 16): e["name"] for e in map(json.loads, open(entries)) if e.get("hash") and e.get("name")}
    spare = []
    for i in range(N):
        o = ARR + i * STRIDE
        n, a = struct.unpack_from("<Q", b, o + 0x08)[0], struct.unpack_from("<Q", b, o + 0x20)[0]
        name = names[n]                                      # self-check: every record is an entry of the archive
        if struct.unpack_from("<I", b, o + 0x84)[0] == 2 and "poster" in name and not name.endswith("_batchlod"):
            assert a == n and i != DONOR                     # drawable records name their own asset
            spare.append((i, name))
    for i, name in spare:
        print(i, name)
    print(f"{len(spare)} of {N} records are posters that can carry a model")


def main():
    if sys.argv[1] == "--list":
        return list_spare(sys.argv[2])
    body, out, specs = sys.argv[1], sys.argv[2], sys.argv[3:]
    b = bytearray(open(body, "rb").read())
    stock = bytes(b)
    assert len(b) == VFLAGS and b[0x10:0x14] == b"0DRP"
    dn = struct.unpack_from("<Q", b, ARR + DONOR * STRIDE + 8)[0]
    assert dn == 0x6EFFD188BE34A35C, hex(dn)
    donor = stock[ARR + DONOR * STRIDE:ARR + (DONOR + 1) * STRIDE]
    # vi-data objects.json for the donor: lod_dist 60, hd_texture_dist 8.96
    assert struct.unpack_from("<f", donor, 0x38)[0] == 60 and abs(struct.unpack_from("<f", donor, 0x70)[0] - 8.956) < 1e-3
    for spec in specs:
        spec, *opts = spec.split("@")
        idx, name, zdr, *asset = spec.split("=")
        idx, asset = int(idx), (asset or [name])[0]
        assert idx != DONOR and 0 <= idx < N
        j, n = hashes(name)
        aj, an = hashes(asset)
        assert j == joaat(name) and aj == joaat(asset)
        assert stock.find(struct.pack("<Q", n)) == -1, "name already in the type file"
        o = ARR + idx * STRIDE
        old = stock[o:o + STRIDE]
        assert struct.unpack_from("<I", old, 0x84)[0] == 2, "spare must be a drawable record"
        r = bytearray(donor)
        r[0xA0:0xB0] = old[0xA0:0xB0]                    # keep the spare's own unique u64 pair (meaning unknown)
        struct.pack_into("<Q", r, 0x08, n)               # name
        struct.pack_into("<Q", r, 0x20, an)              # asset name (drawable)
        for k in (0x74, 0x78, 0x80, 0x88):               # joaat slots that hold the donor's joaat
            assert struct.unpack_from("<I", r, k)[0] == 0x3211AC91
            # shortcut: only +0x78 is known to be 'name'; the other three are guessed to follow the asset
            struct.pack_into("<I", r, k, j if k == 0x78 else aj)
        lo, hi, sph = zdr_bounds(zdr)
        struct.pack_into("<3f3f3ff", r, 0x40, *lo, *hi, *sph)
        for opt in opts:
            k, v = opt.split("=")
            struct.pack_into("<f", r, {"hd": 0x70, "lod": 0x38}[k], float(v))
            print(f"record {idx}: {k} = {float(v)} m")
        b[o:o + STRIDE] = r
        print(f"record {idx} -> {name} (asset {asset}): name64 {n:#018x} joaat {j:#010x} bb {lo} {hi} sphere {sph}")
    # self-check: only the named records changed, every other record still names itself
    changed = {i for i in range(N) if b[ARR + i * STRIDE:ARR + (i + 1) * STRIDE] != stock[ARR + i * STRIDE:ARR + (i + 1) * STRIDE]}
    assert changed == {int(s.split("=")[0]) for s in specs}, changed
    assert b[:ARR] == stock[:ARR] and b[ARR + N * STRIDE:] == stock[ARR + N * STRIDE:]
    word4 = 0x1F00 | ((VFLAGS << 4) & 0xFF) | (PFLAGS & 0xF)
    open(out, "wb").write(struct.pack("<4sIII", b"RSC8", word4, VFLAGS, PFLAGS) + b)
    print(f"wrote {out}: {16 + len(b)} bytes, word4 {word4:#x}")


main()
