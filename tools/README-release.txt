LarpFPV v{VERSION} - FPV drone mod for Larp 1.2.2 to 1.2.4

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

Then start the game with Larp as usual.

CONTROLS
  F2  tap: start flying; while flying, park the drone where it is (tap again to fly on)
      hold: a fresh drone in front of your character
  F3  flip the drone upright (can also go on a radio switch: F4 > Radio > Set up game controls)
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

UNINSTALL
  Delete Larp\mods\LarpFPV.dll and the Larp\mods\LarpFPV folder.

Settings and logs are kept in Larp\mods\LarpFPV. Your radio setup and Betaflight tune are
shared with other libfpv games in %APPDATA%\libfpv.

LICENSE
  GPL-3.0 (uses libfpv, Betaflight and the Z-ROX SDK). See the licenses folder.
