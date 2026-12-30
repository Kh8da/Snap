<div align="center">
<img src="assets/logo/snap.png" width="112" alt="Snap logo">

# Snap

**A tiny screenshot tool for Windows. Press PrtSc, drag, done.**

[Download the latest version](https://github.com/Kh8da/Snap/releases/latest)

<a href="https://bunq.me/pouvid?description=Donate"><picture><source media="(prefers-color-scheme: dark)" srcset="assets/readme/donate-dark.svg"><img src="assets/readme/donate-light.svg" width="148" height="46" alt="Donate"></picture></a>
</div>

<p align="center"><img src="assets/readme/capture.webp" width="760" alt="Dragging over a boarding pass copies it, then an arrow, a highlight and a blur go on in the editor"></p>

**Snap is a free screenshot tool for Windows 10 and 11 that you can use instead of Snipping Tool.** It copies your shot the moment you let go of the mouse. You can also save it, draw on it or pin it to your screen, and hide the buttons you don't use.

## Install

1. Download `SnapSetup.exe` from the [latest release](https://github.com/Kh8da/Snap/releases/latest) and open it.
2. Choose your options and press **Install**. You don't need administrator rights.

Snap is not code-signed, so Windows may show a blue "Windows protected your PC" window the first time. Choose **More info**, then **Run anyway**. Each release lists SHA-256 checksums, and you can build it yourself from this source.

If you'd rather not install anything, download `SnapTool.exe` and run it from any folder. It's the same program.

![The installer](assets/readme/installer.png)

## Use

| Shortcut | What it takes |
|---|---|
| `PrtSc` | An area you drag, or a window you click |
| `Ctrl` + `PrtSc` | The whole monitor |
| `Alt` + `PrtSc` | The active window |
| `Shift` + `PrtSc` | The last area again |

- **Simple mode** copies as soon as you let go. A small bar then offers Save, Draw and Pin.
- **Full mode** opens the editor first: arrows, boxes, pen, text, highlighter and blur. `Tab` switches modes while capturing.
- To leave without taking a shot, press `Esc` or click the X in the bar at the top.

<p align="center"><img src="assets/readme/modes.webp" width="620" alt="Switching between Simple and Full in the bar at the top"></p>

- **Pin** keeps a shot on top of your other windows. Scroll over it to resize it.
- The magnifier shows single pixels and their colour.

<p align="center"><img src="assets/readme/pin.webp" width="520" alt="A pinned shot stays above a chat window while it is made smaller and moved"></p>

You can change or hide every shortcut, button and drawing tool in the settings. Click the tray icon to open them.

<p align="center"><img src="assets/readme/settings.webp" width="760" alt="Turning off drawing tools and the magnifier in the settings"></p>

## Snap and Snipping Tool

The installer and the settings both let you:

- **Replace Snipping Tool** (on by default), so `PrtSc` opens Snap. If you turn this off, Windows gets the key back and Snap moves to `Ctrl` + `Shift` + `PrtSc`.
- **Remove Snipping Tool** (off by default). This only removes it for your user account, and you can get it back from the Microsoft Store.

`Win` + `Shift` + `S` is built into Windows and stays with Windows. If you remove Snipping Tool, that shortcut does nothing.

## Good to know

- Works on Windows 10 and 11, 64-bit.
- Snap only goes online to look for updates, a minute after it starts and then once a day. It asks GitHub for the latest release and sends nothing about you or your shots. With **Update automatically** off, it never goes online by itself.
- Some games in exclusive fullscreen may come out black.
- Settings live in `snap.ini` next to the program.

## Questions and answers

### How do I take a screenshot of part of my screen?

Press `PrtSc`, drag over the area and let go. The shot is copied, so you can paste it with `Ctrl` + `V`.

### How do I make PrtSc open Snap instead of Snipping Tool?

Leave **Replace Snipping Tool** on. It's on by default, and you can change it in the installer or the settings.

### Can I blur something or draw on a screenshot?

Yes. Full mode opens an editor with arrows, boxes, pen, text, highlighter and blur. Press `Tab` while capturing to switch to it.

### Does Snap upload my screenshots?

No. Snap only goes online to look for updates, and it sends nothing about you or your shots.

### Is Snap free?

Yes, and it's open source under the MIT License.

## Updates

Snap updates itself from the [releases](https://github.com/Kh8da/Snap/releases) here. It downloads a new version in the background, checks it against the SHA-256 checksum on GitHub, and switches over while you're away from the PC. You keep your settings.

You can turn this off with **Update automatically** in the settings, or press **Check now** to look right away. Versions before 1.1.0 can't update themselves, so you'll have to install 1.1.0 or later by hand once.

## Uninstall

Use **Settings > Apps > Installed apps** in Windows, or the button in Snap's settings. Your screenshots stay, and `PrtSc` goes back to Windows.

## Build

You need [Rust](https://rustup.rs) with the MSVC toolchain.

```powershell
cargo build --release
```

`release.ps1` runs the tests and puts both files into `dist`. A copy with "setup" in its name opens the installer.

Unattended use:

```powershell
SnapSetup.exe --quiet [--dir=C:\Folder] [--no-startup] [--keep-snipping-key] [--remove-snipping-tool]
SnapTool.exe --uninstall --quiet [--keep-settings]
```

## More from Kh8da

- [Lyric Status](https://github.com/Kh8da/lyric-status): live song lyrics on your Discord profile
- [Lurk](https://github.com/Kh8da/lurk): watches Twitch for you and claims the drops
- [unhidden](https://github.com/Kh8da/unhidden): a Steam account switcher that shows the accounts Steam hides
- [freezetime](https://github.com/Kh8da/freezetime): pauses your music when a CS2 round goes live
- [BestMessageLogger](https://github.com/Kh8da/BestMessageLogger): a Vencord plugin that shows deleted and edited Discord messages

## Made by

[Kh8da](https://github.com/Kh8da) · [kh8da.com](https://kh8da.com)

Snap is free. If you like it, you can donate any amount you want:

<a href="https://bunq.me/pouvid?description=Donate"><picture><source media="(prefers-color-scheme: dark)" srcset="assets/readme/donate-dark.svg"><img src="assets/readme/donate-light.svg" width="148" height="46" alt="Donate"></picture></a>

## License

[MIT](LICENSE)
