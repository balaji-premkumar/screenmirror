# ScreenMirror 📱💻

[![CI - Desktop](https://github.com/balaji-premkumar/screenmirror/actions/workflows/desktop.yml/badge.svg)](https://github.com/balaji-premkumar/screenmirror/actions/workflows/desktop.yml)
[![CI - Mobile](https://github.com/balaji-premkumar/screenmirror/actions/workflows/mobile.yml/badge.svg)](https://github.com/balaji-premkumar/screenmirror/actions/workflows/mobile.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

**ScreenMirror** streams your Android device's screen and system audio to a desktop (Linux/Windows/macOS) over a plain USB cable, with low latency and no network involved.

It uses the **Android Open Accessory (AOA) protocol** rather than ADB. That means **no Developer Options, no USB debugging, and no `adb` authorization prompt** — plug the cable in, tap the accessory dialog on the phone, and the stream starts. This is the main thing that distinguishes it from ADB-based tools.

**[Install](#-install)** · **[Use it](#-usage)** · **[Build from source](#%EF%B8%8F-build-from-source)** · **[Contribute](#-contributing)**

> **Status: pre-release.** The pipeline works and is covered by tests, but it has not been validated on a wide range of hardware. Expect rough edges, and please [open an issue](https://github.com/balaji-premkumar/screenmirror/issues/new/choose) when you hit one.

---

## 📱 What works with what

| | Windows 10/11 | macOS 12+ (Apple silicon and Intel) | Linux (x64) |
| :--- | :---: | :---: | :---: |
| **Android phone** | ✅ | ✅ | ✅ |
| **iPhone** | Not yet | Not yet | Not yet |

**On a Mac, ScreenMirror supports Android phones only.** The Mac packages are built and started automatically for every release, but have had little testing with real phones, so reports are welcome.

**iPhone support is in development.** It will be released once it has been built and tested; until then there is no iPhone app to install.

---

## ✨ Features

- **🔗 No ADB, no developer mode** — pure USB-AOA. USB permissions are configured on first launch (udev on Linux, WinUSB on Windows, nothing on macOS). On Windows, plug the phone in first: the one-time setup binds the driver to your phone's own USB mode as well as to the accessory mode it switches into.
- **🚀 Hardware-accelerated decode** — FFmpeg with VAAPI/NVDEC (Linux), D3D11VA/DXVA2 (Windows), VideoToolbox (macOS), and a multithreaded software fallback.
- **🔊 System audio** — real-time game/media audio via Android `AudioPlaybackCapture` (48 kHz f32 mono). Captures what the device is *playing*, not the microphone.
- **🎥 OBS Studio integration** — a shared-memory source plugin, so no capture card and no window-capture round trip.
- **▶️ Built-in playback** — a player window with video *and* sound, driven by `ffplay`.
- **📈 Live diagnostics** — FPS, throughput, dropped frames and buffer health in the dashboard.

---

## 🔈 How playback works

The desktop app **never opens an audio device or creates a video window itself.** Audio and video are only sent to a sink you explicitly turn on:

| Sink | How to enable | What it does |
| :--- | :--- | :--- |
| **Player** | *Play Video + Audio* button | Remuxes the incoming HEVC + PCM into Matroska and pipes it to a child `ffplay`, which owns the window and the sound. |
| **OBS** | *Send to OBS* toggle | Writes decoded frames to shared memory and audio to a ring buffer for the OBS source plugin. |

With neither enabled, incoming audio is discarded. Nothing plays until you ask for it.

The OBS toggle only becomes available once the plugin is installed **and** OBS is actually running — otherwise it tells you which of the two is missing rather than feeding a reader that does not exist.

---

## 🏗️ Technical Architecture

```
Android                                    Desktop
────────────────────────────────────────   ──────────────────────────────────────
MediaProjection ─→ MediaCodec (HEVC) ─┐
AudioPlaybackCapture (f32 48kHz) ─────┤
                                      ▼
                              Muxer + USB queues
                                      │  AOA bulk transfer
                                      ▼
                                          Demuxer ─┬─→ ffplay (Matroska remux)
                                                   └─→ decoder ─→ OBS shared memory
```

### Repository layout

```
packages/
  mirror-protocol/   the wire format and HEVC helpers, shared by both ends
  mirror-i18n/       event codes and locale catalogs, shared by both ends
desktopApp/
  mirror_backend/    Rust: ffi/ pipeline/ sinks/ platform/ telemetry/
  obs_plugin/        C: the OBS source that maps the shared memory
  src/               TypeScript: the Electrobun shell and the React UI
mobileApp/
  rust/              Rust: capture muxing and the USB write loop
  lib/               Dart: app/ features/ services/ models/ l10n/
  android/           Kotlin: MediaProjection, MediaCodec, the service
docs/                architecture notes and decision records
tools/               release packaging
```

The two `packages/` crates are the only code both sides share, and each exists
because duplicating it had already caused a problem — the frame format was
written in one place and parsed in another with no compiler link between them,
and the HEVC bitstream walker had four copies that had already drifted.

**[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)** has the detail, including a
table mapping "I want to add X" to the directory it belongs in.
**[docs/adr/](docs/adr/)** records the decisions that were not obvious.

---

## 📦 Install

You need two apps: one on the computer and one on the phone. **Take both from the same release**, because different versions may not pair.

Download them from the [**Releases**](https://github.com/balaji-premkumar/screenmirror/releases) page. Use a release newer than `v1.0.0`: the desktop app in `v1.0.0` does not start once it is installed.

### On the phone (Android)

1. Download `ScreenMirror-android.apk` on the phone and open it.
2. Allow installs from your browser or file manager when Android asks.

### On Windows

1. Run `ScreenMirror-Setup-<version>.exe`. It is not signed yet, so if Windows SmartScreen stops it, choose **More info → Run anyway**.
2. When the wizard reaches **Connect your phone**, plug the phone in, unlock it and choose **Set up USB driver**. Windows asks for permission once.
3. No phone with you? Choose **Next**. The app offers the same setup later.

### On a Mac

1. Download the `.dmg`: `macos-arm64` for Apple silicon, `macos-x64` for an Intel Mac. Open it and start the app.
2. It is not signed or notarized yet, so macOS blocks the first start. Open **System Settings → Privacy & Security** and choose **Open Anyway**.

There is no driver and nothing else to install.

### On Linux

1. Install what the app window and the player need. On Debian or Ubuntu:
   ```bash
   sudo apt install libwebkit2gtk-4.1-0 libayatana-appindicator3-1 ffmpeg
   ```
2. Extract the `…-Setup.tar.gz` and run `./installer`.
3. On the first start, choose **Set up** beside *USB permissions* and enter your password. This adds a udev rule for the phone.

Then follow **[Usage](#-usage)**.

### Trying an unreleased build

Anyone with write access can run [**Build Desktop App**](https://github.com/balaji-premkumar/screenmirror/actions/workflows/desktop.yml) or [**Build Mobile App**](https://github.com/balaji-premkumar/screenmirror/actions/workflows/mobile.yml) with *Run workflow*. The packages appear under **Artifacts** at the bottom of the run, for 14 days, to anyone signed in to GitHub. An APK named `debug-signed` is for trying only: that signing key is public.

---

## 🛠️ Build from source

### Prerequisites

| Tool | Requirement | Notes |
| :--- | :--- | :--- |
| **Rust** | Stable 1.75+ | |
| **Bun** | v1.0+ | Desktop app runtime |
| **Flutter** | 3.44+ | `pubspec.yaml` requires Dart `^3.10.4`; older Flutter will not resolve |
| **FFmpeg** | **v8.x** with dev headers | `ffmpeg-next` is pinned to `8.1`. On a distro shipping FFmpeg 7, pin it back to `7.1` in `mirror_backend/Cargo.toml` |
| **ffplay** | any recent build | Required for the player. Ships with FFmpeg; the app also looks in `desktopApp/bin/` |
| **clang** | | `ffmpeg-sys-next` generates bindings with bindgen at build time |

SDL2 and ALSA are **not** required. Earlier versions embedded an SDL preview window and played audio through cpal; both were removed when playback moved to `ffplay`.

**Debian/Ubuntu**

```bash
sudo apt install build-essential clang libclang-dev pkg-config \
                 libavcodec-dev libavformat-dev libavutil-dev libswscale-dev \
                 libusb-1.0-0-dev libudev-dev libwebkit2gtk-4.1-dev \
                 libayatana-appindicator3-dev ffmpeg
```

If your distribution's FFmpeg is not 8.x, download a *shared* 8.1 build from [BtbN](https://github.com/BtbN/FFmpeg-Builds/releases) and point `FFMPEG_DIR` at it.

**macOS**

```bash
brew install ffmpeg@8 pkg-config llvm
export PKG_CONFIG_PATH="$(brew --prefix ffmpeg@8)/lib/pkgconfig"
export PATH="$(brew --prefix ffmpeg@8)/bin:$PATH"   # for ffplay
```

**Windows**

1. Install Visual Studio's *Desktop development with C++* workload, and LLVM.
2. Extract a *win64 shared* FFmpeg 8.1 build from [BtbN](https://github.com/BtbN/FFmpeg-Builds/releases).
3. Set `FFMPEG_DIR` to that folder, `LIBCLANG_PATH` to LLVM's `bin`, and add FFmpeg's `bin` to `PATH`.

### Build and run

#### 1. Clone
```bash
git clone https://github.com/balaji-premkumar/screenmirror.git
cd screenmirror
```

#### 2. Desktop (receiver)
```bash
cd desktopApp
bun install
bun run build:all    # Rust backend, OBS plugin, native bundle, renderer
bun run dev          # starts the app in dev mode
```

`build:all` needs `libobs-dev` for the OBS plugin step. Without it, use
`bun run build:app` (which is also what `bun start` runs) — the
desktop app runs fine without the plugin, and the *Send to OBS* control simply
stays unavailable.

#### 3. Mobile (companion)
```bash
cd mobileApp
flutter pub get
flutter run --release   # release is strongly recommended for performance
```

The Android build produces `arm64-v8a`, `armeabi-v7a` and `x86_64`. To build a single ABI while iterating:

```bash
flutter build apk --release -PmirrorAbis=arm64-v8a
```

Release builds are signed with the debug key unless you provide `mobileApp/android/key.properties`:

```properties
storeFile=/absolute/path/to/upload-keystore.jks
storePassword=...
keyAlias=upload
keyPassword=...
```

A debug-signed APK must not be distributed — the debug key is public.

---

## 📖 Usage

1. **Launch** the ScreenMirror desktop app. The first launch checks USB access, the player and OBS, then opens the dashboard by itself when everything is fine.
2. **Plug in** your Android phone with a USB cable. There is nothing to turn on first: no developer options and no USB debugging.
3. **Connect** when the dashboard shows your phone. If the phone asks which app to open, choose ScreenMirror.
4. **Pick a quality** preset (Light, Balanced, Sharp or Maximum), or open *Fine-tune* for resolution, frame rate, bitrate and audio source.
5. **Press Start mirroring**, then approve the screen-sharing prompt on the phone. Grant the microphone permission too if you want sound: it gates `AudioPlaybackCapture`, which records device output rather than the mic.
6. **Watch**: *Watch on this computer* opens a player window, and *Send to OBS* feeds the OBS source if OBS is running with the plugin installed.

While it runs, the dashboard says in one line whether the stream is smooth, uneven, lagging or dropping frames, with the numbers underneath (frame rate, data rate, extra delay) and a suggestion when it is not smooth.

---

## 🐞 Troubleshooting

| Symptom | Likely cause |
| :--- | :--- |
| Phone never appears | USB access not set up. Use **Allow USB access** in the dashboard: it installs a udev rule on Linux, or binds WinUSB on Windows (plug the phone in first). macOS needs nothing. After updating, the dashboard may ask once more, because the Linux rule is versioned and the Windows driver now also covers the phone's own USB mode. |
| Phone and desktop will not pair | The phone app and desktop app are different versions. Install both from the same build. |
| Video stutters while gaming | Try the **Light** preset, a different cable or USB port, and watch *Extra delay*: if it climbs, the link or the phone cannot keep up. |
| Player button missing | `ffplay` not found on `PATH` or in `desktopApp/bin/`. |
| *OBS: Not Running* / *Plugin Missing* | Start OBS, or install the plugin from the loader screen. |
| Video but no sound | Microphone permission denied on the phone — `AudioPlaybackCapture` needs it even though it captures device output. |
| Build fails on `limits.h` | `clang` is missing; `libclang` alone is not enough for bindgen. |

Desktop logs are written to `~/.mirror_stream/logs/mirror_rust.log.json`.

---

## 🤝 Contributing

Contributions are welcome, and code is only one kind:

- **Report a bug** or **suggest a feature** with the [issue forms](https://github.com/balaji-premkumar/screenmirror/issues/new/choose).
- **Ask a question** or share an idea in [Discussions](https://github.com/balaji-premkumar/screenmirror/discussions).
- **Test your phone.** Most problems depend on the phone, the Android version or the computer. Reports from Macs are especially useful.
- **Translate it.** A language is four text files and no code; see **[docs/i18n.md](docs/i18n.md)**.
- **Send a change.** Fork the repository, make a branch, and open a pull request against `master`:

```bash
git clone https://github.com/<your-name>/screenmirror.git
cd screenmirror
git switch -c fix/short-description
# …make the change, then run the checks…
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
(cd mobileApp/rust && cargo test)
(cd desktopApp && bun run typecheck && bun test)
(cd mobileApp && flutter analyze --no-fatal-infos && flutter test)
```

The same checks, and builds for Android, Windows, macOS and Linux, run on every pull request. You do not need all four systems: say in the pull request what you could test.

**[CONTRIBUTING.md](CONTRIBUTING.md)** has the conventions and where things go, and **[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)** explains how it fits together. For anything large, open an issue first so the approach can be agreed before you spend time on it.

---

## 📄 License

Distributed under the MIT License. See [LICENSE](LICENSE).

### Third-party components

ScreenMirror itself is MIT, but it builds against FFmpeg, which is **LGPL 2.1+** (or GPL, if your FFmpeg was configured with `--enable-gpl`). Two things follow from that:

- The Rust backend **dynamically links** the system FFmpeg libraries, and `ffplay` is launched as a **separate process**. Neither imposes GPL terms on this project.
- If you redistribute a build that **statically links** FFmpeg, or that bundles a GPL-configured FFmpeg, those terms apply to what you ship. Check before packaging binaries.

Windows builds also bundle `wdi-simple.exe` from [libwdi](https://github.com/pbatard/libwdi) (**LGPL 3**), which installs the WinUSB driver. It runs as a separate process and is built unmodified from the upstream `v1.5.1` source in CI; the corresponding source is that tag.

The OBS plugin links `libobs` (GPL 2.0+), so that plugin binary is subject to GPL terms when distributed. The plugin is a separate artifact from the desktop app.

---

## 🌟 Acknowledgments

- [Electrobun](https://electrobun.dev/) for the native runtime.
- [ffmpeg-next](https://github.com/zmwangx/rust-ffmpeg) for the Rust media bindings.
- [FFmpeg](https://ffmpeg.org/) for decoding, remuxing and `ffplay`.
- [OBS Studio](https://obsproject.com/) for the plugin API.
