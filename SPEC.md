# Bergamote: cross-platform specification

Working specification for the Mac, Windows and Linux versions. It states what each part must do
and how it is verified; the README stays the user-facing document.

## 1. Product

Drag files, tap a modifier key (or hold it before dragging), drop them on a slice of the wheel that
opens under the cursor. The result is written next to the original, never over it. The app has no
main window: it lives in the menu bar (Mac), the notification area (Windows) or the tray (Linux).

The three apps must behave the same wherever the platform allows it: same gesture, same slices
for the same files, same output names, same texts, same click sound.

## 2. Architecture

```
core/      Rust library. Everything that decides what the wheel does.
mac/       Swift app. Links the core as a static library (XCFramework).
windows/   C# app (WPF). Calls the core as a DLL (P/Invoke).
linux/     Rust app (GTK 4, X11). Uses the core as a crate. Conversions in pure Rust.
```

Rule: a decision that must be identical on the three systems belongs to the core. Anything that
touches the operating system (input, windows, file conversion engines, settings storage, login
items) stays in the app, written with the platform's native tools.

### 2.1 Core (Rust)

| Module | Responsibility |
|---|---|
| `detector` | Gesture state machine fed with samples (button, drag generation, modifiers). |
| `geometry` | Slice under a point, centre angle of a slice; the choices of a slice's second ring. |
| `catalog` | Slices for a wheel, a set of files and what the platform can do; the choices of each slice. |
| `sizing` | The resize screen: the crop frame (what the pointer grabs, how a handle moves it, fixed ratios), the area kept and the final size, to the pixel. |
| `naming` | `name.ext`, then `name 2.ext`…: never overwrites. |
| `summary` | Texts: files summary, result message, byte counts, progress and time left, what was saved. |
| `i18n` | Languages (French, English), language resolution, every shared text. |
| `video` | Size and bitrates of a compressed video for each level, or nothing to gain. |
| `sound` | The click, synthesised as a WAV. |
| `update` | When to check for a new version, how to read GitHub's answer, whether to offer it and at which address. Never connects. |
| `ffi` | C ABI (`core/include/bergamote_core.h`): strings in UTF-8, rich values in JSON. |

Platform abilities, declared by each app in the catalog request:

- `writable`: image formats the app can write.
- `readable`, `videos` (optional): image and video formats the app can read. A file it cannot read gets
  no wheel. On the Mac, the app itself only calls a video what AVFoundation can open.
- `capabilities` (optional, all when absent): `convert_images`, `render_pages`, `text_to_pdf`,
  `convert_text`, `extract_text`, `ocr`, `make_searchable`, `compress`, `compress_pdf`,
  `compress_video`, `strip_metadata`, `merge_pdf`, `resize`.
  - Extracting text from images needs `ocr`.
  - Compressing a PDF needs `compress_pdf`, a video `compress_video`.

Choices (the second ring):

- A slice may carry choices. Hovering it opens a second ring around the wheel, over the slice,
  with one sector per choice; dropping on a choice runs the slice with it, dropping on the slice
  itself runs its default choice, which is tinted while no other choice is aimed at.
- The ring always covers the angle of its slice, each choice being at least 30° wide. Leaving its
  arc, or the wheel, closes it. The hit test and the angles come from the core, so the three
  apps agree on what the cursor aims at.
- The choices and their parameters come from the catalog, in the current language:
  - Compress, images only: Light (quality 80, longest side 3840 px), Medium (60, 2560 px, the
    default and the former fixed setting), Strong (40, 1600 px). A PDF has no levels. Videos have
    the same three levels, described below.

Videos:

- Compress is the only slice for videos, alone or together with images; the conversion wheel does not
  open for them. With a PDF or a document among the files, there is no slice at all.
- The result is H.264 and AAC in an MP4, at the level chosen: Light (longest side 1920 px, 0.100 bit
  per pixel and frame, sound at 160 kbit/s), Medium (1280 px, 0.090, 128), Strong (854 px, 0.080, 96).
  Above 30 frames per second the bitrate grows with the square root of the rate. Sides are even and
  never larger than the original; mono sound gets half the sound bitrate.
- No file when the result would weigh more than nine tenths of the original: computed beforehand from
  the bitrates, then checked on the encoded file, since encoders do not always hold the bitrate.
- The Windows encoder needs a few seconds to settle: on a clip under 15 seconds, a file more than 15 %
  over the bitrate is encoded again with the bitrate corrected in proportion, twice at most. Its first
  frames keep a floor all the same: 1.5 seconds of 720p cost about 3.8 Mbit/s for 2.6 asked. Measured on
  a runner, the bitrate is held within 15 % from 4.5 seconds on, and within 5 % from 12.
- Rotation is applied to the pixels, HDR (HLG, PQ) becomes BT.709 on the Mac and on Linux, the frame
  rate is kept, and no metadata is copied. Only the first video track and the first enabled sound track are kept.
- The video is encoded aside (temporary folder of the app; hidden file next to the original on
  Linux), then takes its final name once complete: `clip (compressed).mp4`.
