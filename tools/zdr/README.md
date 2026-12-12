# Custom models in the game (.zdr)

These scripts turn a GLB into a GTA VI drawable (`.zdr`) that the game loads as a normal prop. The
model gets the game's own lighting, shadows and reflections. Three race gates come with it, made
by a script, so you can try the whole route without a model of your own.

Nothing here contains game data. A converted model carries a few KB of a stock prop (the donor),
and the type file is a modified game file, so you make both on your own machine from your own game.
Never share the `.zdr` or `.ztyp` files you build; share the GLB and these steps instead.

Everything is Python 3 with the standard library only. Tested on Linux with game build 1.0.2.1
(Xbox Series files) under Larp. On Windows use `py -3` for `python3`.

| File | What it does |
| --- | --- |
| `glb2zdr.py` | GLB to `.zdr` on the donor. `--check` re-reads the result and tests it. |
| `make_gate.py` | Writes a race gate as a GLB: `square`, `arch` or `cube`. |
| `make_typ.py` | Writes the type file that gives each model its own name. |
| `loose-rsc8.md` | How the game reads a loose `.zdr`: header, block sizes, limits. |
| `vicerpf-loose.patch` | Optional: lets vicerpf turn our `.zdr` back into a GLB, to look at it offline. |

Licences: the scripts are GPL-3.0 like the rest of the repository. Parts of `glb2zdr.py` are adapted from
vise-skate's generator (MIT, notice in `LICENSE.third-party`); `vicerpf-loose.patch` is under vicerpf's MIT
licence (`LICENSE.vicerpf`). Both are compatible with GPL-3.0.

## 1. Get vicerpf

