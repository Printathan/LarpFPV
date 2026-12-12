# Loose RSC8 .zdr served by vise-vfs: how the game consumes it (writer spec)

Tags: [D] verified in disassembly of game_scarlett_master.exe 1.0.2.1 (objdump, addresses are VAs, base 0x140000000); [V] verified in the vise-vfs source (github.com/letilav0/VISE, plugins/vise-vfs/src); [T] verified on stock data (the am_shop_fixings archive and its decompressed entries); [G] guess / inference.

## 1. Writer rules (summary)

```
+0x00 "RSC8"
+0x04 u32 word4 = 0x00001F00 | version            version = ((vflags & 0xF) << 4) | (pflags & 0xF) = 0xB1 for .zdr
+0x08 u32 vflags = V | 0xB                       V = virtual block size, multiple of 16, bit 31 = 0
+0x0C u32 pflags = P | 0x1                       P = physical block size, multiple of 16
+0x10 virtual block (V bytes), then physical block (P bytes), stored, no padding; file size = 16 + V + P
```
- V and P are free multiples of 16. There are no page-size classes or buckets. [D] If a block is >= 64 KiB it is split into two map blocks: a 64 KiB-multiple part and a remainder (section 4). The drawable's page map (+0x08 of the root object) must then hold count 2 for that block, with one 8-byte zero slot per map block. [T counts; G that a mismatch breaks]
- Keep version 0xB1 and keep the low byte of word4 equal to it. [D/T]
- Do not let any object or buffer cross the 64 KiB-multiple boundary of its block (offset `V & 0x7FFF0000` in the virtual block, `P & 0xFFFF0000` in the physical one). [G]

## 2. vise-vfs (what it passes, what it decides) [V]

- Scan: `mods/stream/` recursively. It ignores `.txt .md .ini` and an extensionless `readme`. Paths of 250 bytes or more, symlinks and `..` are skipped. The stem and extension are lowercased only for its own index (`stream_index.hpp` 274-300, 419-444).
- Bind (`stream_hook.cpp` 290-336, `seh_bind_raw_file`): it calls only `RawStreamer::sm_Instance` (ptr at 0x147BC7FC0, vtable 0x14631CDD0) through these slots:
  - `+0x2A8 GetEntryIndex(path)`
  - `+0x2C0 GetFileTypeId`
  - `+0x2B0 GetHash32`
  - `+0x2B8 GetHash64`
  - `+0x308 IsResource`

  It passes the full local UTF-8 path and nothing else: no size, no flags, no type, no hash. Everything is derived by the game from the path and the 16-byte file header.
- Bind failures: `exception while querying RawStreamer`, `RawStreamer::GetEntryIndex returned 0xFFFF`, `unknown RAGE streaming file type ID (0xFF)`, `RawStreamer asset has zero hash32 and hash64`.
- Mount-time intercept (`register_streaming_file_detour`, hook on 0x14258E220): for a packfile handle whose (typeId, hash32, hash64) matches a bound file, it swaps in the raw handle, then calls the original `RegisterStreamingFile`.
- Main-thread sync (`sync_pending_on_main_thread`): it reads `GetStreamingModuleByTypeId(typeId)` (0x1455AEC90), then `module->vt[+0x10]` FindSlot with key {kind 4, hash64} if `vt[+0xC8]` says the module uses 64-bit hashes, else {kind 3, hash32}. Then:
  - miss (0x3FFFFF): original `RegisterStreamingFile(&idx, rawIdx)`, an add-on;
  - hit, not loaded: `SetObjectHandle` (0x145561790) + `SetResourceFlag` (0x1455AEC40), a late replace;
  - hit, loaded: skipped.
- Log lines have the form `[vise-vfs] [stream:<kind>] <full path> (<detail>)`. WARN kinds always show. The `bound` kind shows only with `log_redirects=true`. Other INFO kinds show once per (kind, path) when `log_first_hits=true` (plugin_entry.cpp 175-208). The details are:
  - `rawIdx=%u typeId=%u rsc=%u` (bound)
  - `mount intercept: rpfHandle=0x%08X -> rawIdx=%u (typeId=%u strIdx=%u)`
  - `registered add-on: rawIdx=%u typeId=%u strIdx=%u`
  - `late replacement: strIdx=%u -> rawIdx=%u (typeId=%u rsc=%u)`
  - `already loaded in memory (strIdx=%u typeId=%u); skipped safely` (WARN)
  - `exception during add-on RegisterStreamingFile` / `exception during SetObjectHandle/SetResourceFlag` (sync_error, WARN)
  - the bind_failed reasons above (WARN)

  Summary lines are `stream sync: bound=.. addons=.. late_replacements=.. skipped_loaded=.. failures=..`, `initial stream scan: N stream asset(s) (K KB, ignored=I)`, and `[stream] hooked strPackfileManager::RegisterStreamingFile (RVA 0x0258E220); bound N stream file(s) (M failed)`.
