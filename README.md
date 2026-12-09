# Capto

🇫🇷 [Version française](README.fr.md) · 🐞 [Report a bug](https://github.com/Remustgx/capto/issues/new?template=bug_report.yml) · 💡 [Suggest an idea](https://github.com/Remustgx/capto/issues/new?template=idee.yml) · [All issues](https://github.com/Remustgx/capto/issues)

**Screenshots, annotations and screen recording, for Ubuntu and Windows.**

Capto sits quietly at the top of your screen. One click (or Print Screen), draw
an area, and the screenshot opens in an editor where you can add arrows, text,
speech bubbles or blur. It also records the screen to MP4, with your clicks,
keys and webcam, and exports to GIF.

Written in Rust ([egui](https://github.com/emilk/egui)), no account, no cloud:
everything stays on your computer.

> [!NOTE]
> The interface is in **French** for now.

## ⬇ Download

| System | Installer | Without installing |
|---|---|---|
| 🪟 Windows 10 / 11 | [capto-windows-x86_64-setup.exe](https://github.com/Remustgx/capto/releases/latest/download/capto-windows-x86_64-setup.exe) | [.zip](https://github.com/Remustgx/capto/releases/latest/download/capto-windows-x86_64.zip) (install ffmpeg separately) |
| 🐧 Ubuntu 22.04 or newer (GNOME) | [capto_amd64.deb](https://github.com/Remustgx/capto/releases/latest/download/capto_amd64.deb) | [.tar.gz](https://github.com/Remustgx/capto/releases/latest/download/capto-linux-x86_64.tar.gz) |

All versions: [Releases](https://github.com/Remustgx/capto/releases).

- **Windows**: double-click the installer. No administrator rights needed,
  ffmpeg is included. Remove it from Settings → Apps.
- **Ubuntu**: double-click the `.deb`, or `sudo apt install ./capto_amd64.deb`
  (dependencies come with it). Remove it with `sudo apt remove capto`.

**Automatic updates**: when it starts, Capto checks for a newer version and
offers it in a banner. One click: it downloads, installs and restarts (on
Ubuntu, your password is asked).

## What Capto does

### 📸 Capture
- **Widget**: a small tab at the top of the screen that unfolds on hover:
  Area · Window · Screen · Video · Timer · Open.
- **Area**: the screen freezes and you draw a rectangle, with a magnifier and
  dimensions.
- **Window** (Ubuntu) or **full screen**, with a **timer** of 3, 5 or 10 s.
- **Keyboard shortcuts**: Print Screen for an area, and one shortcut per action.
- Automatic copy to the clipboard, saved as PNG, JPG or WebP in
  `Pictures/Captures`.

### ✏️ Editor
- Arrows (6 styles), rectangles, ellipses, speech bubbles, highlighter, pen,
  multi-line text, step numbers, blur, crop.
- Your computer's fonts for text.
- Effects: drop shadow, rounded corners, border, torn paper.
- Automatic watermark (text, corner, size, color).
- **Everything stays editable**, even after closing the editor.

### 🎬 Video
- MP4 recording of an area or the whole screen, with a countdown.
- Microphone sound, **pause / resume** with no gap in the video.
- **On-screen effects**: animated clicks, cursor halo, scroll wheel, keys
  pressed, comet trail, spotlight.
- Round, movable **webcam bubble**.
- **Trim and export**: MP4 (H.264 / H.265), WebM or GIF, with your choice of
  quality, size and frame rate.

### ⚙️ And more
- History of all your screenshots and videos, drag and drop images in to annotate.
- Start with the system, 6 accent colors.

### On Windows
Everything works: widget, screenshots, editor, MP4/GIF video, trimming,
shortcuts, start with Windows. **Not yet**: microphone, pause, webcam,
on-screen effects.

To use Print Screen with Capto, first turn this off in Windows: Settings →
Accessibility → Keyboard → "Use the Print screen key to open screen capture".

### On Ubuntu
Capto targets a **GNOME on Wayland** session (Ubuntu's default). Screenshots go
through GNOME's portal; the widget uses XWayland to stay on top. On-screen
effects use a small GNOME extension that Capto installs itself (log out and back
in once).

## 🔒 Privacy and security

- **Nothing leaves your computer.** The only connection: checking for updates
  on GitHub at startup.
- Only your own account can give orders to Capto (start a capture or a recording).
- Settings and internal files readable by you only, never in `/tmp`.
- **Discreet keyboard** by default: during a recording, only shortcuts are
  shown, never the text you type.
- To show keys and scrolling, Capto asks for permission to read input devices.
  That permission applies to your whole account; the "Retirer l'autorisation"
  button (Réglages → Vidéo) removes it.
- External tools (ffmpeg, gsettings…) are started without a shell.

---

## For developers

### Build and run

```bash
# Rust, once (Ubuntu)
sudo apt install build-essential curl libgtk-3-dev pkg-config
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

cargo run --release                 # starts as the widget
cargo run --release -- --principale # starts on the main window
cargo run --release -- --zone       # area capture (or --ecran, --fenetre, --video)
cargo test --release
```

Tools for video:
`sudo apt install wmctrl ffmpeg gstreamer1.0-tools gstreamer1.0-pipewire`

The code and its comments are in French.

### Publish a version

1. Set the new version in `Cargo.toml` (e.g. `0.9.0`) and commit.
2. `git tag v0.9.0 && git push origin v0.9.0`

GitHub Actions builds the `.deb`, the Windows installer and the update
packages, then attaches them to the Release ([release.yml](.github/workflows/release.yml)).
The tag must match the version in `Cargo.toml`. To build the `.deb` on your own
PC only: `./construire-deb.sh`.

### Layout

| File | Role |
|---|---|
| `src/main.rs` | Launch options, single instance, window |
| `src/app.rs` | Widget, main window, gallery, capture flow |
| `src/app/ui_reglages.rs` | Settings window |
| `src/app/ui_maj.rs` | Update banner |
| `src/maj.rs` | Updates from the GitHub Releases |
| `src/capture.rs` | Taking the screenshot (Wayland portal / xcap on Windows) |
| `src/selection.rs` | Full-screen area selector |
| `src/editeur.rs` | Annotation editor |
| `src/rendu.rs` | Drawing annotations and effects into the image |
| `src/projet.rs` | Annotations kept editable (`.capto/` files) |
| `src/bibliotheque.rs` | History and thumbnails |
| `src/video.rs` | MP4 recording |
| `src/montage.rs` | Trim and export videos (MP4, WebM, GIF) |
| `src/effets.rs`, `src/effets/extension.js` | On-screen effects (GNOME extension) |
| `src/webcam.rs` | Webcam bubble |
| `src/reglages.rs` | Saved settings, watermark |
| `src/raccourci.rs` | Keyboard shortcuts (GNOME / Windows) |
| `src/ipc.rs` | Talking to the Capto already running |
| `src/securite.rs` | Private files and folders |
| `src/sortie.rs`, `src/son.rs`, `src/bureau.rs`, `src/polices.rs`, `src/theme.rs`, `src/icones.rs` | Saving, sounds, launcher, fonts, style, icons |
| `packaging/` | `.deb` package and Windows installer (Inno Setup) |

## License

Capto is free software under the [MIT license](LICENSE): you can use, modify
and share it freely, as long as you keep the copyright notice. It comes with no
warranty.

ffmpeg, included in the Windows installer, has its own license
(`LICENCE-ffmpeg.txt` in the install folder).

## Coming next

- OCR (copy the text of a screenshot) and QR code reading
- PDF export of several screenshots
