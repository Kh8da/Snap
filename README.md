<div align="center">
<img src="assets/logo/snap.png" width="112" alt="Snap logo">

# Snap

**A tiny screenshot tool for Windows. Press PrtSc, drag, done.**

[Download the latest version](https://github.com/Kh8da/Snap/releases/latest)

<a href="https://bunq.me/pouvid?description=Donate"><picture><source media="(prefers-color-scheme: dark)" srcset="assets/readme/donate-dark.svg"><img src="assets/readme/donate-light.svg" width="148" height="46" alt="Donate"></picture></a>
</div>

![The Snap editor](assets/readme/editor.png)

Snap copies your shot the moment you let go of the mouse. Saving, drawing and pinning are there when you want them and out of the way when you don't.

## Install

1. Download `SnapSetup.exe` from the [latest release](https://github.com/Kh8da/Snap/releases/latest) and open it.
2. Choose your options and press **Install**. It needs no administrator rights.

Snap is not code-signed, so Windows may show a blue "Windows protected your PC" window the first time. Choose **More info**, then **Run anyway**. Each release lists SHA-256 checksums, and you can build it yourself from this source.

Prefer not to install? Download `Snap.exe` and run it from any folder. It is the same program.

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
- **Pin** keeps a shot on top of your other windows. Scroll over it to resize it.
- The magnifier shows single pixels and their colour.
- Every shortcut, button and drawing tool can be changed or hidden in the settings. Click the tray icon to open them.

![Settings](assets/readme/settings.png)

## Snap and Snipping Tool

The installer and the settings both let you:

- **Replace Snipping Tool.** `PrtSc` opens Snap instead. On by default. Turn it off and Windows gets the key back, while Snap moves to `Ctrl` + `Shift` + `PrtSc`.
- **Remove Snipping Tool.** Off by default. It removes the app for your user account only, and the Microsoft Store can bring it back.

`Win` + `Shift` + `S` is built into Windows and stays with Windows. If you remove Snipping Tool, that shortcut does nothing.

## Good to know

- Works on Windows 10 and 11, 64-bit.
- Snap goes online only to look for updates: a minute after it starts and then once a day. It asks GitHub for the latest release and sends nothing about you or your shots. Turn off **Update automatically** and it never goes online by itself.
- Some games in exclusive fullscreen may come out black.
- Settings live in `snap.ini` next to the program.

## Updates

Snap keeps itself up to date from the [releases](https://github.com/Kh8da/Snap/releases) on this page. It downloads a new version in the background, checks it against the SHA-256 checksum GitHub lists for it, and switches over while you are away from the PC. Your settings stay.

**Settings > Update automatically** turns this off, and **Check now** looks right away. Versions before 1.1.0 cannot update themselves, so install 1.1.0 or later once by hand.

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
Snap.exe --uninstall --quiet [--keep-settings]
```

## Made by

[Kh8da](https://github.com/Kh8da) · [kh8da.com](https://kh8da.com)

Snap is free. If you like it, you can donate any amount you want:

<a href="https://bunq.me/pouvid?description=Donate"><picture><source media="(prefers-color-scheme: dark)" srcset="assets/readme/donate-dark.svg"><img src="assets/readme/donate-light.svg" width="148" height="46" alt="Donate"></picture></a>

## License

[MIT](LICENSE)
