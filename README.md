<p align="center">
  <img src=".github/assets/logo.svg" alt="Bergamote logo" width="96">
</p>

<h1 align="center">Bergamote</h1>

<p align="center">
  <img src=".github/assets/wheel-convert.png" alt="Bergamote's conversion wheel" width="300">
</p>

<p align="center">
  <img alt="macOS 14+" src="https://img.shields.io/badge/macOS-14%2B-3a6ea5?style=flat-square">
  <img alt="Windows 10+ (preview)" src="https://img.shields.io/badge/Windows-10%2B%20preview-3a6ea5?style=flat-square">
  <img alt="Linux X11 (preview)" src="https://img.shields.io/badge/Linux-X11%20preview-3a6ea5?style=flat-square">
  <img alt="Shared Rust core" src="https://img.shields.io/badge/core-Rust-5e92cc?style=flat-square">
  <img alt="Menu bar app" src="https://img.shields.io/badge/menu%20bar-only-5e92cc?style=flat-square">
  <img alt="Your files stay on your computer" src="https://img.shields.io/badge/files-stay%20on%20your%20computer-82b899?style=flat-square">
  <img alt="App Sandbox" src="https://img.shields.io/badge/App%20Sandbox-on-82b899?style=flat-square">
</p>

<p align="center"><b>Drag a file. Tap ⇧. Drop it on a slice.</b><br>A radial file converter that lives in your menu bar, on macOS, Windows and Linux.</p>

<p align="center">
  <a href="https://loanallard.github.io/Bergamote/">Website</a> ·
  <a href="https://github.com/LoanALLARD/Bergamote/releases/latest">Download</a> ·
  <a href="#download-and-install">Install</a>
</p>

---

You have a scan to send as a PDF, an iPhone photo that has to be a JPEG, a contract whose author
and location data you would rather not share. Each of these means opening an app, hunting through
menus, exporting, renaming, and hoping nothing went to the cloud along the way.

**Bergamote** puts all of it under your cursor. Start dragging any file, tap a modifier key, and a
wheel of actions opens right where you are: convert, compress, anonymize, make searchable. Drop the
file on a slice and the result appears **next to the original**, in the same folder. There is no
window to manage and no Dock icon: Bergamote runs quietly in the menu bar, the Windows notification
area or the Linux tray. The interface is available in **English and French**.

Your files never leave your computer. On the Mac, the app that handles them is sandboxed **without
any network entitlement**, so this is enforced by macOS, not just promised. The one thing Bergamote
asks the internet, once a day, is the number of its latest version, and you can turn that off.
Windows and Linux versions, built on the same core, are in preview.

## What it looks like

<p align="center">
  <img src=".github/assets/wheel-convert.png" alt="Conversion wheel for three PNG files" width="300">
  &nbsp;&nbsp;
  <img src=".github/assets/wheel-tools.png" alt="Tools wheel for four PDF files" width="300">
</p>

<p align="center"><sub>The conversion wheel (⇧) for three PNG files, and the tools wheel (⌘) for four PDFs.</sub></p>

<p align="center">
  <img src=".github/assets/menu-bar-panel.png" alt="Bergamote's menu bar panel" width="320">
</p>

<p align="center"><sub>The menu bar panel: a reminder of the gesture, the last result, settings.</sub></p>

<p align="center">
  <img src=".github/assets/wheel-linux.png" alt="The conversion wheel on Linux, a PNG file being dropped on the JPEG slice" width="260">
</p>

<p align="center"><sub>The same wheel on Linux, as a PNG file is dropped on the JPEG slice.</sub></p>

## Features

