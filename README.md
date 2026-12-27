<p align="center"><img src="assets/app.svg" width="92" alt="Dadoro compass"></p>
<h1 align="center">Dadoro</h1>
<p align="center"><strong>Stay focused. Keep your resources.</strong></p>
<p align="center">
  <img src="https://img.shields.io/badge/Rust-stable-24292e?logo=rust" alt="Rust stable">
  <img src="https://img.shields.io/badge/Windows-11%20x64-2465ae" alt="Windows 11 x64">
  <img src="https://img.shields.io/badge/Slint-1.19-9AF5C7" alt="Slint 1.19">
</p>
<p align="center"><a href="https://slint.dev/"><img src="docs/MadeWithSlint.png" width="150" alt="Made with Slint"></a></p>

I built Dadoro because I wanted a Pomodoro timer I could leave running on my laptop all day. It keeps today’s plan beside the countdown, then moves into a small floating timer or the Windows tray when it’s time to work.

![Midnight Forest with a running focus session and sample activities](docs/screenshots/main-dark.png)

## Performance

I took these readings in Windows 11 Task Manager on my laptop. Idle CPU usage displayed **0%**.

| Application state | RAM usage |
| --- | ---: |
| Full interface idle | 9.6 MB |
| Active focus session | ~10 MB |
| Floating timer | ~10 MB |
| Minimized | ~4 MB |

These are observations from one machine. Usage varies with the system, configuration and application state. Task Manager readings can differ from total working set, which includes shared pages. The [benchmark script](scripts/benchmark.ps1) measures both private and total working sets.

Dadoro updates visible digits once per second. In the tray it waits for a deadline, a reminder or a Windows event. Closing the main view releases its window and decoded artwork.

## A day with Dadoro

- **Plan today.** Add timed activities, set reminders and mark work complete. The agenda starts empty and clears at midnight.
- **Focus for 25 minutes, then break for five.** Click the digits to change either duration. Pause, resume or reset at any time. A Windows notification and optional alarm mark the end of a session. You choose when the next one starts.
- **Keep time in sight.** Minimize during a session to float the timer. Drag it into place or hover to pause, expand or hide it. The tray menu also controls click-through and Quit.
- **Choose a theme.** Customize accents, backgrounds, timer style, mini size and opacity from the palette button.

| Midnight Forest · expanded | Warm Minimal · compact |
| :---: | :---: |
| ![Dark mini with controls](docs/screenshots/mini-dark-hover.png) | ![Light mini](docs/screenshots/mini-light.png) |

| Warm Minimal | Appearance |
| :---: | :---: |
| [![Warm circular timer](docs/screenshots/main-light.png)](docs/screenshots/main-light.png) | [![Appearance settings](docs/screenshots/appearance.png)](docs/screenshots/appearance.png) |

## Install on Windows 11 x64

Build from source below, then copy `dist\Dadoro.exe` to a folder of your choice and double-click it. The standalone executable includes the artwork. No installer or administrator rights are required.

## Build from source

Install Git and [stable Rust](https://rustup.rs/) with the x64 MSVC toolchain, Visual Studio C++ Build Tools and Windows SDK. The tested alternative is x64 GNU Rust with `rustup component add llvm-tools-preview`.

```powershell
git clone https://github.com/AnwarOmar26/Dadoro.git
cd Dadoro
.\build.ps1 -Check
```

The script checks formatting, runs Clippy and tests, then builds the locked release. Omit `-Check` for just the release. Cargo downloads dependencies on the first build.

## Technology and privacy

Rust handles deadlines and scheduling. Slint draws the interface with its software renderer. Native Windows APIs provide the tray, notifications and audio.

Dadoro works offline without accounts, telemetry or cloud services. Serde saves settings, the daily agenda and timer recovery data in `%LOCALAPPDATA%\Dadoro\state.json`. Launch at sign-in is optional and off by default.

## Licensing

- [MIT](LICENSE) covers Dadoro’s source code.
- The forest is offered under CC BY 4.0 to the extent of the author’s rights. The name, compass marks and icon are reserved for unmodified Dadoro distributions. Modified or independently branded distributions must replace them. See [asset terms](ASSETS-LICENSE.md).
- Slint uses its [royalty-free desktop license](docs/SLINT-LICENSE.md). Redistributors must meet its attribution requirements. Other [dependencies](THIRD-PARTY.md) retain their own licenses.

Created by [Anwar Omar](https://github.com/AnwarOmar26).