- The wheel closes and a small window takes over, without taking the keyboard: title, bar, percentage,
  time left (after 3 seconds and 2 %), Cancel. Several files follow each other in one window, each
  counting for its size. Cancelling, or closing the window, drops the file in progress and keeps the
  ones already made. The result and what was saved ("184 MB → 41 MB") stay for 5 seconds; an error
  stays until it is closed.
- Engines: AVFoundation (reader and writer) on the Mac; `Windows.Media.Editing` on Windows; `ffmpeg` and
  `ffprobe` on Linux, when installed with an H.264 encoder.

The resize screen:

- Resize (images only) has no ready-made sizes. Dropping images on it closes the wheel and opens a
  window: a preview of the first image under a crop frame, the ratio of the frame (free, 1:1, 4:3,
  3:2, 16:9), the final width and height in pixels, Reset, Cancel and Create.
- The frame has eight handles and can be moved by its inside. It stays in the image and is never
  smaller than 16 px. With a ratio, a corner moves from the opposite corner, an edge from the
  opposite edge while staying centred on the other axis; choosing a ratio takes the largest
  centred frame. The ratio follows the image: 16:9 gives 9:16 in a portrait photo.
- Width and height are linked: typing one sets the other from the frame. An image is never
  enlarged: a size beyond the frame comes back to the size of the frame.
- Create writes one file per image, cropped then scaled, in the format and with the extension of
  the original when the app can write it, otherwise PNG (with transparency) or JPEG. The EXIF
  orientation is applied to the pixels. The name gets the final size: `photo (1920x1080).jpg`.
  An image the settings would leave unchanged produces no file.
- Several images: the preview shows the first, and the same settings apply to all. A free frame
  keeps the same fractions of each image; with a ratio, each image gets that ratio, the frame
  being widened around the same centre when the image has another shape. The typed side (width
  or height) gets the same value in every image, never beyond its frame.
- The result is shown in the window, which closes once the files are created; after a failure it
  stays open. The frame, the handle under the pointer, the area kept and the final size all come
  from the core: the apps only draw and pass on the mouse and the keyboard.

Languages:

- `fr` and `en`. The stored preference is `system`, `fr` or `en`.
- `system` resolves from the OS locale: French when it starts with `fr`, English otherwise.
- The core holds the current language. Slice titles, centre texts and every shared interface text
  (`bgm_text(key)`) follow it. Byte counts follow it too (`39,7 Mo` / `39.7 MB`).
- Pure functions take the language as a parameter; only the C ABI reads the global.

### 2.2 Apps

| | Mac | Windows | Linux |
|---|---|---|---|
| Presence | Menu bar extra | Notification area icon | Tray icon (StatusNotifierItem) and settings window |
| Convert key / tools key | ⇧ / ⌘ | Shift / Ctrl | Shift / Ctrl |
| Gesture source | Drag pasteboard change count | Cursor beyond drag threshold | Cursor beyond drag threshold (X11) |
| Files known | At open (pasteboard) | When the drag enters the wheel | When the drag enters the wheel |
| Images | ImageIO | WIC | `image` crate |
| Videos | AVFoundation | Windows.Media.Editing | FFmpeg, when installed |
| PDF render / text | PDFKit | Windows.Data.Pdf / PdfPig | `hayro` / `pdf-extract` |
| PDF write | PDFKit | PDFsharp | `lopdf` |
| OCR | Vision | Windows.Media.Ocr | Tesseract, when installed |
| Settings | UserDefaults | `%APPDATA%\Bergamote\settings.json` | `~/.config/bergamote/settings.json` |
| Update check | XPC service in the app bundle (`BergamoteUpdateService`), the only part with a network entitlement | `HttpClient` | `ureq`, on a background thread |
| Start at login | `SMAppService.mainApp` | `HKCU\…\Run` | `~/.config/autostart/bergamote.desktop` |

On Windows and Linux the wheel opens invisible under the cursor and appears once a drag carrying
files enters it; a drag without files never shows it. Drops are always copies.

Linux specifics:

- X11 sessions. Under Wayland the app runs through XWayland and says in its settings window that
  the gesture needs an X11 session: Wayland does not let an app watch the pointer globally.
- Launching the app again opens the settings window; `--background` starts without it (login);
  `--autostart on|off` sets start at login from a script.
- The wheel is an override-redirect window positioned through X11; without a compositor it is
  shown directly with the common slices.

### 2.3 Updates

- One request, `GET api.github.com/repos/LoanALLARD/Bergamote/releases/latest`, with no identifier.
  It is due at start-up and then every hour, but leaves only when the last answer is 24 hours old;
  without an answer, the next hour tries again. Drafts and prereleases are never returned.
- From the answer, the core keeps a well-formed version number and an address under
  `https://github.com/LoanALLARD/Bergamote/releases/`; anything else is refused. The address is the
  file that suits the installation (Mac disk image; Windows setup program, or portable executable
  when the app has no uninstaller beside it; `.deb` when the app runs from `/usr/bin`, otherwise the
  archive), or the release page when that file is missing.
