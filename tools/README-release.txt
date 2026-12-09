LarpFPV v{VERSION} - FPV drone mod for Larp 1.2.2 to 1.3.0

INSTALL (close the game first; nothing in the game folder is changed)
Any of these works:
  A. Copy the "Larp" folder from this zip into the folder that holds your Larp folder
     (the one with series-x.cmd in it) and say yes to merging folders.
  B. Copy the "mods" folder from this zip's Larp folder into your Larp folder.
  C. If you already have a Larp\mods folder with other mods, copy LarpFPV.dll and the
     LarpFPV folder (keep everything inside it) into it. Your other mods stay as they are.

You should end up with:
  Larp\mods\LarpFPV.dll
  Larp\mods\LarpFPV\fpvhost.dll
  Larp\mods\LarpFPV\libfpv.dll
  Larp\mods\LarpFPV\mods\larp_fpv.dll
  Larp\mods\LarpFPV\mods\larp_fpv.toml   (settings for how people react to the drone, and the game's sound)

Then start the game with Larp as usual.

CONTROLS
  F2  tap: start flying; while flying, park the drone where it is (tap again to fly on)
      hold: a fresh drone in front of your character
  F3  flip the drone upright (can also go on a radio switch: F4 > Radio > Set up game controls)
  F1  while flying: watch the drone from outside (the game's camera); F1 again for the
      drone's camera
  F4  settings window: radio and controller setup, the quad, rates, OSD layout, Betaflight CLI
      and more (use the mouse; F4 or Esc closes it). LarpFPV's own settings (video look, OSD
      style, rate presets...) are buttons in its Fly tab.
  Radio: an EdgeTX radio plugged in by USB (joystick mode). Set it up in F4 > Radio.
  F5 to F10 are Larp's own keys; the mod leaves them alone.

  Gamepad (Xbox / PlayStation, no setup):
    Left stick      throttle (up from the centre) and yaw
    Right stick     pitch and roll
    A / Cross       arm / disarm
    X / Square      flight mode: Angle (self-levelling, default) / Acro
    B / Circle      flip the drone upright
    Y / Triangle    turtle mode on / off

  While flying, your controller, mouse and keyboard fly only the drone. Start or Esc pauses
  the game as usual: the drone pauses too and the controls go back to the game's menu.

PROPS IN VIEW
  The camera shows the drone's own props, spinning at each motor's speed. On by default;
  F4 > Fly > Props in view switches it. If you turned props off in an earlier version, that
  choice is kept: turn them back on there.

OUTSIDE VIEW
  While flying, F1 shows the game's own camera, and the game's drone prop flies where your
  drone is, so you can watch it from outside. F1 again goes back to the drone's camera. If you
  make F1 the settings window's key in F4, F1 opens that window instead. To fly without the
  prop, set drone_model=0 under [settings] in Larp\mods\LarpFPV\larpfpv.ini.

GAME SOUND WHILE FLYING
  The game's own sound (traffic, people, music) is heard from the drone's camera. To hear it
  from where your character stands instead, set hear_game_from_character = true in
  Larp\mods\LarpFPV\mods\larp_fpv.toml and restart the game.

PEOPLE
  People turn to look at the drone, step away when it buzzes past, and get hurt when it hits
  them: a whoop barely scratches them, a 5" at full speed takes most of their health. Only
  drones of 250 g and up can knock someone over (not reliable yet). Every hit is logged in
  Larp\mods\LarpFPV\zrox.log; the numbers are in larp_fpv.toml (restart the game after a change).

UNINSTALL
  Delete Larp\mods\LarpFPV.dll and the Larp\mods\LarpFPV folder.

Settings and logs are kept in Larp\mods\LarpFPV. Your radio setup and Betaflight tune are
shared with other libfpv games in %APPDATA%\libfpv.

LICENSE
  GPL-3.0 (uses libfpv, Betaflight and the Z-ROX SDK). See the licenses folder.
