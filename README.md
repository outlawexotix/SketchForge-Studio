<p align="center">
  <img src="assets/banner.png" alt="SketchForge Studio — Native Rust Digital Illustration & 2D FlipBook Studio" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/outlawexotix/SketchForge-Studio/releases/latest">
    <img src="https://img.shields.io/badge/Release-v1.2.1-2dd4bf?style=for-the-badge&logo=github" alt="Latest Release" />
  </a>
  <img src="https://img.shields.io/badge/Platform-Windows%20x64%20Native-0891b2?style=for-the-badge&logo=windows" alt="Windows x64 Native" />
  <img src="https://img.shields.io/badge/Built%20With-Rust%20%2B%20egui-f97316?style=for-the-badge&logo=rust" alt="Rust + egui" />
  <img src="https://img.shields.io/badge/Tests-93%2F93%20Passing-22c55e?style=for-the-badge" alt="93/93 Unit Tests Passing" />
  <img src="https://img.shields.io/badge/MCP-23%20Native%20Tools-6366f1?style=for-the-badge" alt="23 MCP Tools" />
  <img src="https://img.shields.io/badge/License-MIT-64748b?style=for-the-badge" alt="MIT License" />
</p>

---

**SketchForge Studio** is a **100% native, zero-dependency Windows desktop illustration, painting, and 2D FlipBook animation studio** written in Rust (`eframe`/`egui` GPU rendering) — no browser, no Electron, no WebView, and no runtime dependencies.

It combines a full procedural brush & compositing engine with **native Win32 Windows Ink (`WM_POINTER`) stylus pressure/tilt**, **9 live non-destructive Special FX layers**, a **native plugin system**, and an **embedded Model Context Protocol (MCP) JSON-RPC 2.0 server** built directly into the same executable.

---

## Download & Install

