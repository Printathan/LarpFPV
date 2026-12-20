# Pilot gear

The transmitter and headset are original procedural models. The generators share
the whoop geometry and mesh encoder. They need no game files or downloaded art.
The two native props use the same private per-user cache as the quad models.

From the project root, run both generators with Python 3.13 to rebuild the
checked-in meshes before building the loader.

```powershell
python -B tools/pilot/boxer.py --out loader/quad
python -B tools/pilot/visor.py --out loader/quad
```

Both pilots use the same 235 × 178 × 77 mm transmitter. The stick centres
are 100 mm apart and the grip pivots are 166 mm apart. Keep the contact
points in `boxer.py` and `mod/src/boxer/` in sync. For changes to either
mesh, update its layout ID, drawable and type pack hashes, then use a new
private cache directory in the mod. Keep cache files out of Git and packages.

With `boxer_wrist_fit = 1`, the default hold waits for both hands to settle.
It measures the distance from the thumbs to the curled fingers, then fits
each hand to the radio within 32 mm of its original position. For a shallow
grip it lowers the hands by up to 9 mm for Jason or 6 mm for Lucia.
Jason rests against the rubber grips. Lucia holds the rounded sides of
the case slightly higher, with the radio tilted to clear the switches.
The fit can lower a hand up to another 3 mm to tuck the index finger
behind the switches if the thumb has room. Lucia's estimated thumb pads
must stay within 5 mm of the stick tops vertically during this adjustment.
Only the thumbs need to stay on top. The game controls finger curl.

The hand targets stay fixed relative to the Boxer for the entire hold.
If the reach fades for 350 ms the mod shortens the blend until both hands
respond again. Invalid joint readings immediately suspend the requests.
After 250 ms of consecutive invalid readings the mod falls back to the
unassisted pose. Set `boxer_wrist_fit = 0` to skip arm targets entirely.

For a visual check, enable **Fly → Pilot gear**, take off on foot, and view the
pilot from above, the side and directly below. Check thumbs on the caps,
palms outside the cheeks and fingers wrapping underneath both grips without
entering the battery cover. Check again after two minutes, after flying
away and back, parking, a fresh spawn and a pilot switch. The Boxer lines
in `zrox.log` include the observed widths, heel depths, recovery events and
one settled sample in radio coordinates, including the thumb joints and
estimated pads. Negative heel Z is below the
centre of the radio. Negative estimated clearance means the sampled
finger pad may intersect the underside. Confirm visually.
