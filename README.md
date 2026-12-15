<div align="center">
  <p>
    <h1>
      <a href="https://github.com/Netflate/LumineCapture">
        <img src="assets/hicolor/scalable/apps/lumine-capture.svg" alt="LumineCapture" width="64" />
      </a>
      <br />
      LumineCapture
    </h1>
    <h3>Fast, lightweight Wayland screenshot tool</h3>
  </p>
</div>
<div align="center">
    <h3>
    
[Features](#features) · [Usage](#usage) · [Installation](#installation) · [Performance](#speed-comparison-luminecapture-vs-flameshot-vs-spectacle) · [Roadmap](#roadmap-of-noticeable-features) · [Contributing](#ai-policy--contributing)
    </h3>
</div>

<div align="center">

![KDE Plasma](https://img.shields.io/badge/KDE_Plasma-supported-B483EF?logo=kde&logoColor=white&labelColor=1D1D2D) ![COSMIC](https://img.shields.io/badge/COSMIC-supported-B483EF?labelColor=1D1D2D) ![niri](https://img.shields.io/badge/niri-supported-B483EF?labelColor=1D1D2D) ![Umbriel](https://img.shields.io/badge/Umbriel-supported-B483EF?labelColor=1D1D2D) ![Hyprland](https://img.shields.io/badge/Hyprland-supported-B483EF?logo=hyprland&logoColor=white&labelColor=1D1D2D) ![GNOME](https://img.shields.io/badge/GNOME-supported-B483EF?logo=gnome&logoColor=white&labelColor=1D1D2D)

</div>

## Preview

![preview](https://github.com/user-attachments/assets/05a7bdd1-9d6d-416a-a52c-e184d4314433)

## Features
- **Speed.** Starts instantly. The project is built with a focus on speed and optimization and avoids heavy libraries. You can see the comparison with Flameshot & Spectacle with benchmarks [here](#speed-comparison-luminecapture-vs-flameshot-vs-spectacle).
- **Functionality.** :
  - OCR: fast text scanning, with the option to download and choose a specific model
  - Window selection: hover a window and click to capture it
  - Scrolling capture: select a region and scroll, the long screenshot is stitched as you go
  - Pin
  - Color picker
  - Basic annotations: pen, highlighter, line, arrow, rectangle, circle, numbered arrows, text, redact (blur or pixelate)
  - Editor for existing images: `lumine-capture --edit file.png`
  - Saving as PNG, WebP, AVIF or JPEG
- **Native on Wayland.**

<table>
<tr>
<td width="45%">

### Scrolling capture

- Select a region and press the scroll button in the toolbar, or start with `lumine-capture -S`
- Scroll: the frames are stitched while you scroll
- Works both vertically and horizontally
- Annotate the result in the editor, or finish it like any other screenshot

</td>
<td width="55%">
<video src="https://github.com/user-attachments/assets/36f11895-9eb7-4fbd-965e-1160af008933" controls muted></video>
</td>
</tr>
</table>


## Usage

LumineCapture supports different launch options, here is the most basic one:
### With GUI:
* `lumine-capture`  
   ╰─> Takes a screenshot of the whole workspace.

* `lumine-capture -m`  
   ╰─> Takes a screenshot of the monitor under the pointer.

* `lumine-capture -r`  
   ╰─> No editor and no annotations, just drag a region; the screenshot is taken as soon as you release the mouse button (by default it is both saved and copied).

* `lumine-capture -S`  
   ╰─> Scrolling capture: drag a region, then scroll the page, and the frames are stitched into one long screenshot.

* `lumine-capture -p`  
   ╰─> Color picker: click a pixel to copy its color as hex.

* `lumine-capture --edit file.png`  
   ╰─> Opens an existing image in the editor window instead of taking a screenshot (reads it from stdin without a file).

### without GUI : 
* `lumine-capture -f` (full workspace)  
* `lumine-capture -f -m` (current monitor)  
* `lumine-capture -w` (active window, on GNOME works only with [extension](#gnome))  

**Important:** by default every screenshot is also saved as a file and copied to the clipboard,
even if in the editor you only chose to copy or pin it. There are two ways to change that:

1. `-t <letters>` decides what happens to the screenshot for this launch, where the letters are:

    * `s` saves it to the screenshots folder, `~/Pictures/screenshots/<year-month>/` by default
    * `c` copies it to the clipboard
    * `p` pins it to the screen
    * `o` writes the PNG to stdout for piping to utilities and other tools
    * `r` copies the recognized text (or the picked color) to the primary selection (middle click). **It works only with `-r ocr` and `-p`**: screenshot ignores `r`, since vast majority of apps paste only text with the middle click

    The letters can be used in any order, even `scp`; they don't get in each other's way.
    A bare `-t` means nothing on its own, only what you pick in the editor.

2. `to` in the config does the same for every launch without `-t`, with the same letters:

    ```toml
    [general]
    to = "c"
    ```

    An empty value (`to = ""`) stops it from doing anything with the screenshot on its own.
    `-t` overrides it.

<details> <summary><b> In detail (lumine-capture -h) </b> </summary>

```text
lumine-capture [MODE] [OPTIONS]
lumine-capture --edit [FILE]
lumine-capture --ocr-daemon [serve|status|stop|calibrate]

Modes (without one, the editor opens):
  -f, --full           Capture the screen right away, no editor
  -w, --window         Capture the active window right away (KDE Plasma, COSMIC,
                       Hyprland, niri, and GNOME with the extension)
  -r, --region [ocr]   Drag a region, releasing the mouse immediately takes the shot.
                       With ocr, reads the text in it instead. Unlike OCR in the editor,
                       it doesn't show any scanning progress: it closes, and when the scan
                       finishes, shows a notification with the outcome.
                       Recommended to use with -t, see below
  -p, --pick           Click a pixel to copy its color as hex, no editor
  -S, --scroll         Start in scrolling capture: pick a region, scroll the page, and
                       the frames are stitched into one long image. Enter saves it,
                       Escape cancels
      --edit [FILE]    Open an image in the editor window instead of taking a shot,
                       reads it from stdin without FILE. The wheel scrolls it, Ctrl+wheel
                       zooms, the middle button drags it
                       For now this window editor mode is used to edit long pictures from
                       scrolling screenshots

Options:
  -m, --monitor        Only the monitor under the pointer (on GNOME needs the extension)
  -d, --delay <SECONDS>
                       Take the shot this long after the launch, e.g. -d 3 or -d 0.5
  -t, --to <LETTERS>   What to do with the shot: c copy, p pin, s save, o write the PNG
                       to stdout, in any order and mix, e.g. -t pc. Defaults to general.to
                       in the config. In the editor, Enter and a double click do this, and
                       any other finish adds it. A bare -t means nothing by default.
                       Only for -r ocr and --pick: r copies the text to the primary selection
                       (middle click). Screenshots ignore r, apps paste only text with the
                       middle click
  -o, --output <DIR>   Save the shot into this directory instead of the configured
                       one, creating it if needed; implies s in --to
  -F, --format <FORMAT>
                       Save and copy the shot as png, webp, avif or jpeg instead of
                       save.file_format in the config. The clipboard offers PNG too,
                       stdout stays PNG
  -n, --nonotify       Disable notifications for this launch
  -s, --speed          Print how long each startup step took to stderr
      --config <PATH>  Use this config file instead of the default location
      --print-default-config
                       Print the default config.toml and exit
  -h, --help           Print this help and exit
  -V, --version        Print the version and exit
```
</details>

## Keyboard shortcuts

### Local

<details>
    <summary>These shortcuts are available in the editor. All of them can be changed in the `[keys]` section of the config file. </summary>

|  Keys                                                                         |  Description                                                                   |
|---                                                                            |---                                                                             |
| <kbd>S</kbd>                                                                  | Set the Selection as the tool (choose or adjust the capture area)              |
| <kbd>V</kbd>                                                                  | Set the Pick as the tool (select, move and resize annotations)                 |
| <kbd>O</kbd>                                                                  | Set the OCR as the tool (recognize text, select it and copy)                   |
| <kbd>G</kbd>                                                                  | Set the Eyedropper as the tool (pick a color from the screen)                  |
| <kbd>T</kbd>                                                                  | Set the Text as the tool                                                       |
| <kbd>P</kbd>                                                                  | Set the Pen as the tool                                                        |
| <kbd>H</kbd>                                                                  | Set the Highlighter as the tool                                                |
| <kbd>D</kbd>                                                                  | Set the Line as the tool                                                       |
| <kbd>A</kbd>                                                                  | Set the Arrow as the tool                                                      |
| <kbd>R</kbd>                                                                  | Set the Rectangle as the tool                                                  |
| <kbd>C</kbd>                                                                  | Set the Circle as the tool                                                     |
| <kbd>N</kbd>                                                                  | Set the Numbered arrow as the tool                                             |
| <kbd>X</kbd>                                                                  | Set the Redact as the tool (blur || pixelate)                                  |
| <kbd>←</kbd>, <kbd>↓</kbd>, <kbd>↑</kbd>, <kbd>→</kbd>                        | Move the selection by 15 px                                                    |
| <kbd>Shift</kbd> + <kbd>←</kbd>, <kbd>↓</kbd>, <kbd>↑</kbd>, <kbd>→</kbd>     | Move the selection by 1 px                                                     |
| <kbd>Alt</kbd> + <kbd>←</kbd>, <kbd>↓</kbd>, <kbd>↑</kbd>, <kbd>→</kbd>       | Resize the selection by 15 px                                                  |
| <kbd>Alt</kbd> + <kbd>Shift</kbd> + <kbd>←</kbd>, <kbd>↓</kbd>, <kbd>↑</kbd>, <kbd>→</kbd> | Resize the selection by 1 px                                       |
| <kbd>Return</kbd>                                                             | Finish with `general.to` (copy and save by default)                            |
| <kbd>Ctrl</kbd> + <kbd>C</kbd>                                                | Copy to the clipboard and finish                                               |
| <kbd>Ctrl</kbd> + <kbd>S</kbd>                                                | Save as a file and finish                                                      |
| <kbd>Ctrl</kbd> + <kbd>P</kbd>                                                | Pin to the screen and finish                                                   |
| <kbd>Esc</kbd>                                                                | Quit without taking the screenshot                                             |
| <kbd>Ctrl</kbd> + <kbd>Z</kbd>                                                | Undo the last modification                                                     |
| <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Z</kbd>, <kbd>Ctrl</kbd> + <kbd>Y</kbd> | Redo the next modification                                                 |
| <kbd>Ctrl</kbd> + <kbd>A</kbd>                                                | Select the whole monitor under the cursor                                      |
| <kbd>Delete</kbd>, <kbd>Backspace</kbd>                                       | Delete the selected annotation                                                 |
| <kbd>Space</kbd>                                                              | Toggle the visibility of the toolbar and the settings panels                   |
| <kbd>M</kbd>                                                                  | Toggle the magnifier                                                           |
| <kbd>[</kbd>, <kbd>]</kbd>                                                    | Decrease / increase the size (width or font) of the current tool               |
| Double click on the selection                                                 | Finish with the default action, same as <kbd>Return</kbd>                      |
| <kbd>L</kbd>                                                                  | Select the last selected region again                                          |
| Mouse Wheel over a highlighted window or region                               | Switch between the window and the last region under the pointer                |
| Right Click                                                                   | Clear the selection                                                            |
| Mouse Wheel                                                                   | Change the tool's size (width or font)                                         |
| Hold <kbd>Shift</kbd> while drawing                                           | Straight line, snaps to horizontal or vertical (Pen, Highlighter, Line, Arrow) |

With the OCR tool active, <kbd>Return</kbd> and <kbd>Ctrl</kbd> + <kbd>C</kbd> copy the selected text, and <kbd>Ctrl</kbd> + <kbd>A</kbd> selects all recognized text. With the Eyedropper they copy the picked color.

</details>

### Global

* bind them in your bind settings, that's the only proper way on Wayland.
  * On KDE you can import few launch commands binds from [lumine-capture-shortcuts-kde.kksrc](docs/lumine-capture-shortcuts-kde.kksrc) in `System Settings -> Keyboard -> Shortcuts -> Import -> Custom Scheme`, but kde import feature is quite unstable.


## Installation

Packages are on the [releases page](https://github.com/Netflate/LumineCapture/releases/latest).

Packages are built for x86_64 & ARM64 (aarch64), except for Arch package, its x86_64 only.

**Fedora 43+**

From the [Copr repository](https://copr.fedorainfracloud.org/coprs/netflate/lumine-capture/)
```sh
sudo dnf copr enable netflate/lumine-capture
sudo dnf install lumine-capture
```
or a single package from the releases page:
```sh
sudo dnf install https://github.com/Netflate/LumineCapture/releases/download/v0.5.1/lumine-capture-0.5.1-1.$(uname -m).rpm
```

**Ubuntu 24.04+ / Debian 13+**
```sh
wget https://github.com/Netflate/LumineCapture/releases/download/v0.5.1/lumine-capture_0.5.1-1_$(dpkg --print-architecture).deb
sudo apt install ./lumine-capture_0.5.1-1_$(dpkg --print-architecture).deb
```

**Arch Linux**
```sh
curl -LO https://github.com/Netflate/LumineCapture/releases/download/v0.5.1/lumine-capture-0.5.1-1-x86_64.pkg.tar.zst
sudo pacman -U lumine-capture-0.5.1-1-x86_64.pkg.tar.zst
```
or build it yourself from the [PKGBUILD](packaging/arch/PKGBUILD) (the only way for ARM on arch):
```sh
git clone https://github.com/Netflate/LumineCapture && cd LumineCapture/packaging/arch && makepkg -si
```

**openSUSE Tumbleweed**
```sh
sudo zypper install lumine-capture
```

**aerynOS**
```sh
sudo moss pad lumine-capture
```

**NixOS / Flakes**
```sh
nix run github:Netflate/LumineCapture
```
Or add as a flake input to your configuration:
```nix
inputs.lumine-capture.url = "github:Netflate/LumineCapture";
```

### GNOME

Works fine out of the box. The packages also install an optional GNOME Shell extension (GNOME 45–51). The extension makes LumineCapture more reliable and adds a few features that can't be implemented without it.
After installing, don't forget to re-log first, then turn on *LumineCapture* in the Extensions app, or run:
```sh
gnome-extensions enable lumine-capture@netflate.github.io
```

<details> <summary>What the extension is for</summary>

- no recording dot in the top bar, which spawns when screenshotting and will appear in the final result
- `-w` (active window) and `-m` (monitor under the pointer)
- window selection in the editor
- pinned screenshots stay above other windows
- scrolling capture without maximizing the window (just in case, the default way works fine)
- no delay on one monitor when opening over the Activities overview with several monitors
</details>

## Speed Comparison (LumineCapture vs Flameshot vs Spectacle)
> every test ran on a dual-monitor setup, so each screenshot covered the whole workspace (both screens), which made every run a bit slower. Compare the tools with each other rather than looking at the absolute numbers.


### 1) In optimal conditions:
The measurement for each of the three started exactly one frame before the command execution, so the actual time is approximately 0.10 ms lower for each one. 
It's also important to note that the Spectacle measurement might be unfair. I decided to end the measurement exactly when the application is fully initialized and ready to use, and that's when the toolbar starts appearing, not immediately after the screen dims. This is because Spectacle hasn't loaded the toolbar by that point. The measurement ends at the frame when the toolbar animation starts

![first](https://github.com/user-attachments/assets/7648e73b-9d0f-41f6-84d0-12f127f3c84a)

### 2) In high CPU usage condition: 

![second](https://github.com/user-attachments/assets/8ea42674-09bd-437d-8bee-08865c5a211f)

### 3) Saving a full-workspace screenshot without a GUI (30 times):

| Command | Mean [ms] | Min [ms] | Max [ms] | Relative |
|:---|---:|---:|---:|---:|
| `LumineCapture` | 150.5 ± 51.9 | 111.0 | 280.9 | 1.00 |
| `Spectacle` | 576.1 ± 11.7 | 556.5 | 605.4 | 3.83 ± 1.32 |
| `Flameshot (daemon running)` | 737.9 ± 33.4 | 692.5 | 841.0 | 4.90 ± 1.71 |

Script: [`scripts/bench.sh`](scripts/bench.sh) 

## Config

The config lives at `~/.config/LumineCapture/config.toml`. It's written once, on the first launch, so options added in later versions don't appear in it and just use their defaults. To see every option with its default value:

```sh
lumine-capture --print-default-config
# or compare it with yours
diff <(lumine-capture --print-default-config) ~/.config/LumineCapture/config.toml
```

Deleting a line, or the whole file, brings back the default.

### Interface language

`[general] language` defaults to `"auto"`, which uses the system locale. Set it to
`"en"`, `"ru"`, or another language code to select an interface language explicitly.
English and Russian translations are embedded from `locales/`.

To add a language or override individual translations, create
`~/.config/LumineCapture/locales/<language>.toml` (or use `$XDG_CONFIG_HOME`
instead of `~/.config`). For example, `ru.toml` may contain:

```toml
[ocr]
scan_all = "Распознать весь текст"
```

Custom strings take precedence over embedded strings. Missing strings fall back to
custom English, embedded English, then the key itself. Locale variants such as
`zh_Hant_TW.UTF-8` use `zh-Hant-TW.toml`, then `zh-Hant.toml` and `zh.toml`.
Files are read at startup and never
modified by the application; restart after editing. Malformed files are ignored
and reported in the log. The interface language does not change the OCR model.

## AI policy & Contributing

Most of the code was written by hand, except for OCR, it's noticeably AI-assisted and planned to be improved & rewritten in the future. Otherwise, AI is used for research, debugging and finding gaps in optimization & speed.

Contributors are expected to take an equally responsible approach, more in [CONTRIBUTING.md](CONTRIBUTING.md).


## Acknowledgments

Scrolling capture is based on [#24](https://github.com/Netflate/LumineCapture/pull/24) by jswysnemc, the creator of mark-shot.

A lot of the reference for this project, including the layout of this README, was taken from [Spectacle](https://invent.kde.org/graphics/spectacle) and [Flameshot](https://github.com/flameshot-org/flameshot). Thanks to both projects and everyone who works on them.

OCR runs [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) PP-OCRv5 models through [ONNX Runtime](https://onnxruntime.ai), via [oar-ocr](https://github.com/GreatV/oar-ocr), whose releases also host the models.
The Hebrew recognizer is [Rivok/paddleocr-hebrew](https://huggingface.co/Rivok/paddleocr-hebrew) (Apache-2.0).

## Roadmap (of noticeable features)

- [ ] QR code scanning ([#12](https://github.com/Netflate/LumineCapture/issues/12))
- [ ] Themes, and a proper GUI to choose between them
- [ ] Screen recording
- [x] GNOME support ([#21](https://github.com/Netflate/LumineCapture/issues/21))
- [ ] On-screen translation
- [x] Scrolling screenshots

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

The bundled [Inter](https://github.com/rsms/inter) font is under the SIL Open Font License 1.1 ([LICENSE-OFL](assets/fonts/LICENSE-OFL.txt)).

Wayland protocol files in [protocols/](protocols) keep their own licenses, stated in each file.
