# Capto

[Version française](README.fr.md) · [Report a bug](https://github.com/Remustgx/capto/issues/new?template=bug_report.yml) · [Suggest an idea](https://github.com/Remustgx/capto/issues/new?template=idee.yml)

A screenshot and screen recording tool for Ubuntu and Windows, written in Rust.

I wanted something like Screenpresso on Linux, so I built it. Capto sits in the
system tray (top right on Ubuntu, next to the clock on Windows). Click it, pick
Area, draw a rectangle, and the screenshot opens in an editor where you add arrows, text, blur and so on. It
also records the screen to MP4 and exports GIFs.

The interface is in English or French; it follows your system language, and you can change it in Settings → Appearance.

![Capto: gallery, editor, trimming a video, settings](docs/tour.gif)

<details>
<summary>Each part on its own</summary>

**Editor**: arrow, rectangle, numbered steps, blur, text
![Editor](docs/editeur.gif)

**Gallery**: screenshots and videos
![Gallery](docs/galerie.gif)

**Trim a video and export it as a GIF**
![Trim and export](docs/montage.gif)

**Settings**: effects added to every screenshot, accent color
![Settings](docs/reglages.gif)
</details>

## Download

| | Installer | Portable |
|---|---|---|
| Windows 10 / 11 | [capto-windows-x86_64-setup.exe](https://github.com/Remustgx/capto/releases/latest/download/capto-windows-x86_64-setup.exe) | [zip](https://github.com/Remustgx/capto/releases/latest/download/capto-windows-x86_64.zip) (needs ffmpeg in PATH) |
| Ubuntu 22.04+, Debian 12+ | [capto_amd64.deb](https://github.com/Remustgx/capto/releases/latest/download/capto_amd64.deb) | [tar.gz](https://github.com/Remustgx/capto/releases/latest/download/capto-linux-x86_64.tar.gz) |
| Fedora, openSUSE | [capto-linux-x86_64.rpm](https://github.com/Remustgx/capto/releases/latest/download/capto-linux-x86_64.rpm) | |
| Any Linux | | [capto-x86_64.AppImage](https://github.com/Remustgx/capto/releases/latest/download/capto-x86_64.AppImage) |

The Windows installer doesn't need admin rights and comes with ffmpeg. On
Ubuntu and Debian, `sudo apt install ./capto_amd64.deb` pulls in what it needs.
On Fedora, `sudo dnf install ./capto-linux-x86_64.rpm`. The AppImage runs as is
(`chmod +x`, then open it) but needs ffmpeg and GStreamer from your system.
Capto is made for GNOME: on other desktops, captures and videos work, but the
keyboard shortcuts and the video click effects don't.

Capto checks GitHub for a new version when it starts and shows a banner if
there is one. Click Install and it updates itself and restarts. Older versions
are on the [releases page](https://github.com/Remustgx/capto/releases).

## Features

**Screenshots.** Area (the screen freezes, you draw with a magnifier), window,
full screen, 3/5/10 s timer. Print Screen works once you apply the shortcuts in
the settings. Each capture is copied to the clipboard and saved in
`Pictures/Captures` as PNG, JPG or WebP.

**Editor.** Arrows, shapes, speech bubbles, highlighter, pen, text, numbered
steps, blur and crop. Shadow, rounded corners, border or torn-paper edge. An
optional watermark. Annotations stay editable after you close the editor, so
you can fix a typo the next day.

**Video.** Record an area or the whole screen to MP4, with the mic, pause and
a 3-2-1 countdown. While recording it can show your clicks, the keys you press,
scrolling and a webcam bubble. Then trim, crop, change the speed, grab a
frame or merge several videos, and export to MP4, WebM or GIF.

**Windows** has everything except the mic, pause, webcam and on-screen effects
(those rely on GNOME for now). If Print Screen opens the Windows snipping tool
instead, turn off Settings → Accessibility → Keyboard → "Use the Print screen
key to open screen capture".

**Ubuntu**: made for the default GNOME session on Wayland. The click and key
effects come from a small GNOME extension Capto installs; you need to log out
and back in once.

## Privacy

Your screenshots and videos stay on your machine. Capto goes online for two things:
checking for updates, and crash reports. After a crash, the next launch automatically sends a
report (Capto version, system, error message) to the developer through a Google Form. To stop
this, untick "Automatically send crash reports" in Settings → System; Capto then asks each time.

To show the keys you press during a recording, Capto has to be allowed to read
input devices, and on Linux that permission covers every program running as
you. You can take it back in the settings (Réglages → Vidéo). By default only
shortcuts are shown on screen, never what you type.

## Building

```bash
sudo apt install build-essential libgtk-3-dev pkg-config \
  wmctrl ffmpeg gstreamer1.0-tools gstreamer1.0-pipewire
cargo run --release                 # widget
cargo run --release -- --principale # main window
cargo test --release
```

The code and comments are in French. To release a version, set it in
`Cargo.toml`, then `git tag v0.9.1 && git push origin v0.9.1`: GitHub Actions
builds the installers and publishes the release. The tag has to match
`Cargo.toml`.

## Planned

- OCR to copy text out of a screenshot, QR code reading
- PDF export of several screenshots

## License

[MIT](LICENSE). ffmpeg, bundled in the Windows installer, has its own license.