- A version is offered when it is newer than the running one. It is remembered in the settings, so
  it is still offered after a restart or offline, until it is installed. The address is checked
  again when it is read back. With the address of a file come its size and its SHA-256, as GitHub
  publishes them.
- "Update to x.y.z" appears in the icon's menu and in the settings. It opens the address in the
  browser, except on Windows when the app was installed by its setup program.
- One click on Windows: the setup program is downloaded to `%LOCALAPPDATA%\Bergamote\updates` under a
  temporary name, and only becomes executable if its SHA-256 matches; longer than announced,
  altered, truncated or stalled for 60 seconds, it is deleted. The app waits for conversions in
  progress, runs it with `/SILENT /RELAUNCH=1` and quits; the setup program replaces the app and
  starts it with `--updated`, which announces the new version. Any failure leaves the app running and
  the button opens the browser until the next check. The fingerprint proves the file is the one
  published on GitHub; it is not a signature by the author.
- "Check now" in the settings works whatever the daily setting. A failed check is shown only when
  it was asked for.
- Mac: the app keeps no network entitlement. The service has its own sandbox with
  `com.apple.security.network.client` and no file access; it takes no argument, so the app cannot
  pass it anything. Outside a bundle (`swift run`) there is no service and no check.

## 3. Settings (all platforms)

| Setting | Values | Default |
|---|---|---|
| Wheel enabled | on / off | on |
| Conversion key | platform modifiers | Shift |
| Tools key | platform modifiers | ⌘ on Mac, Ctrl elsewhere |
| Click sound | on / off | on |
| Start at login | on / off | off |
| Language | System / Français / English | System |
| Check for updates once a day | on / off | on |

Changing the language applies immediately, without restarting.

## 4. Build pipelines

- `ci.yml`, on every push and pull request:
  - **core**: tests and clippy (Linux).
  - **mac**: universal core, Swift tests, a drag and drop on the runner's desktop, universal `.zip`.
  - **windows**: .NET tests (core wrapper and conversions), self-contained `Bergamote.exe`, then
    a drag and drop on the runner's desktop (`windows/scripts/smoke-test.ps1`).
  - **linux**: tests, clippy, drags and drops under Xvfb (`linux/scripts/smoke-test.sh`), release
    build, `.deb` and `.tar.gz`.
- `release.yml`, on a `v*` tag: the same builds, then a GitHub release carrying a Mac disk image
  and zip, a Windows setup program (built with Inno Setup, installed and uninstalled in CI) and a
  portable executable, a `.deb` and a `.tar.gz`, with their checksums.
- A failing step repeats its telling lines as an annotation (`.github/scripts/run.sh`).

## 5. Verification

| What | How |
|---|---|
| Core behaviour | `cargo test` in `core/` |
| Same behaviour through each binding | Swift tests, .NET tests |
| Mac conversions and rendering | Swift tests, snapshot tests |
| Windows conversions | .NET tests on a Windows runner |
| Videos | The same sample on the three systems, `tests/media/portrait.mov` (1.5 s, rotated like phone footage, red above blue, with sound and a location): size, orientation, colours, sound, no location left, nothing to gain the second time, cancellation, broken file |
| Windows app | On a Windows runner: start-up, simulated drag, Shift, drop on a slice, converted file; a drop on Resize, a width typed in the resize screen through UI Automation, resized file; the resize screen built and driven in a .NET test; settings through UI Automation, start at login (Run entry written, then executed as a sign-in would), language switch; installation, one-click update to a version 9.9.9 built for the test, uninstallation (`installer-test.ps1`); a newer version announced by a local stand-in for GitHub, offered in the settings, still offered after a restart without a second request |
| Linux conversions | `cargo test` in `linux/` (pure Rust, any OS) |
| Linux app | Docker with Xvfb: gesture, both wheels, drops from a test source and from a real file manager, a drop on Resize then, in the resize screen, a handle of the frame dragged and a width typed, settings, start at login, language switch, a newer version announced by a local stand-in for GitHub whose download opens in a stand-in browser (`smoke-test.sh`, also run without a compositor by hand); and in a full XFCE session: opening the session starts the app from its autostart entry, drag from Thunar, tray icon registered with the panel (`desktop-test.sh`) |
| Mac app | Swift tests, snapshots of every screen in both languages, of the resize screen and of an offered update, the update logic with prepared answers (the XPC service itself is tried by hand, against GitHub), and on the macOS runner a simulated drag, Shift, drop on a slice and converted file (`mac/scripts/smoke-test.swift`; it needs the accessibility permission) |

## 6. Out of scope for now

Signed and notarised packages, updates installed by the app itself on the Mac and Linux, PDF compression and searchable PDFs on Windows, text-to-PDF outside
the Mac, a native Wayland gesture, enlarging an image, a frame turned against the image (9:16 in a
landscape photo), a preview of each image of a batch, video conversions (GIF, other
formats), trimming.
