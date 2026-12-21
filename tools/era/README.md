# itsFPV ERA 5-inch tuning builds

These two editable quads use the Freestyler 5-inch setup with a 225 mm compressed X, 5.1-inch tri-blades and a 6S 1100 mAh pack. The two IDs keep separate Betaflight configurations. Leave rates on **Keep current** to tune them independently.

| Aircraft | Preset | Frame and equipment | Ready to fly |
| --- | --- | ---: | ---: |
| Blue FPV cage | `itsfpv-era-5` | 264.2 g | 600 g |
| Red FPV cage, red TPU mount and Osmo Nano | `itsfpv-era-5-osmo` | 344.2 g | 680 g |

libfpv adds four 33.4 g motors, four 4.3 g props and a 185 g pack to each frame mass. The Nano and mount account for the full 80 g payload. Both keep Freestyler's inverse inertia, drag and FPV camera settings for the first tuning pass.

The motor profile uses the olive [itsFPV ITS 2306.5](https://itsfpv.de/en-de/products/its2306-5-1750kv-motor) from [the ERA build](https://www.youtube.com/watch?v=Jz9Yoh1-wyo). All four motors run at 1750 KV. The motor mass with leads and idle current of 0.95 A at 10 V follow [T-Hobby's specifications](https://www.t-hobby.com/products/tmotor-its-2306-5-powerful-freestyle-motor-1750kv). Effective circuit resistance, thermal constants and imbalance are Freestyler estimates.

## Trying the profiles

The Windows and [PengVIn](../../linux/README.md) downloads include the two presets and their motor profile. Open **Fly → Aircraft** while disarmed. Use **F4** on Windows or **Ctrl+4** on Linux.

Check the cage colours, the Nano mount and all four animated rotors in external view (**F1** or **Ctrl+1**). Try LOS, reflections and playback after switching to another quad. Check the separately saved rates after a restart.

## Rebuilding the models

The procedural models use original geometry. The [ERA photos](https://itsfpv.de/en-int/products/era) and [side view](https://cdn.shopify.com/s/files/1/0729/3521/1345/files/ERA_CG_marked.jpg?v=1718123097) informed the estimated 180 × 135 mm motor layout. The 20° cradle fits the camera-only dimensions from [DJI](https://www.dji.com/nano/specs). The visible glass is a material approximation.

Run these from the project root with Python 3.13.

```powershell
python -B tools/era/test_frame.py -v
python -B tools/era/test_nano.py -v
python -B tools/era/test_era.py -v
python -B tools/era/era.py --out loader/quad
```

Both frames share two counter-rotating prop meshes. Each complete fallback uses those same parts at rest. Follow the [quad cache instructions](../quad/README.md) after changing geometry. Keep all private assets and flight profiles out of packages.
