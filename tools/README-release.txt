LarpFPV v{VERSION} - Flight replay and smoother vehicle chases for Vodka and Larp

WHAT'S NEW
This release includes libfpv 1.8.0. Matching a moving car's speed should
look smoother. The 5-inch model can briefly disappear from reflections to
keep it clear of the camera during fast turns and rebounds.

RECORD AND REPLAY
F4 > Replay > Record flights is on by default. Land and disarm after flying.
With a quad active, select a recent or kept flight and press Play.
Press F2 first if you need to start or resume a quad.

Choose Goggles (DVR) or Free camera. Close the menu to move the free camera.
You can pause, seek or change speed. Press Stop to return to the live quad.
The world keeps moving. The recorded route stays the same, even if a car
or pedestrian moves into it.

Find .fpvrec flights and .bbl logs under recordings\larp-fpv in your libfpv
profile. Open .bbl files in Betaflight Blackbox Explorer. Recent flights
share a 200 MB limit by default. Use Keep to save a flight outside that limit.

QUADS AND VIEWS
Choose Freestyler 5", 270 Supra, PropEater, Air65 II Freestyle or Meteor75 Pro
in F4 for a game-rendered quad with animated props. Hold F1 to track it
from the pilot's viewpoint.
Release to keep tracking and tap F1 to return to FPV.

Land and disarm before switching between Air65 II and Meteor75 Pro in F4.
Both should stay on the same surface when you switch back and forth.

FPV reflections are on by default for these quads where the glass supports
them. To turn them off, set fpv_reflections = false in
mods\LarpFPV\mods\larp_fpv.toml and restart the game.
The inspection camera starts off. To use it, leave reflections on, set
fpv_reflection_test = true in the same file and restart. Hold Ctrl and tap
F1 in FPV to inspect the model. Tap F1 to return.

Choose Video > Analog in F4 for the DVR picture. Analog signal loss controls
breakup separately. F1 and Digital bypass the receiver.

If you have graphics trouble, close the game and set analog_gpu=0 under
[settings] in mods\LarpFPV\larpfpv.ini. Restart the game. Set it to 2
to restore the default. Keep analog.dll and fpvhost.dll from the same ZIP.

VODKA OR LARP? Vodka is recommended: it runs the game at a higher frame rate, and on Larp the
drone camera can stutter when the frame rate drops. LarpFPV is now tested mainly on Vodka;
Larp still works but gets less thorough testing.

INSTALL (close the game first; nothing in the game folder is changed)
On Larp, any of these works:
  A. Copy the "Larp" folder from this zip into the folder that holds your Larp folder
     (the one with series-x.cmd in it) and say yes to merging folders.
  B. Copy the "mods" folder from this zip's Larp folder into your Larp folder.
  C. If you already have a Larp\mods folder with other mods, copy LarpFPV.dll and the
     LarpFPV folder (keep everything inside it) into it. Your other mods stay as they are.

