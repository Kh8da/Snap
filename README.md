<div align="center">
<img src="assets/logo/snap.png" width="112" alt="Snap logo">

# Snap

**A tiny screenshot tool for Windows. Press PrtSc, drag, done.**

[Download the latest version](https://github.com/Kh8da/Snap/releases/latest)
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
- Snap never connects to the internet. The GitHub and Store buttons only open a page.
- Some games in exclusive fullscreen may come out black.
- Settings live in `snap.ini` next to the program.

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

## License

[MIT](LICENSE)