- `rsc=1` in a log line proves that the game's IsResource accepted the header (section 3). The same log line also shows typeId=2 for .zdr.

## 3. RawStreamer entry (what GetEntryIndex stores) [D]

- `GetEntryIndex` = 0x1413DEF20, a thunk into 0x1413DEF30 with type 0xFF. It lowercases the path and turns `\` into `/` (0x145515B40). It de-duplicates by path in a hash table at this+0x27B0. Entries are 48 bytes, in pages of 1024 (`this+0x25A8 + 8*(idx>>10)`, slot `(idx&0x3FF)*48`).
- It calls the device's slot +0x1A8 (GetResourceInfo). For fiDeviceLocal that is **0x1428C6A60**:
  - `GetFileSize(path)`; if it is below 16, it fails;
  - `OpenBulk`, `ReadBulk(handle, base, entry, 16)`, `CloseBulk`;
  - it stores the 16 header bytes **verbatim** at entry+0x00..0x0F (whatever the magic);
  - entry+0x10 = file size, entry+0x18 = file time;
  - its return value (byte +4 if the magic is RSC8 and 16 bytes were read, else 0) is ignored by GetEntryIndex.
- Then entry+0x20 = path string, and entry+0x28 = type 0xFF (resolved lazily).
- **No size field other than the header exists.** Total file size (entry+0x10) is the only other number kept.
- Slots on the entry (vtable 0x14631CDD0):
  - `+0x2C0` 0x142A89930 GetFileTypeId: if the stored type is 0xFF, it takes the text after the last `.` (strrchr) of the name and maps it (0x14056EE50, table 0x1462FCD30: rpf=0, zmf=1, **zdr=2**, zft=3, zdd=4, ztd=5 ...), else 0xFF.
  - `+0x2B0` 0x1409ED480 Hash32: name = after last `/` (0x1409ED4D0), cut at the last `.` (strrchr), then 0x144FC21D0 (joaat-style finaliser `x*9; x^=x>>11; x+=x<<15`) of the lowercased stem.
  - `+0x2B8` 0x141FBF160 Hash64: same stem, hasher id 1 via 0x144F66800. That this is MurmurHash3 x64 low 64 bits (seed 0) is a VISE doc claim. [V doc, D for the stem]
  - `+0x308` **0x1400F63B0 IsResource = (u32 +0 == 0x38435352 "RSC8") && (byte +4 != 0)**. A version byte of 0 makes the file a non-resource.
  - `+0x2F0` 0x1400F6360 IsCompressed = IsResource && `((word4 >> 8) + 1) & 0x1F != 0`.
  - `+0x2F8` 0x141FBF1C0 Codec = `((word4 >> 8) + 1) & 0x1F` (0 when byte1 = 0x1F = stored). Byte1 is a codec id; 0x1F = stored. Other codec values are not decoded here; use 0x1F. Bytes 2 and 3 of word4 reach no tested bit. Write 0.
  - `+0x318` 0x142A89A40 GetResourceInfo: copies the u64 at entry+0x08 = (vflags, pflags).
  - `+0x2E0` 0x142A899C0 = entry+0x10 (file size).
  - `+0x2E8` 0x142A899F0 EntrySize = IsResource ? `(vflags & 0x7FFFFFF0) + (pflags & 0xFFFFFFF0)` (32-bit add) : entry+0x10. The skate generator's claim holds.
- Packfile header synthesis **0x1428CED60** (called from fiPackfile slot +0x1A8 = 0x1428CDDD0): it fetches the 20-byte resource-location column 0xBA180AFB232D1B4B (0x144EFCA60) and writes `"RSC8"`, then `word4 = 0x1F00 + (u8)(vflags << 4) + (pflags & 0xF)`, then u64 (vflags, pflags). A loose file that copies this is byte-identical to what the game builds for archived entries. [D]

## 4. Meaning of the flag words, and how the blocks are allocated [D]

- **Version** = `((vflags & 0xF) << 4) | (pflags & 0xF)`, checked in `RegisterStreamingFile` 0x14258E220. It first rejects the entry if the type has no module. If IsResource is true and `module+0x2C` (expected version) != 0, it computes the version from the flags (not from word4) and, on a mismatch, writes 0x0FFFFFFF to `*outStrIndex` and registers nothing (0x14258E275..0x14258E2B1).
- **Stock version per type** [T]: all 465 resource records of am_shop_fixings.rpf, as `(type, version, vflags bit31)` with counts:
  - `(2 zdr, 0xB1, 0)` x394
  - `(3 zft, 0x62, 0)` x70
  - `(4 zdd, 0x04, 0)` x1

  So .zdr = vflags low nibble 0xB, pflags low nibble 0x1. The drawable module's +0x2C value itself was not located (modules are built at run time). Since stock .zdr pass the check, 0xB1 is safe either way.
- Paths that check the version:
  - Add-on registration: yes (it calls the original RegisterStreamingFile).
  - Mount-time intercept: yes. A mismatch there gives 0x0FFFFFFF, so the stock slot is also lost. [D+V]
  - Late replace: **no**. It only calls SetObjectHandle and SetResourceFlag(1). [V]
- On success, the resource path computes `size = (vflags & 0x7FFFFFF0) + (pflags & 0xFFFFFFF0)` (0x14258E37D..0x14258E391) and passes it to `module->vt[+0x08](localIdx, size)`. This is size bookkeeping only. A late replace does not update it. [D; G that it is bookkeeping only]
- **Load-time map** = 0x144EFC910 + 0x144EFCAA0. It is built from the two flag words only, re-read through the slot's *current* handle at load time (0x144EFC970: strIndex, then handle table 0x14ABCC598, then collection slot +0x318). The replacement's own flags therefore decide the allocation, also after a late replace. [D]
  - map[0] (virtual count) = `(v & 0x7FFF0000 != 0) + (v & 0xFFF0 != 0)`
  - map[1] (physical count) = `(p >= 0x10000) + (p & 0xFFF0 != 0)`
  - Entries are 24 bytes at map+0x10: {src, dest = 0, size}, in this order:
    - virtual: {0x50000000, v & 0x7FFF0000}, {0x50000000 + (v & 0x7FFF0000), v & 0xFFF0}
    - physical: {0x60000000, p & 0xFFFF0000}, {0x60000000 + (p & 0xFFFF0000), p & 0xFFF0}

    Zero-size entries are left out. At most 2 + 2 map blocks.
  - vflags bit 31 is masked out of every size: it is a flag; stock value 0. pflags bit 31 is part of the size.
  - The low nibbles never reach a size.
- **Read**:
  - For a resource the loader reads from file offset 16: `edi=0x10` at 0x1425934B8, after the strIndex resource bit test 0x144EFC8E0.
  - The request length is `fileSize - 16` (0x1402B8084..0x1402B8092 for strStreaming, 0x142A8CBB0..0x142A8CBBE for the RawStreamer request).
  - The destination list is the map's (dest, size) pairs in map order (0x142A8CBEF loop). The file body is poured sequentially: virtual 64K part, virtual remainder, physical 64K part, physical remainder.
  - Hence body length must be exactly V + P. [D for the read; G that a mismatch fails or corrupts rather than being checked]
  - 0x14259395F sets bit 0x40 in the request when `fileSize > EntrySize` (always the case for a loose RSC8, by its 16-byte header). Meaning unknown. [D/G]
- **Limits**:
  - V <= 0x7FFFFFF0. P <= 0xFFFFFFF0. V + P must fit 32 bits (EntrySize adds in 32-bit).
  - No other bound or alignment beyond 16 was found in these routines. Allocator limits (for example a physical part of many MiB) were not checked. [D for masks, G for no further limits]
- **Relocation**: pointers are 0x5xxxxxxx / 0x6xxxxxxx source addresses resolved through the map ranges. The two parts of one block are separate map blocks, so separate destinations; that an object crossing the boundary would be split is a [G], consistent with vicerpf's claim that no stock resource has data across two blocks.
- **Page map inside the resource** (root +0x08 -> `{u64 0; u8 sysCount @+8; u8 gfxCount @+9; ...; one u64 zero slot per map block @+0x10}`): the donor has counts 1/1 at virtual 0x76B0 with 2 zero slots [T]. Across 394 stock .zdr, (sysCount, gfxCount) equals the map counts above in 394/394 [T]. Examples: `mint_decor_net_01d` V=0x26F0, P=0x57800 gives 1/2; `mint_decor_net_01c` P=0x7C520 gives 1/2. The game writes or uses these slots: [G], not traced. So when P grows past 0xFFFF, set gfxCount=2 and reserve 2 slots (and likewise for V).

## 5. Open

- The drawable module's expected version (+0x2C) and the strStreamingModule constructor were not found. Codec ids other than 0x1F are unknown. What 0x40 in request+0xA means is unknown. Where the allocator gets the dest pointers, and whether the 64K part and the remainder are contiguous, is unknown. Who reads or writes the page-map slots is unknown.