### Option 1: Windows Installer (Recommended)
Download the latest self-contained Windows Setup Wizard from the **[GitHub Releases page](https://github.com/outlawexotix/SketchForge-Studio/releases/latest)**:

- **[Download `SketchForgeStudio-1.2.1-Setup.exe`](https://github.com/outlawexotix/SketchForge-Studio/releases/download/v1.2.1/SketchForgeStudio-1.2.1-Setup.exe)** (~14.6 MB)

1. Run `SketchForgeStudio-1.2.1-Setup.exe` (no administrator/UAC elevation required — installs per-user to `%LOCALAPPDATA%\Programs\SketchForge Studio` by default, or choose any custom folder).
2. Choose your options:
   - Desktop & Start Menu shortcuts (with branded icon)
   - 3 bundled plugins (*Comic Panels*, *Neon Outline + Glow*, *Vintage Vignette*)
   - Windows Installed Apps (Add/Remove Programs) registration + standalone `Uninstall.exe`
   - `.sfb` & `.skba` project file associations
3. Click **Install Now** and launch **SketchForge Studio**.
4. **Built-in Auto-Updater:** Open **Help → Check for Updates...** (or enable automatic startup checks in **Preferences → General**) to check GitHub Releases, review release notes, download the latest installer with live progress, silently install, and relaunch automatically.

**Silent / Unattended CLI install & uninstall:**
```powershell
# Silent install to default directory
.\SketchForgeStudio-1.2.1-Setup.exe --silent

# Silent install to custom directory
.\SketchForgeStudio-1.2.1-Setup.exe --silent --dir "D:\Apps\SketchForge Studio"

# Uninstall cleanly
"$env:LOCALAPPDATA\Programs\SketchForge Studio\Uninstall.exe" --uninstall "$env:LOCALAPPDATA\Programs\SketchForge Studio"
```

### Option 2: Portable Binary
Download `sketchforge_native.exe` directly from **[Releases](https://github.com/outlawexotix/SketchForge-Studio/releases/latest)** and run it anywhere — no installation required.

### Option 3: Build from Source (Rust 1.80+ / Windows x64)
```powershell
git clone https://github.com/outlawexotix/SketchForge-Studio.git
cd SketchForge-Studio

# Run the full 82-test unit suite
cargo test

# Build the optimized standalone app (embeds branded Windows PE icon via build.rs)
cargo build --release --bin sketchforge_native

# (Optional) Build the self-contained Windows Setup installer
cargo build --release --bin sketchforge_setup
```
Built binaries are output to `target\release\sketchforge_native.exe` and `target\release\sketchforge_setup.exe`.

---

## Key Features

### Native Win32 Stylus & Pen Support
- Direct Win32 `WM_POINTER` / `GetPointerPenInfo` integration on the native window HWND (`src/platform/win_pen.rs`):
  - Hardware **Pressure** (`0–1024`), **Tilt X / Tilt Y** (`-90°..+90°`), **Barrel Rotation** (`0–359°`), **Barrel Button**, and **Inverted Eraser** detection (`PEN_FLAG_INVERTED | PEN_FLAG_ERASER`).
- **Stylus & Pen Calibration (`Preferences → Stylus & Pen`):**
  - **Pressure Offset** (`-0.5..+0.5`), **Pressure Responsiveness Curve**, **Min/Max Pressure Clamp**, **Tilt Sensitivity**, **Auto-Eraser on Invert**, optional **Mouse Velocity Pressure**, live telemetry HUD, interactive response curve graph, and test scratch pad.

### 9 Non-Destructive Special FX Layers
Stack live effect layers anywhere in the layer hierarchy, blend or clip them to artwork below, tweak parameters in real time inside the **Live Special FX Inspector**, or click **Rasterize FX Layer** to bake into pixels:

| Special FX Layer | Capabilities |
|---|---|
| **Extract Outline** | RGB + Luminance + Alpha Sobel edge extraction, threshold, thickness, ink color, *Line-Art Only* (on paper) or *Overlay on Artwork* |
| **Glow / Bloom** | Separable Gaussian bright-pass outer or inner glow with radius, intensity, threshold, and custom color tint |
| **Particle FX** | Deterministic seeded emitter (*Sparks, Embers, Snowflakes, Starlight, Rain, Dust Motes*) with count, size, angle, speed, and automatic FlipBook frame animation |
| **Drop Shadow** | Offset X/Y, blur radius, color, and opacity |
| **Chromatic Aberration** | Directional RGB channel split + optional scanline glitch jitter |
| **Halftone / Screen Tone** | Luminance-driven dot, line, or cross comic halftone with cell size, angle, and ink color |
| **Blur** | Separable Gaussian, directional Motion Blur, or Radial Zoom Blur |
| **Pixelate / Mosaic** | Live mosaic block grid |
| **Emboss** | Directional 3D lighting emboss with angle, strength, and height |

### Brush Engine, Guides & Symmetry
- **86 factory brushes** across **17 brush sets** (*Basic, Classic, Texture Essentials, Synthetic Paint, Traditional, Texture, Shape, Splatter, Glow, Smudge, Designer, Artist, Pastel, Colorless, Fine Art, Half Tone, Markers*) + **18 procedural stamp & paper textures** + **9 DIY brush archetypes** + `.skbrushes` pack import/export. Search the library by name, set, or brush type; distinct vector previews identify each brush at a glance.
- **Steady Stroke** smoothing and **Predictive Stroke** shape snapping (*Line, Ellipse, Triangle, Quad, K-Curve*).
- **Symmetry:** Vertical, Horizontal, Quadrant, Radial (`2–16` sectors + Kaleidoscope), and Free Axis.
- **Drawing Guides:** Straight Ruler (with `15°` angle snap), Ellipse Guide, Curved B-Spline Ruler, **3 switchable French Curves**, and **1-Point / 2-Point / 3-Point / Fisheye Perspective Guides**.
- **Draw Styles:** Freehand, Line, Polyline, Rectangle, Oval.

### Layers, Blend Modes, Fills, Selections & Warp
- **25 Blend Modes:** *Normal, Multiply, Add, Screen, Overlay, Darken, Lighten, Color Burn, Color Dodge, Linear Burn, Soft Light, Hard Light, Vivid Light, Linear Light, Pin Light, Hard Mix, Difference, Exclusion, Hue, Saturation, Color, Luminosity, Glow, Soft Glow, Replace*.
- **Full Layer Stack Control:** Drag-and-drop `☰` reordering, per-row `▲`/`▼` buttons, Top/Up/Down/Bottom, **Import Image as Layer** (toolbar `+ Image`, menu, or drag-and-drop onto canvas), Layer Groups, Text Layers, Clipping Masks, Alpha / Inverse-Alpha Masks, Lock Layer, Lock Transparency, 8 Color Labels, Merge Down, Flatten, and Free Transform (`Move`). Layer rows use distinct vector icons for raster, group, text, background, and effect layers. Save and restore named selections from the Edit menu; selection masks are stored in the project.
- **Fills & Selections:** Scanline Flood Fill (tolerance + sample current/all layers), Solid / Linear / Radial multi-stop Gradients, Lasso Fill, Rectangle / Lasso / Polygonal Lasso / Magic Wand selections (Replace/Add/Subtract, Invert, Marching Ants), Interactive Crop, and **4-Corner Homography Perspective Warp**.

### Color Studio, Live Adjustments & 2D FlipBook Animation
- **Color Studio:** Color Wheel + SL controls, HSL / HSV / RGB / CMYK / Hex sliders, **5 Color Harmonies**, Color Randomizer, color history, 4 built-in `.skcolors` palettes + import/export, and **Reference Image Loader + k-means Palette Extractor & Eyedropper**. Assign palette swatches the Base, Shadow, Highlight, or Accent role using their context menu; roles persist in `.skcolors` files.
- **Live Image Adjustments:** Brightness/Contrast, Hue/Saturation/Lightness (+ Colorize Grayscale), Color Balance (CMY/RGB), Grayscale, and Invert.
- **FlipBook Animation:** Up to **1,000 frames**, configurable FPS (`1–60`), Foreground/Midground/Background tracks with independent preview visibility, loop or ping-pong playback, customizable previous/next **Onion-Skin Ghosting**, and image-sequence import. In the timeline, select **Frame Hold & Tag** to set how many ticks a frame stays visible, add a text tag, or toggle the keyframe marker. At 24 FPS, a hold of three ticks lasts 125 ms. Tags, markers, holds, track visibility, and playback mode are saved with the animation.
- **Animation export:** Export **Animated GIF89a**, a PNG sequence, a `.skba` animation, or a **Sprite Sheet**. The sprite sheet puts frames in timeline order, left to right and top to bottom, and writes a matching JSON file with the atlas size, FPS, loop setting, and each frame's zero-based index, pixel rectangle, hold, duration in milliseconds, tag, and keyframe marker. Use a new filename for the PNG/JSON pair. A single atlas supports up to 8,192 pixels per side and 128 MiB of RGBA data.
- **File I/O & Recovery:** Native `.sfb.json` layered projects, **Layered PSD** read/write, Baseline RGBA **TIFF** (+ post-save verification), PNG, JPEG (quality slider), BMP, idle **Disk Auto-Save** (`0.5s`/`5s`/`20s`/`60s`) with crash recovery, named version snapshots, Preferences backup/restore, and Action Macro recording/playback. **File → Validate Document** reports structural and animation-track issues before export.
- **Workspace Ergonomics:** Corner **Lagoon** radial marking menu, draggable **Brush Puck** & **Color Puck**, Auto-Hide UI, Fullscreen, Presentation Mode, and customizable Hotkeys.

---

## Native Plugin System

SketchForge Studio automatically discovers plugins from `./plugins` and `%LOCALAPPDATA%\SketchForgeNative\plugins` (live enable/disable/reload in **Plugins → Plugin Manager**).

Plugins are simple `plugin.json` manifests supporting declarative FX chains, 3×3/5×5 convolution kernels, 4×5 color matrices, procedural canvas generators, brush/palette packs, or external stdio process plugins (Python, Rust, C#, etc.). SketchForge summarizes each plugin's declared capabilities, asks for session approval before launching an external command, and stages edits for Apply/Discard review before changing the document:

```json
{
  "id": "neon-outline-glow",
  "name": "Neon Outline + Glow",
  "version": "1.0.0",
  "author": "SketchForge Studio",
  "description": "Adds a cyan Extract Outline FX layer paired with an outer Glow bloom.",
  "kind": "FilterChain",
  "enabled": true,
  "actions": [
    {
      "AddFxLayer": {
        "name": "Neon Outline",
        "fx": { "ExtractOutline": { "threshold": 0.12, "thickness": 2.0, "color": { "r": 45, "g": 240, "b": 255, "a": 255 }, "overlay_original": false } },
        "blend_mode": "Normal",
        "opacity": 1.0
      }
    }
  ]
}
```

---

## Embedded Native MCP Server (`--mcp`)

The same native executable doubles as a **Model Context Protocol (JSON-RPC 2.0 over stdio)** server so AI agents can create canvases, import images, draw strokes, stack Special FX layers, run plugins, animate FlipBooks, and export PNG/TIFF/PSD/GIF directly.

### MCP Client Configuration
```json
{
  "mcpServers": {
    "sketchforge-studio": {
      "command": "C:\\Users\\<YOUR_USER>\\AppData\\Local\\Programs\\SketchForge Studio\\SketchForgeStudio.exe",
      "args": ["--mcp"]
    }
  }
}
```

### Exposed MCP Tools (24)
- **Canvas & Projects:** `canvas_info`, `new_canvas`, `open_project`, `save_project`, `export_image` (`png`, `jpeg`, `bmp`, `tiff`, `psd`, `gif`)
- **Layers & Special FX:** `list_layers`, `add_layer`, `import_image_layer`, `set_layer_props`, `add_fx_layer` (all 9 FX types), `merge_down`, `flatten_layers`
- **Drawing & Color:** `list_brushes`, `draw_stroke`, `draw_shape`, `flood_fill`, `gradient_fill`, `apply_image_adjustments`
- **Plugins:** `list_plugins`, `run_plugin`
- **FlipBook Animation:** `flipbook_create`, `flipbook_add_frame`, `flipbook_export_gif`
- **Validation:** `validate_document`

---

## Project Architecture

```text
SketchForgeNative/
├── assets/                  # Branded multi-size .ico, 256px PNG, Windows .rc, GitHub banner
├── plugins/                 # 3 bundled plugin manifests (comic-panels, neon-outline-glow, vintage-vignette)
├── installer/               # Optional Inno Setup script (SketchForgeStudio.iss)
├── src/
│   ├── main.rs              # GUI entry point + --mcp stdio router
│   ├── bin/sketchforge_setup.rs # Self-contained native Windows Installer & Uninstaller
│   ├── app.rs               # eframe::App studio shell & dark theme
│   ├── types.rs             # Core domain types (layers, brushes, FX, guides, FlipBook)
│   ├── platform/win_pen.rs  # Native Win32 WM_POINTER / Windows Ink FFI & calibration
│   ├── mcp/mod.rs           # Embedded 24-tool MCP JSON-RPC 2.0 server
│   ├── state/mod.rs         # Studio state, undo/redo, file I/O, hotkeys, auto-save
│   ├── engine/              # Pure Rust engines (82 unit tests):
│   │   ├── pixel_buffer.rs  # RGBA buffer & 4 premultiplied resampling kernels
│   │   ├── blend_modes.rs   # All 25 blend modes + masking compositor
│   │   ├── textures.rs      # 18 procedural stamp & paper textures
│   │   ├── brush_presets.rs # 17 brush sets (86 brushes) + .skbrushes I/O
│   │   ├── brush_engine.rs  # Stamp/Smudge/Synthetic engine, Symmetry, Steady/Predictive stroke
│   │   ├── guides.rs        # Rulers, Ellipse, B-Spline, 3 French Curves, 1/2/3pt & Fisheye
│   │   ├── fill_engine.rs   # Scanline Flood Fill, Linear/Radial Gradients, Lasso Fill
│   │   ├── selection_warp.rs# Selections, Magic Wand, Marching Ants, Homography Warp
│   │   ├── fx_layers.rs     # 9 non-destructive Special FX layer renderers
│   │   ├── color_engine.rs  # RGB/HSL/HSV/CMYK/Hex, 5 Harmonies, k-means extraction
│   │   ├── image_adjustments.rs # Live tonal & color-balance filters
│   │   ├── compositor.rs    # Hierarchical layer stack + FX + 5x7 text renderer
│   │   ├── flipbook.rs      # 1,000-frame FlipBook + Onion-Skin ghosting
│   │   ├── file_io.rs       # PNG, JPEG, BMP, TIFF, Layered PSD, GIF89a LZW, .sfb/.skba
│   │   ├── persistence.rs   # Disk Auto-Save, Preferences backup, compound naming
│   │   └── plugins.rs       # Plugin registry, manifest runner & external stdio bridge
│   └── ui/                  # Native egui panels, GPU canvas viewport, Lagoon/Pucks, dialogs
└── build.rs                 # Windows SDK rc.exe PE icon & version resource embedder
```

---

## License

Released under the [MIT License](LICENSE). All code, brush tips, procedural textures, and bundled plugins are 100% original clean-room implementations.