On Vodka: copy LarpFPV.dll and the LarpFPV folder from this zip's Larp\mods folder into the
"mods" folder beside vodka.exe (make that folder if it isn't there). The files are the same for
both. Where this file says Larp\mods, read Vodka's mods folder.

Updating from an earlier version: replace all the old files. Your settings in larpfpv.ini,
your spots (spots.txt) and your radio setup (%APPDATA%\libfpv) are kept. larp_fpv.toml is
replaced with the new one: if you changed it, copy your changes over again.

You should end up with:
  Larp\mods\LarpFPV.dll
  Larp\mods\LarpFPV\analog.dll
  Larp\mods\LarpFPV\fpvhost.dll
  Larp\mods\LarpFPV\libfpv.dll
  Larp\mods\LarpFPV\mods\larp_fpv.dll
  Larp\mods\LarpFPV\mods\larp_fpv.toml   (settings for how people react to the drone, and the game's sound)

Then start the game with Larp or Vodka as usual.

CONTROLS
  F2  tap: start flying; while flying, park the drone: it disarms and comes to rest (tap again
      to fly on from there; F3 flips it upright if it lies upside down)
      hold: a fresh drone on solid ground in front of your character. If the ground hasn't
      loaded yet, wait a moment and try again.
  F3  flip the drone upright (can also go on a radio switch: F4 > Radio > Set up game controls)
      hold, when no drone is flying: save an FPV spot on the map (see FPV SPOTS)
  F1  while flying: watch the drone from outside (the game's camera); F1 again for the
      drone's camera
  F4  settings window: radio and controller setup, the quad, rates, OSD layout, Betaflight CLI
      and more (use the mouse; F4 or Esc closes it). LarpFPV's own settings (video look, OSD
      style, rate presets...) are buttons in its Fly tab.
      To change the key, set overlay_key=F11 under [settings] in larpfpv.ini and restart.
      Use local_profile=1 for a separate libfpv profile in mods\LarpFPV\data.
  Rates
      Copy rate lines from a Betaflight CLI diff and use Paste Betaflight CLI rates in Fly.
      Close the Configurator CLI first. This version supports rate profiles 0 through 3.
      A successful paste selects Custom (CLI) and saves custom_rates.txt. Custom applies
      those values to each quad you switch to, replacing its saved rates. Select Keep current
      before switching to preserve individual tunes. Built-in presets affect one quad only.
  Radio: an EdgeTX radio plugged in by USB (joystick mode). Set it up in F4 > Radio.
         A 3-position switch can be one channel with three positions: in the Radio setup, leave
         the switch at its low end for the rest step and flip it high for the Angle step (so the
         middle lands at the centre). Then set "analog" to true (add the key if it is missing) in
         that switch's channel in %APPDATA%\libfpv\radio_mappings.json (game closed; the 5th
         channel is AUX1) and give the middle a mode in F4 > Import & CLI,
         e.g. "aux 6 2 1 1300 1700 0 0" then "save" for Horizon on AUX2's middle.
         Larp\mods\LarpFPV\fpvhost.log shows each device found and the switches while flying.
         Radio only: once a radio has been connected, only the radio flies the drone and the
         gamepad stays your character's (see RADIO AND GAMEPAD).
  F5 to F10 are Larp's and Vodka's own keys; the mod leaves them alone.

  Gamepad (Xbox / PlayStation, no setup):
    Left stick      throttle (up from the centre) and yaw
    Right stick     pitch and roll
    A / Cross       arm / disarm
    X / Square      flight mode: Angle (self-levelling, default) / Acro
    B / Circle      flip the drone upright
    Y / Triangle    turtle mode on / off

  While flying, your controller, mouse and keyboard fly only the drone. Start or Esc pauses
  the game as usual: the drone pauses too and the controls go back to the game's menu.

RADIO AND GAMEPAD
  Play with the gamepad, fly with the radio. F4 > Fly > "Gamepad while flying" is
  "Ignored (radio only)" by default: once a radio has been connected since the game started,
  the drone listens only to the radio, and the gamepad's sticks and buttons do nothing to it.
  If the radio drops out mid-flight, the drone failsafes and the gamepad does not take over.
  With no radio connected, the gamepad flies as before. Pick "Flies if no radio is set up"
  (or radio_only_flying=0 under [settings] in Larp\mods\LarpFPV\larpfpv.ini) for the old
  behaviour.

FPV SPOTS
  Good places to fly, as named markers on the game's map with the drone race icon. They show
  once your save has discovered at least one Top Fun Drones location. Hold F3
  (when no drone is flying) to save a spot where your character stands, or, on the pause
  map, at your map waypoint. Hold F3 within 25 m of a spot to remove it. Spots are kept in
  Larp\mods\LarpFPV\spots.txt, one per line (x y z name); edits there show within a few
  seconds. The spots aren't listed in the map legend; pick Drone Races there to hide most
  other markers and see your spots easily. spots = false in larp_fpv.toml hides them.

WIND
  Wind simulation starts off on new installs and upgrades from v0.11.0 or
  earlier. Use F4 > Fly > Wind to enable it or adjust its strength. The switch is saved
  in this installation's larpfpv.ini. Wind noise volume only changes sound.

PROPS IN VIEW
  The camera shows the drone's own props, spinning at each motor's speed. On by default;
  F4 > Fly > Props in view switches it. If you turned props off in an earlier version, that
  choice is kept: turn them back on there.

DRONES
  F4 > Drone picks the quad. Next to libfpv's own presets there is a Meteor 75 Pro
  (Chonky AF Edition): BetaFPV's 75 mm 1S whoop with its stock tune, and at about 49 g ready
  to fly an unusually heavy one.

PHYSICS
  F4 > Fly > Physics: Classic (as before, the default) or V3, optionally with extra gravity
  (x1.3, x1.5, x1.7) so the drone falls faster. V3's ground and ceiling effect only work on
  quads whose preset file sets them. A change applies from the next take-off (hold F2 for a
  fresh drone). The battery never runs out unless you set
  battery_drain=1 under [settings] in Larp\mods\LarpFPV\larpfpv.ini (it sticks across
  restarts). The "Battery drains" checkbox in libfpv's Drone tab lasts only until the next
  start or the next change of the Physics option.

WAR MODE
  F4 > Fly > War mode (war_mode=1 in larpfpv.ini), off by default: you fly a heavier 7" war
  drone with a trigger on its nose. It explodes when anything touches the front, or when it
  hits a vehicle or a person; animals don't set it off and are kept safe from the blast. A
  camera shows the blast for 3 seconds, then you're back with your character; F2 takes off a
  new drone. Turning it off gives you your own quad back.

PILOT GEAR
  Enable F4 > Fly > Pilot gear before taking off or resuming a flight.
  Jason and Lucia wear FPV goggles and hold a Boxer-style radio with both hands.
  Parking removes the gear. This option starts off.

NPC REACTIONS
  F4 > Fly > NPC reactions works during flight. It starts on and remembers your choice.
  With it off, pedestrians stop reacting to your drone and take no impact damage
  from the mod. The drone still collides with them. Only unducted quads in the
  five-inch class or larger can make pedestrians run when reactions are on.

OUTSIDE VIEW
  Hold F1 for 0.6 seconds to track a 5" quad, Air65 II Freestyle or Meteor75 Pro
  from the pilot's viewpoint.
  Release F1 to stay there. Tap F1 to return to FPV. Other quads keep tap F1.
  The Air65 II Freestyle and Meteor75 Pro each have a ducted model with animated props.
  On first launch the loader reads the local 1.0.2.1 installation to build a model
  cache under %LOCALAPPDATA%\Printathan\QuadCache. Keep these files private.
  The game and translator stay unchanged. Close the game before clearing the cache.

  While flying, tap F1 for the game's own camera. The outside model flies where your
  drone is, so you can watch it from outside. F1 again goes back to the drone's camera. If you
  make F1 the settings window's key in F4, F1 opens that window instead. To fly without the
  prop, set drone_model=0 under [settings] in Larp\mods\LarpFPV\larpfpv.ini.

SOUND
  F4 > Camera & sound > "Hear the drone from":
  - The drone: the motors and the game (traffic, people, music) heard from the drone.
  - The pilot: the motors and the game heard from where your character stands.
  - Nowhere: drone sound off: no drone sound, only the game around your character.
  - Auto: from the drone on the drone's camera, from the pilot on the outside view (F1).

PEOPLE
  People may look at any quad or walk out of its way. Only unducted quads in the 5" class
  or larger can make them run. A fast pass, repeated buzzing, a collision that hurts someone
  or seeing someone get hurt can trigger a run. Story and mission characters are left alone.

  A whoop barely scratches people. Only drones of 250 g and up can knock someone over.
  Hits are logged in Larp\mods\LarpFPV\zrox.log. To adjust reactions, edit larp_fpv.toml
  and restart the game.

  F4 > Fly > People extras adds to NPC reactions. It starts off and does nothing while NPC
  reactions are off. Some people cower or put their hands up instead of stepping away, and some
  film a slow drone instead of looking at it. Each person always reacts the same way. With
  "On, police", three people hit, made to step away, cowering, with their hands up, startled or run
  off within a minute bring wanted level 1. An invisible stand-in follows the drone so the game's
  own AI can target it: police, criminals and civilians dislike it, or hate it with "On, police".
  Their shots can hit the drone and shove it. Four hits within 20 s cut the motors until a
  fresh drone: hold F2, or Respawn in F4 when the drone is more than 5 m from its launch point.
  In larp_fpv.toml, people_cower_hands_up = false and people_film = false turn those off,
  people_standin = false turns the stand-in off, people_shots = false stops the shoves, and
  people_shot_down_hits sets the hits that cut the motors (0: never; needs people_shots).

  F4 > Fly > People: game reactions adds to NPC reactions. It starts off and does nothing
  while NPC reactions are off. People react with the game's own reactions: they look at the
  drone curiously, startle at a fast pass (panic at a 5" or larger) and get angry once back on
  their feet after a knock-over. People extras come first where both apply. The stand-in also
  serves game reactions. In larp_fpv.toml, people_react_task = false turns the reactions off.
  Three keys there are experimental: people_speech = true makes people who startle, get angry
  or are bumped say something (the game takes the lines, but none was heard in testing),
  people_flinch = true makes people the drone misses by a hair flinch (the game takes it, but
  no change was measured in testing), and people_trip_fall = true makes a knock-over the game's
  trip fall instead of a limp fall (in the one test the person fell through the ground).

MOVING VEHICLES AND PEOPLE
  On by default: cars and people that move knock the drone away when they run into it, and a
  drone that lands on a car or bus rides along and turns with it. To turn it off, close the
  game and set moving_surfaces=0 under [settings] in Larp\mods\LarpFPV\larpfpv.ini.
  Larp\mods\LarpFPV\fpvhost.log says at the start whether it is on; send that file if
  riding goes wrong.

UNINSTALL
  Delete Larp\mods\LarpFPV.dll and the Larp\mods\LarpFPV folder.
  With the game closed, you can also delete %LOCALAPPDATA%\Printathan\QuadCache\1021-boxer-v3.

Settings and logs are kept in Larp\mods\LarpFPV. Your radio setup and Betaflight tune are
shared with other libfpv games in %APPDATA%\libfpv.

LICENSE
  GPL-3.0 (uses libfpv, Betaflight and the Z-ROX SDK). See the licenses folder.
