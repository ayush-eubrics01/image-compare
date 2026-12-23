# AI Image Compare

A small native viewer that shows an original image next to one or two AI-edited versions of it.
Written in Rust with [GPUI](https://gpui.rs). It only ever reads your images.

## Download

The [releases page](https://github.com/ayush-eubrics01/image-compare/releases) has a file for each
system:

- **Windows:** `.exe`, runs without installation.
- **macOS 12 or later:** `.dmg` for Intel and Apple silicon. Drag the application into Applications.
- **Ubuntu 22.04 or later, Debian 12 or later:** `.deb`, adds a menu entry.
- **Other Linux:** `.tar.gz`, to be unpacked into `/usr/local` or `~/.local`.

The files are not signed, so Windows and macOS warn on first start. On Windows choose "More info" and
"Run anyway". On macOS allow the application in System Settings, Privacy & Security.

To publish a new version, change `version` in `Cargo.toml`, run `cargo check`, commit, and push a tag
such as `v0.2.0`. GitHub then builds all files and creates the release.

## Build

You need [rustup](https://rustup.rs) (the right compiler version is picked up from
`rust-toolchain.toml`) and, on Debian/Ubuntu, these packages:

```sh
sudo apt install build-essential pkg-config libfontconfig-dev libxkbcommon-x11-dev
```

```sh
cargo build --release           # target/release/image-compare
cargo build --profile dist      # target/dist/image-compare: 28 instead of 36 MB, takes minutes
cargo test
```

## Launch

```sh
./target/dist/image-compare
```

It needs a Wayland or X11 session with Vulkan or OpenGL, and a desktop portal for the folder
dialog (`xdg-desktop-portal`, present on all common desktops).

## Use

1. Click **Originals** and **Edits** in the toolbar to choose the two folders. They are
   remembered. Subfolders are not searched.
2. Move through the originals. The best matching edits appear next to each one, with the
   confidence of the match behind the filename.
3. Click a filename to show a different file in that panel. For the original this is a list to
   jump to any photo; for edits it is the edits folder, best match first.

| Key           | Action                                                              |
|---------------|---------------------------------------------------------------------|
| `←` / `→`     | Previous / next original                                            |
| `2` / `3`     | Two or three images side by side                                    |
| `R`           | Read the images again, forget files picked by hand for this photo   |
| `Esc`         | Close the list or the settings                                      |

JPEG, PNG, WebP, GIF, BMP and Canon CR2 are supported. Animations show their first frame. For CR2
files the JPEG that the camera stored in the file is shown, not the raw data itself.

## How matching works

Names are compared without extension, upper/lower case, separators, zero padding and common edit
suffixes (`edited`, `final`, `ai`, `upscaled`, `v2`, ...). Each candidate gets a confidence:

| Confidence | Meaning                                                    | `photo_001.jpg` and ...    |
|------------|------------------------------------------------------------|----------------------------|
| 100        | Same name                                                  | `photo_001.png`            |
| 90-99      | Same name apart from edit suffixes                         | `photo-001_final_v2.jpg`   |
| 75-89      | Starts with the whole original name                        | `photo_001_sunset.jpg`     |
| 50-90      | One name contains the other, or they differ by typos       | `ComfyUI_00012_photo_001.png` |
| 60-75      | The first *prefix length* characters agree                 |                            |

Numbers identify a photo: when they differ (`photo_001`, `photo_002`) the confidence never exceeds
40, no matter how similar the rest is or what the prefix length says.

**Settings** has the two knobs:

- **Prefix length** (default 8, 0 = off): how many leading characters make two files belong
  together. Such matches are only used when there is no better one.
- **Minimum confidence** (default 50%): candidates below it are not shown; the panel says
  "No matching image found" and offers to choose a file.

Settings are stored in `~/.config/image-compare/settings`, a plain `key=value` file.

## How it stays small

- Images are decoded in the background, at most three at a time, straight to the size they are
  shown at. Only the current, next and previous photo are kept.
- Nothing runs while nothing happens: no timers, no polling, no folder watching.

Measured with 24 megapixel JPEGs, three panels, 1280×800 window, Intel Iris Xe, GNOME on Wayland:

|                                    |                                     |
|------------------------------------|-------------------------------------|
| CPU while idle                     | 0.0 s in 4 s                        |
| Memory after 380 image switches    | 124 MB resident (52 MB private), constant |
| Peak while decoding                | about 340 MB                        |
| Switching to the next photo        | about 20 ms (two panels, software rendering) |
| Matching against 10,000 files      | 3-18 ms per photo                   |

## Code

| File              | Contents                                            |
|-------------------|-----------------------------------------------------|
| `main.rs`         | Window and key bindings                             |
| `app.rs`          | State: folders, selection, which images are loaded  |
| `ui.rs`           | Everything that is drawn                            |
| `matcher.rs`      | Filename matching                                   |
| `image_loader.rs` | Decoding, rotation, scaling                         |
| `filesystem.rs`   | Folder scanning                                     |
| `settings.rs`     | Settings file                                       |

Dependencies: `gpui` and `gpui_platform` (window, drawing, folder dialog), `image` (decoding,
already part of GPUI) and `fast_image_resize` (15 times faster scaling than `image`).

## Limitations

- Embedded color profiles are ignored. A Display P3 photo next to an sRGB edit can therefore show
  a color difference that is not in the files.
- HEIC, AVIF, TIFF and raw files other than CR2 are not listed.
- On Ubuntu 22.04 without a graphics card, the window can stay black on X11. Starting the application
  with `VK_ICD_FILENAMES=/dev/null image-compare` uses OpenGL instead.
- Images above 512 MB decoded (about 170 megapixels) are refused.
- There is no zoom; images always fit the panel.
- Developed on Linux. On Windows and macOS only starting and showing images is tested, automatically.
