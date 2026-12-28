<p align="center"><img src="docs/hero.svg" alt="RustShell desktop concept" width="900"></p>

<p align="center">
  <strong>A Rust-powered desktop experience for Windows</strong><br>
  <a href="../../releases/latest">Download latest release</a> ·
  <a href="#installation">Installation</a> · <a href="#development">Development</a> ·
  <a href="LICENSE">MIT License</a>
</p>

RustShell provides an alternative taskbar, Dock, app search, and window switcher on Windows. It uses Win32, GDI, and DWM APIs.

## Live preview

### Windows test (Start menu & taskbar)

<p align="center"><img src="docs/WinTest.png" alt="RustShell Start menu and taskbar running on Windows" width="900"></p>

Live Windows test capture showing the light Start menu with app search, pinned apps, the Now playing media widget, and the Windows-style taskbar with weather, search, system tray, and clock.

### Spotlight demo

<p align="center"><img src="docs/live-desktop.png" alt="Spotlight running on the custom demo backdrop" width="900"></p>

The screenshot shows the running Spotlight panel on a custom demonstration backdrop. The backdrop is only used in the demo session.

### Windows network status

<p align="center"><img src="docs/windows-desktop.png" alt="RustShell Windows-style taskbar and Start menu running on the demo backdrop" width="900"></p>

This live demo shows the internet status icon in the Windows taskbar. Select it to open network or Wi-Fi settings.

## Features

| Component | Function |
| --- | --- |
| Dock | Windows and Mac-style taskbars, app icons, and window previews |
| Spotlight | Centered translucent panel for app and file search |
| Alt+Tab | Window cards, previews, and close controls |
| Start | Pinned apps, search, and Now playing media controls |
| Sound | Output volume, mute, and per-app volume |
| Network | Internet status in the Windows taskbar, with shortcuts to Windows network and Wi-Fi settings |
| Task Manager | Processes, resource usage, and performance graphs |
| Screen capture | Screenshot selection and recording tools |
| Calendar and weather | Windows local time and location-based weather |
| Language | English by default, with Turkish and Spanish available in Settings |

## Installation

<p><img src="docs/install.svg" alt="Download, select region, and install" width="900"></p>

1. Download `RustShell-Setup-7.1.3.exe` from GitHub Releases.
2. Open it and choose an installation folder and optional weather city.
3. Select **Install and open**.

The single-file installer installs for the current user. The default folder is `%LOCALAPPDATA%\Programs\RustShell`. It creates a Start shortcut and optionally a desktop shortcut. Uninstall through Windows Installed apps.

The clock follows the Windows time zone. If no city is supplied, the weather service estimates the location from the IP address. Weather requires internet access. Settings live under `%LOCALAPPDATA%\RustShell`.

The installer is unsigned, so Windows SmartScreen may display a warning. Verify the download using the release's `SHA256SUMS.txt`.

RustShell starts alongside the Windows shell. The installer leaves the Windows sign-in shell setting unchanged.

## Architecture

<p><img src="docs/architecture.svg" alt="RustShell component architecture" width="800"></p>

Source code is in `src/`, installer sources in `installer/`, and artwork, screenshots, and measurements in `docs/`.

## Performance

<p><img src="docs/performance.svg" alt="Three Alt+Tab memory and latency measurements" width="900"></p>

Three local runs measured 42.0–42.1 MiB idle working set and 63.4–63.9 MiB with the panel open. Painting and DWM flush took 55.78–59.02 ms. Results depend on the machine and workload.

Raw reports are in `docs/probe-1.txt`, `docs/probe-2.txt`, and `docs/probe-3.txt`. Run `RustShell.exe --switcher-probe report.txt` to measure a separate process.

## Development

Windows, the Rust toolchain, and Windows PowerShell are required.

```powershell
cargo build --release --locked
cargo test --locked
& .\installer\build.ps1
```

Texts in the source are Turkish, and each translation is a file: `src/en.rs`, `src/es.rs`. To add a language, copy one of them, declare it in `src/main.rs`, and add it to `Language`, `tr`, and the tests in `src/ui.rs`. A test checks that no text is left untranslated.

The installer and SHA-256 checksum are written to `dist/`. The installer embeds the compiled app and setup script and uses Windows Forms for its interface.

An optional Windows release workflow is provided in `tools/release-workflow.yml`. To enable it, copy it to `.github/workflows/release.yml` with GitHub workflow permission. The workflow builds and uploads the installer when a version tag is pushed.

You can also publish manually after running the build script with `gh release create v7.1.3 dist/RustShell-Setup-7.1.3.exe dist/SHA256SUMS.txt`. Update version strings and installer filenames for each release.

## License

RustShell is distributed under the [MIT License](LICENSE). Third-party components retain their respective licenses.