- 🎯 **Radial menu anywhere.** Drag files from Finder or any app, tap ⇧ or ⌘ (or hold it before you start dragging), drop on a slice.
- 🔄 **Conversions.** Images to PNG, JPEG, HEIC, AVIF, TIFF, GIF, BMP or PDF; PDF pages to images; Word, RTF and text to PDF and back.
- 🗜 **Compression.** Photos and videos reduced at one of three levels, PDF images optimized; nothing is written if there is nothing to gain.
- 🎬 **Videos.** Any video becomes a lighter `.mp4` that plays everywhere, the right way up. A small window shows the progress and the time left while you keep working.
- 📐 **Resize and crop.** Drop images on Resize and a screen opens: drag a frame over the preview to crop, freely or at 1:1, 4:3, 3:2 or 16:9, and type the final width or height. Images are never enlarged, and keep their format.
- 🕶 **Anonymization.** Strips EXIF, GPS location and camera data from photos, author and title from PDFs, while keeping photos the right way up.
- 🔎 **Searchable PDFs and text.** Adds an invisible OCR text layer to scans, or extracts the text of any document, with Apple's on-device Vision OCR.
- 📁 **Results stay where you work.** Output is written next to the original, never over it (`photo 2.jpeg` if needed), without opening Finder.
- 🪶 **Menu bar only.** No window, no Dock icon. A soft click marks each slice as you move across the wheel.
- 🚀 **Starts with your computer** if you turn it on in Settings.
- 🌍 **English and French.** Follows the system language, or the one you choose in Settings, without restarting.
- 🔔 **Tells you about new versions.** Once a day at most. On Windows, **Update** installs the new version and restarts Bergamote; elsewhere it opens the right download. Nothing installs without your click, and the check can be turned off in Settings.
- 🔒 **Private by design.** No account, no telemetry, and your files never leave your computer.

## The wheel

The slices adapt to the files you drag. A format macOS cannot write on your system is not offered.

| Wheel | Files | Slices |
|---|---|---|
| **Convert** (⇧) | Images | PNG · JPEG · HEIC · AVIF · TIFF · GIF · BMP · PDF |
| | PDF | Pages as PNG / JPEG / HEIC · TXT |
| | Word, RTF, text | PDF · DOCX · RTF · TXT |
| | Images and PDFs together | PDF (merged) · TXT |
| **Tools** (⌘) | Images | Compress · Resize · Anonymize · Searchable · Merge · Text |
| | PDF | Compress · Anonymize · Searchable · Merge · Text |
| | Videos | Compress |
| | Word, RTF, text | Text |

**Compress**, for images and videos, opens a second ring when you hover it: Light, **Medium** or
Strong. Drop the files on a level, or on the slice itself for Medium (the tinted one).

| Level | Longest side of a photo | Longest side of a video | A minute of 1080p video, about |
|---|---|---|---|
| Light | 3840 px | 1920 px | 48 MB |
| **Medium** | 2560 px | 1280 px | 20 MB |
| Strong | 1600 px | 854 px | 8 MB |

Videos come out as H.264 and AAC in an `.mp4`. Sideways phone footage is turned upright, HDR becomes
standard color, and the place and the device it was filmed with are not copied. A window shows the
progress; closing it cancels and leaves nothing behind.

**Resize** has no ready-made sizes: dropping images on it opens a screen.

- Drag the handles of the frame over the preview to crop, or its inside to move it. The frame is
  free, or held at 1:1, 4:3, 3:2 or 16:9 (9:16 in a portrait photo).
- Type the final width or height in pixels: the other follows. An image is never enlarged.
- **Create** writes `photo (1920x1080).jpg` next to the original, in the same format.
- With several images, the preview shows the first one and the same settings apply to all.

Keys can be changed in **Settings**, where you can also turn the click sound on or off.

### What each system can do

The slices come from the shared core; each app tells it what its system can convert, and the
slices it could not run are not offered.

