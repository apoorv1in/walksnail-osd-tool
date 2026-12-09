<p align="center">
<img width="256" height="176" src="https://user-images.githubusercontent.com/880421/224411816-c0cf1331-c856-42e9-a3d6-1c23b7da7886.png">
</p>
<h1 align="center">Walksnail OSD Tool</h1>

[![Latest release](https://img.shields.io/github/v/release/ksielick/walksnail-osd-tool?include_prereleases&label=latest%20release)](https://github.com/ksielick/walksnail-osd-tool/releases)
[![Latest build](https://img.shields.io/github/last-commit/ksielick/walksnail-osd-tool/master?label=latest%20build)](https://nightly.link/ksielick/walksnail-osd-tool/workflows/release.yaml/master/walksnail-osd-tool-all-platforms.zip)
[![Totally awesome](https://img.shields.io/badge/totally%20awesome-true-blue)](https://github.com/ksielick/walksnail-osd-tool)

Cross-platform tool for rendering the flight controller OSD and SRT data from the Walksnail Avatar, Ascent, and BetaFPV Artlynk HD FPV systems from goggle or VRX recording. Supports both standard `.osd` files and direct extraction from MP4 recordings with embedded OSD data (Artlynk). Extracted data is cached to `.osd` files for instant reloading.

![image](https://user-images.githubusercontent.com/880421/228286034-ffd7bf0d-4bb0-4774-9ee1-dd408bd97a88.png)


## Features
- Easy to use graphical user interface.
- Native installer for Windows, App bundle for MacOS.
- Hardware-accelerated encoding powered by ffmpeg.
- Choose between H.264 and H.265 codecs (more can be added later).
- View basic information about the video, OSD, SRT and font files.
- Preview OSD frames before rendering.
- Automatically center the OSD or position it manually.
- Render selected info from the SRT file.
- Selectable output video bitrate (more encoder settings will be added later).
- Upscale output video to 1440p or 2160p for higher quality when uploading to YouTube.
- Batch processing mode to automatically render all videos in a folder.
- Mask OSD items ([demo](https://imgur.com/u8xi2tX)).
- **fpvOS recordings:** reads the telemetry file fpvOS writes next to the video (OSD, link and battery readings, and the HUD the goggles recorded).
- **fpvOS HUD styles** (Canopy, Canopy + Warnings, Vector) with five colour themes, for fpvOS recordings and, built from the SRT readings, for Walksnail / p1 videos.
- **Dynamic HUD:** the HUD moves with the camera, from the recorded motion or estimated from the video, with an adjustable amount.
- **Warp lines:** speed streaks that show when you pick up speed or turn hard (see [Warp lines](#warp-lines)).
- **Show OSD** switch, to render only the HUD and the warp lines.

Anything else? Open a feature request [here](https://github.com/ksielick/walksnail-osd-tool/issues/new?assignees=&labels=enhancement&template=feature_request.yaml).

## Example

[![Example video rendered with the tool](https://img.youtube.com/vi/h8FCjtrh94U/hqdefault.jpg)](https://www.youtube.com/watch?v=h8FCjtrh94U)

[Watch the example on YouTube](https://www.youtube.com/watch?v=h8FCjtrh94U).

## What each system needs

The tool takes the recording from the goggles and, next to it, the files that carry the OSD and telemetry. Keep them in the same folder. The OSD and SRT are picked up automatically when you open the video, otherwise drop them on the window.

### fpvOS

fpvOS writes one telemetry file for each video. It holds the flight controller OSD, the battery, link and video readings, and the HUD the goggles drew.

```mermaid
flowchart LR
    V["<b>fpvOS_20261208_113153.mp4</b><br/>the recording"]
    T["<b>fpvOS_20261208_113153.mp4.telemetry.jsonl</b><br/>video name + .telemetry.jsonl"]
    V --> TOOL(["Walksnail OSD Tool"])
    T --> TOOL
    TOOL --> OUT["<b>..._with_osd.mp4</b>"]
    T -.-> O["OSD symbols<br/>(character grid)"]
    T -.-> R["Readings: battery, link,<br/>latency, temperatures, distance"]
    T -.-> H["HUD (hud_v1) and<br/>Dynamic HUD motion"]
    T -.-> A["Current draw / speed<br/>(for Warp lines)"]
```

| File | Needed | Notes |
|---|---|---|
| `<video>.mp4` | yes | The recording. |
| `<video>.mp4.telemetry.jsonl` | yes | Must be named exactly as the video plus `.telemetry.jsonl`. It replaces both the `.osd` and the `.srt` file. Telemetry that stops for more than 2.5 s is hidden, as in the goggles. |
| OSD symbol sheet (`.png`) | for the OSD | `_userfont/WS_BTFL_fpvOS_24/36/48/72.png` match the fpvOS symbols. Choose the one for your resolution under Font. Not needed when Show OSD is off. |

### Walksnail Avatar / Ascent / p1 (SRT and OSD)

```mermaid
flowchart LR
    V["<b>Video005.mp4</b><br/>the recording"]
    S["<b>Video005.srt</b><br/>telemetry per frame"]
    O["<b>Video005.osd</b><br/>flight controller OSD"]
    F["<b>font .png</b><br/>OSD symbol sheet"]
    V --> TOOL(["Walksnail OSD Tool"])
    S --> TOOL
    O --> TOOL
    F --> TOOL
    TOOL --> OUT["<b>..._with_osd.mp4</b>"]
    S -.-> R["Signal, channel, battery, bitrate,<br/>distance, temperatures"]
    S -.-> H["HUD built from the<br/>SRT readings"]
```

| File | Needed | Notes |
|---|---|---|
| `<video>.mp4` | yes | The recording. |
| `<video>.srt` | for the SRT readings and the HUD | Same name as the video. If there is none with that name, the one closest in time is used. |
| `<video>.osd` | for the flight controller OSD | Same name as the video, same fallback. Artlynk MP4s carry the OSD inside the video and need no `.osd`. |
| Font sheet (`.png`) | for the OSD | Chosen automatically from the firmware and resolution, or pick one yourself. |

Without an `.osd` file you can still render the SRT readings, the HUD and the warp lines. SRT files carry no current, speed or motion, so on these videos the warp lines follow the video (see below) and the Dynamic HUD uses **From video**.

## fpvOS HUD

Under **fpvOS HUD Options**:

- **HUD style:** Off, Canopy, Canopy + Warnings or Vector.
- **Colour theme:** Kestrel, Ember, Ice, Mono or Violet.
- **Canopy voltage:** per cell or pack. For SRT videos the cell count is guessed from the pack voltage.
- **Dynamic HUD:** Off, Recorded (what the goggles saved) or From video, plus a **Movement** slider (100% is fpvOS "Medium").
- **Show OSD** (under OSD Options) turns the flight controller OSD off so that only the HUD and warp lines remain.

fpvOS recordings use the HUD the goggles recorded. Other videos get one built from the SRT readings (battery, flight time, signal, channel, bitrate, distance, temperatures). It has no current, flight mode or armed state.

## Warp lines

Streaks that fly out from the middle of the picture. They are drawn behind the OSD and HUD and work with or without the HUD. **Warp lines > Show** turns them on. What they follow:

| Source | Behaviour |
|---|---|
| **Flight (video)** (default) | Measured from the picture while rendering: forward flight (the picture expanding) and turning. Only the part above the last few seconds counts, scaled to the strongest pick-up so far, so the lines stay faint while cruising and show when you accelerate or turn hard. Works on every video. |
| **Speed** | The speed the flight controller reported (fpvOS), if the recording has one, otherwise the current draw. |
| **Current draw** | The battery current scaled between idle and peak (fpvOS). Follows the throttle. |
| **Manual** | A fixed level. |

Tuning: **Warp starts at** (minimum threshold), **Warp coupling** (how strongly the lines react), **Warp turning** (how much turning counts next to forward flight), **Warp level** (the manual level) and **Warp strength** (brightness). The preview shows a still picture at the manual level, the measured flight only exists while rendering. Measuring from the video makes the render a little slower.

## Batch Processing
The tool supports an automatic batch processing mode. When enabled, the application will:
1. Load and render the currently selected video.
2. Once the render is complete, it will automatically look for the next `.mp4` file in the same folder.
3. Automatically load matching OSD/SRT files and start the next render.
   * **New in v0.5.2:** Support for Walksnail Firmware 2.0.5 OSD extraction. Automatic OSD data caching to `.osd` files. Expanded SRT debug telemetry (SSNR, GSNR, Gerr, Serr, etc.).
4. Skip files that have already been processed (ending in `_with_osd.mp4`).

This is ideal for processing entire flight sessions without manual intervention.

## Installation

### Windows
Download and run the installer from the [latest release](https://github.com/ksielick/walksnail-osd-tool/releases).

> [!NOTE]
> If Windows Defender blocks the installer, click **"More info"** and then **"Run anyway"**.

### MacOS
Download the app bundle for your processor architecture from the [latest release](https://github.com/ksielick/walksnail-osd-tool/releases) and drag it to your Applications folder.

> [!IMPORTANT]
> If the app is marked as "damaged" or from an "unverified developer", please see the [Troubleshooting Guide](TROUBLESHOOTING.md).

### Linux
The project builds on Ubuntu in CI but I don't know enough about packaging for Linux to make release binaries. For now you need to build from source.

### Building from source
1. Install the [Rust toolchain](https://www.rust-lang.org/tools/install).
2. Run `cargo install --git https://github.com/ksielick/walksnail-osd-tool.git`. The executable will be installed in `$HOME/.cargo/bin/` and added to your path.
3. Make `ffmpeg` and `ffprobe` available — see [Installing ffmpeg](#installing-ffmpeg) below.
4. Run the app with `walksnail-osd-tool`.

#### Installing ffmpeg

The app shells out to `ffmpeg` and `ffprobe` at runtime. Released `.app` bundles and the Windows installer ship both binaries. When you run from source (`cargo run` or the binary built by `cargo install`), you need to provide them yourself — either on your `PATH`, or placed next to the executable.

**macOS** — install via [Homebrew](https://brew.sh):

```sh
brew install ffmpeg
```

This puts `ffmpeg` and `ffprobe` on your `PATH`. Confirm with `which ffmpeg ffprobe`.

Alternatively, the repo ships prebuilt binaries under `ext/ffmpeg/macos-arm/` and `ext/ffmpeg/macos-intel/`. Unzip the two archives matching your CPU and either move them to a directory on your `PATH` or put them next to the `walksnail-osd-tool` executable. On first run macOS will quarantine them — clear with `xattr -d com.apple.quarantine /path/to/ffmpeg /path/to/ffprobe`.

**Linux** — install via your package manager, e.g. on Debian/Ubuntu:

```sh
sudo apt install ffmpeg
```

This installs both `ffmpeg` and `ffprobe`. Other distros: `dnf install ffmpeg` (Fedora), `pacman -S ffmpeg` (Arch).

**Windows** — install via [Chocolatey](https://chocolatey.org/):

```powershell
choco install ffmpeg
```

Or [winget](https://learn.microsoft.com/en-us/windows/package-manager/winget/):

```powershell
winget install Gyan.FFmpeg
```

Either route puts both binaries on your `PATH`. Restart your terminal afterwards so the new `PATH` takes effect.

To verify the app can find them, the startup log line `ffmpeg_available ... return: true` appears in the terminal you launched the app from. If you still see the "ffmpeg and/or ffprobe could not be found" popup, run `which ffmpeg ffprobe` (macOS/Linux) or `where ffmpeg ffprobe` (Windows) — both must resolve before launching the app.

### Similar projects
- [kirek007/ws-osd-py](https://github.com/kirek007/ws-osd-py): Python-based tool with GUI and CLI. No longer maintained in favor of this project but has a few features that this project currently lacks. Depending on your OS it can require some manual setup due to Python dependencies.
- [shellixyz/hd_fpv_video_tool](https://github.com/shellixyz/hd_fpv_video_tool): Rust-based CLI tool with support for with Walksnail and DJI. Mainly targets Linux and can be difficult to build from source on Windows and MacOS. Has some cool features like live playback of the DVR with OSD without rendering.
- https://gist.github.com/henkwiedig/f52444800a6f2323e6de7e69031772fb: Used this script to extract OSD data 

## Credits and licence

This is a fork of [ksielick/walksnail-osd-tool](https://github.com/ksielick/walksnail-osd-tool), which carries on the original work by Alexander Kiselyov and contributors. It adds fpvOS support, the fpvOS HUD, the warp lines and the p1 / SRT HUD.

- The fpvOS telemetry format, the HUD layouts (Canopy and Vector), the colour themes and the OSD symbols follow [kestrel-gnd](https://github.com/ksielick/kestrel-gnd) and fpvOS (GPL-3.0), which this tool reads recordings from.
- The HUD text uses the [Chakra Petch](https://github.com/m4rc1e/Chakra-Petch) font by the Chakra Petch Project Authors, under the SIL Open Font License 1.1. The licence text is in [`resources/fonts/ChakraPetch-OFL.txt`](resources/fonts/ChakraPetch-OFL.txt).
- Rendering and encoding are done by [ffmpeg](https://ffmpeg.org), which is licensed under the GPL / LGPL. The Windows installer includes the [gyan.dev "essentials" 6.0 build](https://www.gyan.dev/ffmpeg/builds/) (GPL v3, source at https://ffmpeg.org/download.html).

This program is free software, licensed under the **GNU General Public License v3.0** (see [LICENSE.md](LICENSE.md)). You may use, change and share it under those terms, and the changed versions must stay under the same licence with the source available. Changes made in this fork are listed in [CHANGELOG.md](CHANGELOG.md) and the commit history.

## Disclaimer
This project is not affiliated with Walksnail/Caddx.
