# PengVIn Vulkan receiver

From the project root, build with a C11 compiler, Vulkan headers and loader, glslang with HLSL support and the PengVIn SDK. On Debian the additional Vulkan packages are `libvulkan-dev` and `glslang-tools`. The headless test also needs a Vulkan driver. Mesa's `mesa-vulkan-drivers` supplies a CPU implementation.

```sh
sh tools/linux/analog.sh build/video ../PengVIn/crates/pengvin-mod/include --test
```

The script embeds three SPIR-V compute shaders in `libanalog.so`. Only that library belongs beside the Linux host in the mod directory. Omit `--test` to build without creating a Vulkan device. Use `CC` or `GLSLANG` to select another compiler.

## When it runs

The host loads `analog_start_v2` and publishes the same `AnalogFeed` snapshots as on Windows. The Rust mod registers `analog_frame_v1` through PengVIn's `World::register_pre_upscale`. The receiver needs an **external upscaler** that invokes this callback. With no callback, the host's existing signal fallback stays available.

| `analog_gpu` | Behavior |
| --- | --- |
| 0 | Disable the receiver |
| 1 | Log the first pre-upscale callback without drawing |
| 2 or absent | Filter fresh analog FPV frames |

Digital, F1, parking, pause and the F4 menu stop the feed. A snapshot expires after 150 ms. The host can fall back to overlay breakup after 250 ms without recorded GPU work. The log lines `PengVIn pre-upscale observed` and `Vulkan recorded=1` distinguish the callback from an active recording.

The receiver runs on the linear HDR scene before temporal reconstruction and any later HUD composition. It shares the sensor, receiver and display functions in [analog.hlsl](../analog.hlsl), including the PAL/NTSC raster, aspect ratio, line displacement, chroma, range loss and field noise. A square-root transfer curve with a soft shoulder maps HDR values into the filter's range and back. The Windows path filters the final display image. On Linux later overlays can stay clean and an upscaler can smooth interference.

## GPU contract

[PengVIn's external upscaler](https://git.gtahub.st/joshdude/PengVIn/src/branch/main/crates/pengvin-gpu/src/external.rs) accepts linear RGBA16F, R11G11B10 or RGB9E5 input. [Native images](https://git.gtahub.st/joshdude/PengVIn/src/branch/main/crates/pengvin-vk/src/vk/image.rs) support both transfer directions. The callback runs on an open command buffer outside rendering, in `VK_IMAGE_LAYOUT_GENERAL`. Recheck these assumptions when changing SDK versions.

ABI 1.4 provides no format field. The receiver saves the full color image to a private buffer, clears the image to white and copies one encoded pixel into a GPU uniform. This identifies all three formats without guessing from the scene, reading pixels on the CPU or creating a view of the host image. The final copy restores the filtered bytes. An unrecognized encoding leaves the saved bytes unchanged. Only the input color image is modified. All allocations finish before recording starts.

Four lazily allocated slots each hold the original image, two 720 × 576 fields and uniforms. Each slot has an event after its last GPU access. A busy renderer skips a frame without waiting on a queue. Inactive callbacks release completed resources after two seconds. The callback never submits commands, retains the borrowed image or calls through the device after shutdown.

## Checking changes

The test runs against the built shared library. It covers the three HDR formats, PAL and NTSC, odd dimensions, pillarboxing, HDR highlights, alpha, luma and chroma transitions, packed-line shift, snow, partial loss, recovery, stale and absent feeds, busy slots and an unrecognized 32-bit format. Set `ANALOG_QUICK=1` for only the baseline, bypass and format checks on slow software drivers.

In a flight test, compare a stationary sign in analog and digital with F4 closed. Check the first recorded-frame log, 4:3 bars, 16:9, close and distant reception, F1, parking and pause. Verify that digital resumes cleanly. Record the PengVIn version, external upscaler and HDR settings when comparing results.