| | macOS | Windows | Linux |
|---|---|---|---|
| Convert key / tools key | ⇧ / ⌘ | Shift / Ctrl | Shift / Ctrl |
| Images written | PNG, JPEG, HEIC, AVIF, TIFF, GIF, BMP | PNG, JPEG, TIFF, GIF, BMP | PNG, JPEG, WebP, TIFF, GIF, BMP |
| PDF pages to images | ✓ | ✓ | ✓ |
| Images and PDFs to one PDF | ✓ | ✓ | ✓ |
| Compress | images, videos, PDF | images, videos | images, videos (with FFmpeg) |
| Resize and crop | images | images | images |
| Anonymize | images, PDF | images, PDF | images, PDF |
| Text from PDF and Office files | ✓ | ✓ | ✓ |
| Text from images (OCR) | Vision | Windows OCR | Tesseract, if installed |
| Searchable PDF | ✓ | | with Tesseract |
| Word, RTF, text to PDF and back | ✓ | | |

On Windows, HEIC, WebP and AVIF files can be read when their Microsoft Store image extensions are
installed. Videos are read by the system itself: MP4 and MOV everywhere, plus AVI, WMV and MKV on
Windows; on Linux, everything FFmpeg knows.

## Download and install

**Requirements:** macOS 14 Sonoma or later, on Apple silicon or Intel; Windows 10 (1809) or later,
x64; or a Linux desktop with GTK 4 and an X11 session.