[vicerpf](https://github.com/0x000NULL/vicerpf) (MIT) reads the game's archives. Build it at the
commit these steps were tested with:

    git clone https://github.com/0x000NULL/vicerpf
    cd vicerpf
    git checkout 582b5abee574c5a748728199322627dd7914d8ef
    git apply /path/to/LarpFPV/tools/zdr/vicerpf-loose.patch    # optional, see step 5
    cargo build --release

The program is `target/release/vicerpf` (`vicerpf.exe` on Windows). Put it on your PATH, or set
`VICERPF` to its full path. `make_typ.py` uses it to hash names.

On Windows, building vicerpf also needs a C compiler, because one of its crates (`ring`) compiles C code and
looks for `cl.exe`. Install the MSVC Build Tools, or point the build at clang-cl (for example llvm-mingw's clang
used as `clang-cl`, with the Windows SDK headers).

## 2. Extract the donor and the type file from your game

`GAME` is your game folder, the one with `game_scarlett_master.exe` and `levels.rpf`. vicerpf
reads the keys from that executable. Nothing is launched.

    vicerpf cat "$GAME/levels.rpf/levels/americas/props/commercial/am_shop_fixings.rpf/mint_skateboards_dsp_01a.zdr" > donor.body
    vicerpf cat "$GAME/levels.rpf/levels/americas/props/commercial/am_shop_fixings_metadata.rpf/am_shop_fixings" > am_shop_fixings.typ.body

`cat` writes binary data to standard output. In Windows PowerShell 5.1 the `>` redirect corrupts it (it
re-encodes the output as text), so run these two lines in cmd.exe, Git Bash or PowerShell 7.4 or later.
Check what you got:

| File | Bytes | SHA-1 (build 1.0.2.1) |
| --- | --- | --- |
| `donor.body` (a skateboard rack prop) | 86,672 | `dc62237f3b242072ad263a080fb156b944652303` |
| `am_shop_fixings.typ.body` | 589,824 | `8dcf294f011245a9363b6168ebd0c41602496328` |

Keep both outside the repository. Then point the converter at the donor:

    export ZDR_DONOR=/path/to/donor.body     # PowerShell: $env:ZDR_DONOR = "C:\path\to\donor.body"

(`--donor <file>` on each call works too.)

## 3. Make the gates, or convert your own GLB

    python3 make_gate.py gate_square.glb square
    python3 glb2zdr.py gate_square.glb --name fpv_gate_square --out fpv_gate_square.zdr --check

Do the same for `arch` and `cube`. The file name and `--name` must be the same, because the game
names the model after the file. `--check` prints `check: OK` and `identity: ...`; any other end is a
failure.

For your own model: `python3 glb2zdr.py model.glb --name my_model --out my_model.zdr --check`.
GLB is Y up and metres; the script turns it to the game's Z up. `--scale 10` makes it ten times bigger,
`--rotate x,y,z` turns it in degrees. Names can be up to 27 characters.

## 4. Build the type file

A new model name needs a record in a type file. `make_typ.py` copies the donor's record over spare
records of the stock file (shop posters) and gives them your names and bounds. The file keeps its
stock size. The gates use records 39, 40 and 41:

    python3 make_typ.py am_shop_fixings.typ.body am_shop_fixings.ztyp \
        39=fpv_gate_square=fpv_gate_square.zdr 40=fpv_gate_arch=fpv_gate_arch.zdr 41=fpv_gate_cube=fpv_gate_cube.zdr

Each record you use hides one shop poster while the pack is installed.

## 5. Optional: look at the result offline

With the patched vicerpf from step 1:

    vicerpf --exe "$GAME/game_scarlett_master.exe" convert fpv_gate_square.zdr -o out

This writes `out/fpv_gate_square.zdr.glb`, decoded by vicerpf's own reader. Open it in Blender.
It embeds the game's textures, so keep it to yourself like the `.zdr`.

## 6. Load and spawn it in the game

This needs [VISE](https://github.com/letilav0/VISE) (MIT), a script extender that runs on Larp.
Tested with the VISE 0.3.2 runner bundle; 0.4.0 is not tested.

1. Build the patched asset plugin: `tools/vise-vfs-early/build.sh`. Stock VISE registers new files
   too late for the game's type files, so a model under a new name would not exist.
2. Build the spawn plugin: `tools/vise-spawn/build.sh`.
3. Install the VISE runner bundle where its README says, then lay out the pack next to it:

       plugins/vise-vfs.asi                                  the patched one, replacing the bundle's
       plugins/zdr-spawn.asi
       plugins/zdr-spawn.txt                                 what to spawn, see below
       mods/stream/fpv_models/am_shop_fixings.ztyp
       mods/stream/fpv_models/addon/fpv_gate_square.zdr
       mods/stream/fpv_models/addon/fpv_gate_arch.zdr
       mods/stream/fpv_models/addon/fpv_gate_cube.zdr

   The folder name `addon` matters: the patched plugin registers the files in it early. Under Wine or
   Proton add `xinput1_4=n,b` to `WINEDLLOVERRIDES`, or Wine loads its own xinput instead of VISE.
4. Put this in `plugins/zdr-spawn.txt`:

       fpv_gate_square
       fpv_gate_arch
       fpv_gate_cube

5. Start the game and load your save.

## 7. What you should see

This is the expected result of the list above. The gates themselves were tested in the game with the
`at ... ground` placement from the examples; this default placement and the `done` line were tested
with other models. Once you are in the world, the three gates stand side by side 1.5 m in front of your character,
1.5 m apart and frozen: an orange square gate with a 1 m opening, a yellow arch, and a blue cube
frame with orange rings. They are lit and shaded like the props around them.

In VISE's log, `vise-vfs` writes `early stream hook thread done after ... ms, installed=1` and one
`registered add-on` line per `.zdr`. `zdr-spawn` writes `ZDRSPAWN` lines and ends with
`ZDRSPAWN done created=3/3`. `ZDRSPAWN FAIL` says why it failed. The examples in
`tools/vise-spawn/examples` show the other commands: place at a world point, teleport, collision probe.

## Known limits

- Colour comes only from the donor's texture. Each vertex colour is mapped to the nearest of ten flat
  patches of that texture (dark, red, teal, light teal, wood, orange, yellow, blue, lavender, white).
  GLB textures and UVs are ignored.
- Each model takes one spare record of the type file, so one shop poster per model is gone while the
  pack is installed.
- Collision is the donor's: a few skateboard-shaped slabs, not your model's shape. On the square
  gate a probe hit an invisible wall low across the opening, which also covers the bottom bar and the
  side posts at that height; the top bar has no collision.
- In one run, models far from the camera were drawn black. Two later runs showed them in colour at 11
  to 90 m, but each time a stock prop with the same texture was in view. Not explained yet.
- One mesh per model, no animation. Moving parts such as propellers have to be separate props that a
  plugin moves every tick.
- Game build 1.0.2.1 only. On any other build the spawn plugin stops with
  `ZDRSPAWN FAIL no 1.0.2.1 game image in the process`.
