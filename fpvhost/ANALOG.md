# LarpFPV analog receiver

Build the normal fpvhost.dll and also run the following from the project root.

```powershell
. .\tools\env.ps1
.\fpvhost\build-analog.ps1 -Test
```

Only fpvhost.dll and analog.dll from that build folder belong alongside libfpv.dll in mods/LarpFPV. The release ZIP includes both. No changes to the game folder, global settings, DXGI runtime files, loader or FpvBridge are required.

Under [settings] in larpfpv.ini, choose analog_gpu before starting the game.

| Value | Behavior |
| --- | --- |
| 0 | Skip loading analog.dll |
| 1 | Discover the DXGI output and report presentation without drawing |
| 2 or absent | Apply the receiver during analog FPV |

F4 Video Digital bypasses the filter. Closing F4 resumes the selected mode. F1, parking and pause also bypass it. Set analog_gpu=0 and restart to remove all presentation callbacks. Never unload either DLL while running.

## Signal loss

Use the matching pair of DLLs (analog_start_v2). F4 Analog signal loss On (signal_loss_off=0) sends libfpv's packed field to the GPU. A pair of output raster rows shares one signal line. The receiver applies line displacement, vertical roll, grain, impulse noise, color decoder errors and snow to the combined camera and OSD. Each upload buffer shares its frame slot's fence. The legacy overlay handles breakup when GPU submissions stop for 250 ms or the module is unavailable. Off bypasses breakup while retaining the base DVR filter.

Check fpvhost.log for "link=local" when videoNoise is disabled in the shared profile, "link=native+range" when packed lines are available, or "link=off" for F4 Off. Local mode starts with neutral lines. Both active modes use the greater of the distance curve (onset at 25 m from the pilot, 15% at 100 m, 37.6% at 300 m and full loss at 690 m, using spawn as fallback) and libfpv's aggregate video noise above a small dead zone. This visual tuning affects neither the controls nor the shared profile. The GPU test includes partial loss, full snow and recovery with zero input lines.

## Where the receiver sits

The translator owns the Xbox surfaces and submits Windows D3D12 work. The optional module observes native DXGI factory and presentation methods within this process, using shared COM dispatch slots. It accepts a direct command queue from CreateSwapChainForHwnd, associates it with the matching game window swap chain, and gets the current buffer at Present. It does not search game memory or change proxy code. A proxy may hide the native chain, supply a different window or perform additional processing after this point. Testing the native chain alone cannot establish compatibility with Streamline.

A private full-resolution copy feeds a 720 by 480 or 576 color texture. The receiver filters intensity and color separately before linear reconstruction. This first version uses progressive frames and approximates signal filtering in display code values. It does not emulate interlaced time sampling, calibrate PQ luminance, or simulate a second RF link. The aspect ratio follows F4. The shader sees everything composited into that buffer, potentially including overlays.

The render thread uses its own command lists and four fence-tracked slots. If all slots are occupied, it skips the frame. Private scratch textures are shared in submission order on the same queue. No source buffer is retained across Present calls. The first analog frame and resolution changes may incur pipeline creation costs.

## Verification

The hidden-window test checks 8-bit and 10-bit chains, NTSC and PAL dimensions, pillarboxing, luma transitions, wider color bleed, multiple frames, bypass and ResizeBuffers. It reads synthetic test pixels only. The flight path has no GPU readback.

Check fpvhost.log for the following milestones in order of first use (flight activation and output creation may occur in either order).

- watching for translator output
- DXGI window and native output registered
- native Present observed
- FPV active
- receiver ready with the source format and SD raster
- submitted=1, then every 600 submissions with busy skips and signal bandwidths

A missing milestone narrows down the unsupported stage. A submission is not proof the final image reached the monitor. Compare stationary high contrast signs in analog and digital, close F4 before comparing, and check F1 and parking. Use the same Vodka settings including HDR and frame generation for the first run.