Every version is on the [Releases](https://github.com/LoanALLARD/Bergamote/releases/latest) page.
The packages are not signed yet, so each system asks for a confirmation the first time.

### Mac

1. Download **Bergamote-x.y.z-mac.dmg**, open it and drag **Bergamote** onto **Applications**.
2. Open it. Release builds are not notarized yet, so the first time macOS may refuse to open the
   app: go to **System Settings › Privacy & Security** and click **Open Anyway** (on older
   versions of macOS, right-click the app and choose **Open**).
3. The Bergamote icon appears in the menu bar. The first time the wheel saves a result, macOS asks you to
   allow a folder: choose your **home folder** once and every folder inside it is covered. You can
   revoke it in Settings.

To start Bergamote with your Mac, turn on **Start Bergamote at login** in Settings.

### Windows (preview)

1. Download **Bergamote-x.y.z-windows-x64-setup.exe** and run it. It installs for your user only,
   without administrator rights, and adds Bergamote to the Start menu. SmartScreen may ask you to
   confirm with **More info › Run anyway**.
2. Launch **Bergamote**: its icon appears in the notification area. Launching it again opens its
   settings, where starting with Windows can be turned on.

Prefer not to install anything? **Bergamote-x.y.z-windows-x64-portable.exe** is the same app as a
single file. To remove the installed app, use **Settings › Apps**.

### Linux (preview)

Download the `.deb` (Debian, Ubuntu 24.04 and later, Mint…) or the `.tar.gz` for other
distributions.

```bash
sudo apt install ./bergamote_0.2.0_amd64.deb     # Debian and Ubuntu
```

```bash
tar xzf bergamote-0.2.0-linux-x86_64.tar.gz && bergamote-0.2.0-linux-x86_64/install.sh   # elsewhere, into ~/.local
```

Launch **Bergamote** from your applications menu: its settings open, and its icon appears in the
tray on desktops that have one (KDE, Xfce, Cinnamon, GNOME with the AppIndicator extension).
Launching it again reopens the settings.

- **X11 only for now.** Wayland does not let an app watch the pointer globally, so the gesture
  needs an X11 session (choose "Xorg" on the login screen). The settings window says so when it
  detects Wayland.
- **OCR is optional.** Install `tesseract-ocr` (and `tesseract-ocr-fra` for French) to get text
  from images and searchable PDFs; without it those slices are not offered.
- **So is video.** Install `ffmpeg` to compress videos. The `.deb` brings both along by default.

### Updates

Once a day, Bergamote asks GitHub for the number of its latest version. When there is a newer one,
**Update to x.y.z** appears in the menu of its icon and in Settings:

- **Windows**, when Bergamote was installed with its setup program: one click downloads the new
  setup program, checks it against the fingerprint GitHub publishes, installs it and starts
  Bergamote again. Conversions in progress finish first, and your settings are kept.
- **Mac, Linux and the portable Windows app**: the download that suits your installation opens in
  your browser, and you install it over the current version (on the Mac, quit Bergamote first).

**Check now** and the switch for the daily check are in Settings.

The check came with version 0.2.0: from 0.1.0, install the latest version by hand once. The
one-click update on Windows comes with the version after 0.2.0; until then, it opens your browser there too.

### From source

All three apps need [Rust](https://rustup.rs) to build the shared core.

**Mac** (Xcode 16 or later):

```bash
git clone https://github.com/LoanALLARD/Bergamote.git
cd Bergamote
rustup target add aarch64-apple-darwin x86_64-apple-darwin
mac/scripts/make-app.sh      # builds the core, then mac/build/Bergamote.app (sandboxed, ad hoc signed)
open mac/build/Bergamote.app
```

For development, `swift run --package-path mac Bergamote` runs the app outside the sandbox, and
`mac/Package.swift` opens directly in Xcode. Run `mac/scripts/build-core.sh` again after changing
the core.

**Windows** (.NET 8 SDK):

```powershell
git clone https://github.com/LoanALLARD/Bergamote.git
cd Bergamote
dotnet run --project windows/Bergamote.Windows   # cargo builds the core automatically
```

**Linux** (GTK 4 development files, `libgtk-4-dev` on Debian and Ubuntu):

```bash
git clone https://github.com/LoanALLARD/Bergamote.git
cd Bergamote
cargo run --release --manifest-path linux/Cargo.toml
```

## Quick start

1. Launch Bergamote. Its icon appears in the menu bar (the notification area on Windows, the tray on Linux).
2. In Finder, Explorer or your file manager, start dragging an image or a PDF and keep the mouse button down.
3. Tap **⇧** for the conversion wheel, or **⌘** (**Ctrl** on Windows and Linux) for the tools wheel. You can also hold the key before you start dragging.
4. Drop the file on a slice. The result appears next to the original.

## How it works

```
core/      Rust: gesture state machine, wheel geometry, slice catalog, file naming,
           every text in English and French, click sound, update rules. C ABI in core/include.
mac/       Swift 6 menu bar app. Links the core as an XCFramework; conversions with
           ImageIO, AVFoundation, PDFKit, CoreText and Vision.
windows/   C# / .NET 8 notification-area app (WPF). Calls the core with P/Invoke;
           conversions with WIC, Windows.Media, Windows.Data.Pdf, Windows OCR, PDFsharp and PdfPig.
linux/     Rust app (GTK 4, X11) that uses the core as a crate; conversions in pure
           Rust (image, lopdf, hayro, pdf-extract), OCR through Tesseract, video through FFmpeg.
docs/      The website.
```

[SPEC.md](SPEC.md) is the working specification of the three apps.

- **One behaviour, three native apps.** Everything that decides *what* the wheel does lives in the
  shared core, so the apps open on the same gesture, offer the same slices, name files the same
  way, speak the same two languages and play the same click. Each app declares what its platform can convert, and the core
  hides the slices it could not run. File conversion itself stays native on each system.
- **Gesture detection.** A small state machine watches the mouse button, the drag and the
  modifier keys 20 times per second: the drag pasteboard on the Mac, the system drag threshold on
  Windows and Linux. On the Mac, App Nap is disabled while it runs so that detection stays instant when
  Bergamote is in the background. On Windows and Linux, the wheel opens invisible under the cursor
  and only appears once the drag brings files over it, so dragging text or a window never shows it.
- **Sandbox-friendly file access.** Dropping files on the wheel grants the sandboxed app access to
  exactly those files. Writing the result next to them needs one folder permission, asked once and
  stored as a security-scoped bookmark.
- **System frameworks only.** Conversions use ImageIO, AVFoundation, PDFKit, CoreText and AppKit, and
  OCR uses Vision: no bundled converters, no external services, a small universal binary.

## Privacy

Your files, their names and what you do with them are never sent anywhere. Conversions and text
recognition run on your computer, and Bergamote works offline.

The only connection is the update check: once a day at most, a request to
`api.github.com` for the latest release of Bergamote. It carries no identifier and nothing about you
or your files; like any website you visit, GitHub sees the address it comes from. Turn off
**Check for updates once a day** in Settings and Bergamote makes no connection at all, unless you
click **Check now**. On Windows, clicking **Update** also downloads the new version from GitHub.

On the Mac, this is enforced by macOS. The app has no network entitlement, so the process that reads
your files cannot connect, whatever its code does. The check runs in a separate component, in its
own sandbox, with the opposite rights: it can connect, but has no access to your files, and the app
hands it nothing. The Windows and Linux apps are not sandboxed and make that same request.

The only files Bergamote writes are the results you ask for, next to their originals. Its settings, including
folder permissions, live in `~/Library/Containers/com.example.bergamote/` and can be reviewed and
revoked in Settings.

## Development

```bash
cargo test --manifest-path core/Cargo.toml                       # shared core
swift test --package-path mac                                    # Mac: gesture, catalog and conversion tests
dotnet test windows/Bergamote.Core.Tests                         # .NET wrapper of the core (runs on Mac too)
dotnet test windows/Bergamote.sln                                # everything Windows, on Windows
cargo test --manifest-path linux/Cargo.toml                      # Linux conversions (pure Rust, run anywhere)
linux/scripts/docker.sh scripts/smoke-test.sh                    # Linux app: real drags and drops under Xvfb, in Docker
linux/scripts/docker.sh scripts/desktop-test.sh                  # Linux app in an XFCE session: started at login, drag from Thunar, tray icon
pwsh -File windows/scripts/smoke-test.ps1                        # Windows app: a real drag and drop and the settings, on Windows
swift mac/scripts/smoke-test.swift mac/.build/release/Bergamote  # Mac app: a real drag and drop (needs the accessibility permission)
```

Mac extras, from the `mac/` folder:

```bash
BERGAMOTE_SNAPSHOT_DIR=build/snapshots swift test     # also renders the wheels and the menu bar panel
swift scripts/make-samples.swift SampleDocs           # fictitious PDFs, scan, image, .docx and .txt to try
scripts/package-release.sh                            # universal .dmg and .zip for GitHub Releases
```

[CI](.github/workflows/ci.yml) runs on every push: core tests and lint, then build, tests and
package for each app. The Windows and Linux jobs also drive the packaged app like a person would:
drag a file, tap the key, drop it on a slice, and check the converted file. Pushing a `v*` tag runs
[release.yml](.github/workflows/release.yml), which publishes the installers (a `.dmg`, a Windows
setup program, a `.deb`) and their portable counterparts as a GitHub release.

The website is a single static page in [`docs/`](docs/), published with GitHub Pages from the
`main` branch. Preview it locally with `python3 -m http.server --directory docs`.

To debug the gesture on the Mac, launch with `open mac/build/Bergamote.app --args -wheel.debug YES` and follow
`/usr/bin/log stream --predicate 'subsystem == "com.example.bergamote"'`. With
`-wheel.demo conversion`, the wheel opens on its own after two seconds to test the display. With
`-update.currentVersion 0.0.1`, the app believes it is that version and offers the latest one. On
Windows and Linux, `BERGAMOTE_UPDATE_URL` replaces the address the update check asks.

## Roadmap

- Notarized, signed releases on the Mac and a signed Windows installer
- Updates installed in one click on the Mac too, once releases are notarized
- In the resize screen: a frame turned against the image (9:16 in a landscape photo), and a preview of each image of a batch
- GIF to and from MP4
- PDF compression on Windows and Linux, searchable PDFs on Windows
- A gesture that works under Wayland

## License

No license has been chosen yet. Until one is added, all rights are reserved by the author.
