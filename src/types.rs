use serde::{Deserialize, Serialize};

pub const MAX_FLIPBOOK_FRAMES: usize = 1000;
pub const AUTO_SAVE_INTERVALS_MS: [u64; 4] = [500, 5000, 20000, 60000];

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Point2D {
    pub x: f32,
    pub y: f32,
}

impl Point2D {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct ColorRgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl ColorRgba {
    pub const TRANSPARENT: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };
    pub const BLACK: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    pub const WHITE: Self = Self {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.trim().trim_start_matches('#');
        match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                Some(Self::new(r, g, b, 255))
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                let a = u8::from_str_radix(&s[6..8], 16).ok()?;
                Some(Self::new(r, g, b, a))
            }
            _ => None,
        }
    }

    pub fn to_hex(&self) -> String {
        if self.a == 255 {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PixelBuffer {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Add,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorBurn,
    ColorDodge,
    LinearBurn,
    SoftLight,
    HardLight,
    VividLight,
    LinearLight,
    PinLight,
    HardMix,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
    Glow,
    SoftGlow,
    Replace,
}

pub const ALL_BLEND_MODES: [BlendMode; 25] = [
    BlendMode::Normal,
    BlendMode::Multiply,
    BlendMode::Add,
    BlendMode::Screen,
    BlendMode::Overlay,
    BlendMode::Darken,
    BlendMode::Lighten,
    BlendMode::ColorBurn,
    BlendMode::ColorDodge,
    BlendMode::LinearBurn,
    BlendMode::SoftLight,
    BlendMode::HardLight,
    BlendMode::VividLight,
    BlendMode::LinearLight,
    BlendMode::PinLight,
    BlendMode::HardMix,
    BlendMode::Difference,
    BlendMode::Exclusion,
    BlendMode::Hue,
    BlendMode::Saturation,
    BlendMode::Color,
    BlendMode::Luminosity,
    BlendMode::Glow,
    BlendMode::SoftGlow,
    BlendMode::Replace,
];

impl BlendMode {
    pub fn display_name(&self) -> &'static str {
        match self {
            BlendMode::Normal => "Normal",
            BlendMode::Multiply => "Multiply",
            BlendMode::Add => "Add",
            BlendMode::Screen => "Screen",
            BlendMode::Overlay => "Overlay",
            BlendMode::Darken => "Darken",
            BlendMode::Lighten => "Lighten",
            BlendMode::ColorBurn => "Color Burn",
            BlendMode::ColorDodge => "Color Dodge",
            BlendMode::LinearBurn => "Linear Burn",
            BlendMode::SoftLight => "Soft Light",
            BlendMode::HardLight => "Hard Light",
            BlendMode::VividLight => "Vivid Light",
            BlendMode::LinearLight => "Linear Light",
            BlendMode::PinLight => "Pin Light",
            BlendMode::HardMix => "Hard Mix",
            BlendMode::Difference => "Difference",
            BlendMode::Exclusion => "Exclusion",
            BlendMode::Hue => "Hue",
            BlendMode::Saturation => "Saturation",
            BlendMode::Color => "Color",
            BlendMode::Luminosity => "Luminosity",
            BlendMode::Glow => "Glow",
            BlendMode::SoftGlow => "Soft Glow",
            BlendMode::Replace => "Replace",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ResampleFilter {
    Nearest,
    #[default]
    Bilinear,
    Bicubic,
    Lanczos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BrushBaseType {
    #[default]
    Standard,
    Marker,
    Eraser,
    Colorless,
    NaturalBlend,
    Smudge,
    SyntheticPaint,
    Glow,
    Textured,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BrushSetName {
    #[default]
    Basic,
    Classic,
    TextureEssentials,
    SyntheticPaint,
    Traditional,
    Texture,
    Shape,
    Splatter,
    Glow,
    Smudge,
    Designer,
    Artist,
    Pastel,
    Colorless,
    FineArt,
    HalfTone,
    Markers,
    SpecialFx,
}

pub const ALL_BRUSH_SETS: [BrushSetName; 18] = [
    BrushSetName::Basic,
    BrushSetName::Classic,
    BrushSetName::TextureEssentials,
    BrushSetName::SyntheticPaint,
    BrushSetName::Traditional,
    BrushSetName::Texture,
    BrushSetName::Shape,
    BrushSetName::Splatter,
    BrushSetName::Glow,
    BrushSetName::Smudge,
    BrushSetName::Designer,
    BrushSetName::Artist,
    BrushSetName::Pastel,
    BrushSetName::Colorless,
    BrushSetName::FineArt,
    BrushSetName::HalfTone,
    BrushSetName::Markers,
    BrushSetName::SpecialFx,
];

impl BrushSetName {
    pub fn display_name(&self) -> &'static str {
        match self {
            BrushSetName::Basic => "Basic",
            BrushSetName::Classic => "Classic",
            BrushSetName::TextureEssentials => "Texture Essentials",
            BrushSetName::SyntheticPaint => "Synthetic Paint",
            BrushSetName::Traditional => "Traditional",
            BrushSetName::Texture => "Texture",
            BrushSetName::Shape => "Shape",
            BrushSetName::Splatter => "Splatter",
            BrushSetName::Glow => "Glow",
            BrushSetName::Smudge => "Smudge",
            BrushSetName::Designer => "Designer",
            BrushSetName::Artist => "Artist",
            BrushSetName::Pastel => "Pastel",
            BrushSetName::Colorless => "Colorless",
            BrushSetName::FineArt => "Fine Art",
            BrushSetName::HalfTone => "HalfTone",
            BrushSetName::Markers => "Markers",
            BrushSetName::SpecialFx => "Special FX",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TextureKind {
    #[default]
    Shape,
    Grain,
    Paper,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextureDef {
    pub id: String,
    pub name: String,
    pub kind: TextureKind,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrushPreset {
    pub id: String,
    pub name: String,
    pub set: BrushSetName,
    pub base_type: BrushBaseType,
    pub size: f32,
    pub min_size: f32,
    pub max_size: f32,
    pub opacity: f32,
    pub flow: f32,
    pub hardness: f32,
    pub spacing: f32,
    pub roundness: f32,
    pub angle: f32,
    pub scatter: f32,
    pub size_jitter: f32,
    pub opacity_jitter: f32,
    pub angle_jitter: f32,
    pub pressure_size: bool,
    pub pressure_opacity: bool,
    pub smudge_strength: f32,
    pub paint_load: f32,
    pub color_mix: f32,
    pub glow_intensity: f32,
    pub nib_texture_id: Option<String>,
    pub grain_texture_id: Option<String>,
    pub grain_scale: f32,
    pub grain_depth: f32,
    pub blend_mode: BlendMode,
    pub is_custom: bool,
}

impl Default for BrushPreset {
    fn default() -> Self {
        Self {
            id: "basic-pencil".to_string(),
            name: "Pencil".to_string(),
            set: BrushSetName::Basic,
            base_type: BrushBaseType::Standard,
            size: 12.0,
            min_size: 1.0,
            max_size: 500.0,
            opacity: 1.0,
            flow: 1.0,
            hardness: 0.85,
            spacing: 0.15,
            roundness: 1.0,
            angle: 0.0,
            scatter: 0.0,
            size_jitter: 0.0,
            opacity_jitter: 0.0,
            angle_jitter: 0.0,
            pressure_size: true,
            pressure_opacity: false,
            smudge_strength: 0.0,
            paint_load: 1.0,
            color_mix: 0.0,
            glow_intensity: 0.0,
            nib_texture_id: None,
            grain_texture_id: None,
            grain_scale: 1.0,
            grain_depth: 0.0,
            blend_mode: BlendMode::Normal,
            is_custom: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LayerKind {
    #[default]
    Raster,
    Group,
    Text,
    Background,
    Effect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FxKind {
    #[default]
    ExtractOutline,
    Glow,
    Particles,
    DropShadow,
    ChromaticAberration,
    Halftone,
    Blur,
    Pixelate,
    Emboss,
    GradientMap,
    Levels,
}

pub const ALL_FX_KINDS: [FxKind; 11] = [
    FxKind::ExtractOutline,
    FxKind::Glow,
    FxKind::Particles,
    FxKind::DropShadow,
    FxKind::ChromaticAberration,
    FxKind::Halftone,
    FxKind::Blur,
    FxKind::Pixelate,
    FxKind::Emboss,
    FxKind::GradientMap,
    FxKind::Levels,
];

impl FxKind {
    pub fn display_name(&self) -> &'static str {
        match self {
            FxKind::ExtractOutline => "Extract Outline",
            FxKind::Glow => "Glow / Bloom",
            FxKind::Particles => "Particles",
            FxKind::DropShadow => "Drop Shadow",
            FxKind::ChromaticAberration => "Chromatic Aberration",
            FxKind::Halftone => "Halftone",
            FxKind::Blur => "Blur",
            FxKind::Pixelate => "Pixelate",
            FxKind::Emboss => "Emboss",
            FxKind::GradientMap => "Gradient Map",
            FxKind::Levels => "Levels / Tone Curve",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ParticlePreset {
    #[default]
    Sparks,
    Embers,
    Snowflakes,
    Starlight,
    Rain,
    DustMotes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum HalftonePattern {
    #[default]
    Dot,
    Line,
    Cross,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BlurMode {
    #[default]
    Gaussian,
    Motion,
    Radial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum OutlineMode {
    #[default]
    HybridInk,
    DifferenceOfGaussians,
    AdaptiveInk,
    SobelEdges,
}

impl OutlineMode {
    pub const ALL: [Self; 4] = [
        Self::HybridInk,
        Self::DifferenceOfGaussians,
        Self::AdaptiveInk,
        Self::SobelEdges,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::HybridInk => "Hybrid Ink (Best)",
            Self::DifferenceOfGaussians => "XDoG (Fine Line Art)",
            Self::AdaptiveInk => "Adaptive Ink (Comic)",
            Self::SobelEdges => "Scharr / Sobel Edges",
        }
    }
}

fn default_outline_detail() -> f32 {
    1.15
}
fn default_outline_smoothing() -> f32 {
    0.75
}
fn default_outline_black_point() -> f32 {
    0.24
}
fn default_outline_black_softness() -> f32 {
    0.16
}
fn default_outline_contrast() -> f32 {
    1.65
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FxLayerData {
    ExtractOutline {
        threshold: f32,
        thickness: f32,
        color: ColorRgba,
        overlay_original: bool,
        #[serde(default)]
        mode: OutlineMode,
        #[serde(default = "default_outline_detail")]
        detail: f32,
        #[serde(default = "default_outline_smoothing")]
        smoothing: f32,
        #[serde(default = "default_outline_black_point")]
        black_point: f32,
        #[serde(default = "default_outline_black_softness")]
        black_softness: f32,
        #[serde(default = "default_outline_contrast")]
        contrast: f32,
        #[serde(default)]
        invert_tones: bool,
    },
    Glow {
        radius: f32,
        intensity: f32,
        threshold: f32,
        color_tint: Option<ColorRgba>,
        inner: bool,
    },
    Particles {
        preset: ParticlePreset,
        count: u32,
        size: f32,
        angle_deg: f32,
        speed: f32,
        color: ColorRgba,
        seed: u64,
    },
    DropShadow {
        offset_x: f32,
        offset_y: f32,
        blur_radius: f32,
        color: ColorRgba,
        opacity: f32,
    },
    ChromaticAberration {
        shift_x: f32,
        shift_y: f32,
        glitch_scanlines: f32,
        seed: u64,
    },
    Halftone {
        cell_size: f32,
        angle_deg: f32,
        ink_color: ColorRgba,
        pattern: HalftonePattern,
    },
    Blur {
        radius: f32,
        angle_deg: f32,
        mode: BlurMode,
    },
    Pixelate {
        block_size: u32,
    },
    Emboss {
        angle_deg: f32,
        strength: f32,
        height: f32,
    },
    GradientMap {
        shadow: ColorRgba,
        midtone: ColorRgba,
        highlight: ColorRgba,
        intensity: f32,
    },
    Levels {
        black_in: f32,
        gamma: f32,
        white_in: f32,
        black_out: f32,
        white_out: f32,
    },
}

impl Default for FxLayerData {
    fn default() -> Self {
        Self::default_for(FxKind::Glow)
    }
}

impl FxLayerData {
    pub fn kind(&self) -> FxKind {
        match self {
            FxLayerData::ExtractOutline { .. } => FxKind::ExtractOutline,
            FxLayerData::Glow { .. } => FxKind::Glow,
            FxLayerData::Particles { .. } => FxKind::Particles,
            FxLayerData::DropShadow { .. } => FxKind::DropShadow,
            FxLayerData::ChromaticAberration { .. } => FxKind::ChromaticAberration,
            FxLayerData::Halftone { .. } => FxKind::Halftone,
            FxLayerData::Blur { .. } => FxKind::Blur,
            FxLayerData::Pixelate { .. } => FxKind::Pixelate,
            FxLayerData::Emboss { .. } => FxKind::Emboss,
            FxLayerData::GradientMap { .. } => FxKind::GradientMap,
            FxLayerData::Levels { .. } => FxKind::Levels,
        }
    }

    pub fn default_for(kind: FxKind) -> Self {
        match kind {
            FxKind::ExtractOutline => FxLayerData::ExtractOutline {
                threshold: 0.12,
                thickness: 1.5,
                color: ColorRgba::BLACK,
                overlay_original: false,
                mode: OutlineMode::HybridInk,
                detail: default_outline_detail(),
                smoothing: default_outline_smoothing(),
                black_point: default_outline_black_point(),
                black_softness: default_outline_black_softness(),
                contrast: default_outline_contrast(),
                invert_tones: false,
            },
            FxKind::Glow => FxLayerData::Glow {
                radius: 8.0,
                intensity: 1.2,
                threshold: 0.4,
                color_tint: None,
                inner: false,
            },
            FxKind::Particles => FxLayerData::Particles {
                preset: ParticlePreset::Sparks,
                count: 60,
                size: 3.0,
                angle_deg: -60.0,
                speed: 4.0,
                color: ColorRgba::rgb(255, 220, 110),
                seed: 42,
            },
            FxKind::DropShadow => FxLayerData::DropShadow {
                offset_x: 6.0,
                offset_y: 8.0,
                blur_radius: 6.0,
                color: ColorRgba::BLACK,
                opacity: 0.55,
            },
            FxKind::ChromaticAberration => FxLayerData::ChromaticAberration {
                shift_x: 4.0,
                shift_y: 0.0,
                glitch_scanlines: 0.0,
                seed: 1337,
            },
            FxKind::Halftone => FxLayerData::Halftone {
                cell_size: 6.0,
                angle_deg: 45.0,
                ink_color: ColorRgba::BLACK,
                pattern: HalftonePattern::Dot,
            },
            FxKind::Blur => FxLayerData::Blur {
                radius: 4.0,
                angle_deg: 0.0,
                mode: BlurMode::Gaussian,
            },
            FxKind::Pixelate => FxLayerData::Pixelate { block_size: 8 },
            FxKind::Emboss => FxLayerData::Emboss {
                angle_deg: 135.0,
                strength: 1.5,
                height: 1.0,
            },
            FxKind::GradientMap => FxLayerData::GradientMap {
                shadow: ColorRgba::rgb(22, 18, 56),
                midtone: ColorRgba::rgb(215, 72, 108),
                highlight: ColorRgba::rgb(255, 232, 148),
                intensity: 1.0,
            },
            FxKind::Levels => FxLayerData::Levels {
                black_in: 0.0,
                gamma: 1.0,
                white_in: 1.0,
                black_out: 0.0,
                white_out: 1.0,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LayerColorLabel {
    #[default]
    None,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
    Gray,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AlphaMaskMode {
    #[default]
    None,
    Mask,
    InverseMask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLayerData {
    pub text: String,
    pub font_family: String,
    pub font_size: f32,
    pub color: ColorRgba,
    pub align: TextAlign,
    pub bold: bool,
    pub italic: bool,
    pub x: f32,
    pub y: f32,
    pub max_width: Option<f32>,
    pub line_height: f32,
}

impl Default for TextLayerData {
    fn default() -> Self {
        Self {
            text: String::new(),
            font_family: "Sans".to_string(),
            font_size: 32.0,
            color: ColorRgba::BLACK,
            align: TextAlign::Left,
            bold: false,
            italic: false,
            x: 0.0,
            y: 0.0,
            max_width: None,
            line_height: 1.2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerNode {
    pub id: String,
    pub name: String,
    pub kind: LayerKind,
    pub visible: bool,
    pub locked: bool,
    pub opacity: f32,
    pub blend_mode: BlendMode,
    pub preserve_alpha: bool,
    pub clipping_mask: bool,
    #[serde(default)]
    pub is_reference: bool,
    pub alpha_mask_mode: AlphaMaskMode,
    pub color_label: LayerColorLabel,
    pub buffer: Option<PixelBuffer>,
    pub mask: Option<PixelBuffer>,
    pub text_data: Option<TextLayerData>,
    #[serde(default)]
    pub fx_data: Option<FxLayerData>,
    pub children: Vec<LayerNode>,
    pub expanded: bool,
}

impl Default for LayerNode {
    fn default() -> Self {
        Self {
            id: "layer-1".to_string(),
            name: "Layer 1".to_string(),
            kind: LayerKind::Raster,
            visible: true,
            locked: false,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            preserve_alpha: false,
            clipping_mask: false,
            is_reference: false,
            alpha_mask_mode: AlphaMaskMode::None,
            color_label: LayerColorLabel::None,
            buffer: None,
            mask: None,
            text_data: None,
            fx_data: None,
            children: Vec::new(),
            expanded: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SymmetryMode {
    #[default]
    Off,
    Vertical,
    Horizontal,
    Quadrant,
    Radial,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SymmetryConfig {
    pub mode: SymmetryMode,
    pub center_x: f32,
    pub center_y: f32,
    pub radial_sectors: u32,
    pub lock_center: bool,
    pub stop_at_center: bool,
    pub visible: bool,
}

impl Default for SymmetryConfig {
    fn default() -> Self {
        Self {
            mode: SymmetryMode::Off,
            center_x: 0.5,
            center_y: 0.5,
            radial_sectors: 8,
            lock_center: false,
            stop_at_center: false,
            visible: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PerspectiveMode {
    #[default]
    OnePoint,
    TwoPoint,
    ThreePoint,
    Fisheye,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum GuideType {
    #[default]
    None,
    Ruler,
    Ellipse,
    Curve,
    FrenchCurve,
    Perspective,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RulerGuide {
    pub x: f32,
    pub y: f32,
    pub angle_deg: f32,
    pub locked: bool,
}

impl Default for RulerGuide {
    fn default() -> Self {
        Self {
            x: 0.5,
            y: 0.5,
            angle_deg: 0.0,
            locked: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EllipseGuide {
    pub cx: f32,
    pub cy: f32,
    pub rx: f32,
    pub ry: f32,
    pub rotation_deg: f32,
    pub locked: bool,
}

impl Default for EllipseGuide {
    fn default() -> Self {
        Self {
            cx: 0.5,
            cy: 0.5,
            rx: 0.25,
            ry: 0.25,
            rotation_deg: 0.0,
            locked: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CurveGuide {
    pub points: Vec<Point2D>,
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrenchCurveGuide {
    pub preset_index: usize,
    pub cx: f32,
    pub cy: f32,
    pub scale: f32,
    pub rotation_deg: f32,
    pub flipped: bool,
    pub locked: bool,
}

impl Default for FrenchCurveGuide {
    fn default() -> Self {
        Self {
            preset_index: 0,
            cx: 0.5,
            cy: 0.5,
            scale: 1.0,
            rotation_deg: 0.0,
            flipped: false,
            locked: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerspectiveGuide {
    pub mode: PerspectiveMode,
    pub horizon_y: f32,
    pub vanishing_points: Vec<Point2D>,
    pub grid_density: u32,
    pub snap_enabled: bool,
    pub locked: bool,
}

impl Default for PerspectiveGuide {
    fn default() -> Self {
        Self {
            mode: PerspectiveMode::OnePoint,
            horizon_y: 0.5,
            vanishing_points: vec![Point2D::new(0.5, 0.5)],
            grid_density: 12,
            snap_enabled: true,
            locked: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GuideConfig {
    pub active: GuideType,
    pub visible: bool,
    pub ruler: RulerGuide,
    pub ellipse: EllipseGuide,
    pub curve: CurveGuide,
    pub french_curve: FrenchCurveGuide,
    pub perspective: PerspectiveGuide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum DrawStyle {
    #[default]
    Freehand,
    Line,
    Rectangle,
    Oval,
    Polyline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SelectionMode {
    #[default]
    Replace,
    Add,
    Subtract,
    Intersect,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionMask {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSelection {
    pub name: String,
    pub mask: SelectionMask,
}

impl SelectionMask {
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize).saturating_mul(height as usize);
        Self {
            width,
            height,
            data: vec![0; len],
        }
    }

    pub fn new_filled(width: u32, height: u32, value: u8) -> Self {
        let len = (width as usize).saturating_mul(height as usize);
        Self {
            width,
            height,
            data: vec![value; len],
        }
    }

    pub fn get(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return 0;
        }
        let idx = (y as usize) * (self.width as usize) + (x as usize);
        self.data.get(idx).copied().unwrap_or(0)
    }

    pub fn set(&mut self, x: i32, y: i32, value: u8) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let idx = (y as usize) * (self.width as usize) + (x as usize);
        if let Some(slot) = self.data.get_mut(idx) {
            *slot = value;
        }
    }

    pub fn clear(&mut self) {
        self.data.fill(0);
    }

    pub fn select_all(&mut self) {
        self.data.fill(255);
    }

    pub fn invert(&mut self) {
        for v in &mut self.data {
            *v = 255 - *v;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.data.iter().all(|&v| v == 0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    pub position: f32,
    pub color: ColorRgba,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GradientPreset {
    pub id: String,
    pub name: String,
    pub stops: Vec<GradientStop>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ColorHarmonyMode {
    #[default]
    Complementary,
    Analogous,
    Triadic,
    SplitComplementary,
    Tetradic,
    Monochromatic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PaletteRole {
    #[default]
    Unassigned,
    Base,
    Shadow,
    Highlight,
    Accent,
}

impl PaletteRole {
    pub const ALL: [Self; 5] = [
        Self::Unassigned,
        Self::Base,
        Self::Shadow,
        Self::Highlight,
        Self::Accent,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Unassigned => "Unassigned",
            Self::Base => "Base",
            Self::Shadow => "Shadow",
            Self::Highlight => "Highlight",
            Self::Accent => "Accent",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorPalette {
    pub id: String,
    pub name: String,
    pub swatches: Vec<ColorRgba>,
    #[serde(default)]
    pub roles: Vec<PaletteRole>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ImageAdjustParams {
    pub hue_shift: f32,
    pub saturation: f32,
    pub lightness: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub red_balance: f32,
    pub green_balance: f32,
    pub blue_balance: f32,
    pub invert: bool,
    pub grayscale: bool,
    #[serde(default)]
    pub colorize: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FlipBookTrack {
    Background,
    Midground,
    #[default]
    Foreground,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlipBookFrame {
    pub id: String,
    pub index: usize,
    pub hold_frames: u32,
    pub keyframe: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tag: String,
    pub background: Option<PixelBuffer>,
    pub midground: Option<PixelBuffer>,
    pub foreground: Option<PixelBuffer>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlipBookState {
    pub enabled: bool,
    pub fps: u32,
    pub current_frame: usize,
    pub active_track: FlipBookTrack,
    pub frames: Vec<FlipBookFrame>,
    pub onion_skin_enabled: bool,
    pub onion_prev_frames: u32,
    pub onion_next_frames: u32,
    pub onion_opacity: f32,
    pub loop_playback: bool,
    #[serde(default)]
    pub ping_pong_playback: bool,
    #[serde(default)]
    pub playback_reverse: bool,
    #[serde(default = "default_track_visibility")]
    pub background_track_visible: bool,
    #[serde(default = "default_track_visibility")]
    pub midground_track_visible: bool,
    #[serde(default = "default_track_visibility")]
    pub foreground_track_visible: bool,
    pub playing: bool,
}

fn default_track_visibility() -> bool {
    true
}

impl Default for FlipBookState {
    fn default() -> Self {
        Self {
            enabled: false,
            fps: 24,
            current_frame: 0,
            active_track: FlipBookTrack::Foreground,
            frames: Vec::new(),
            onion_skin_enabled: true,
            onion_prev_frames: 2,
            onion_next_frames: 1,
            onion_opacity: 0.35,
            loop_playback: true,
            ping_pong_playback: false,
            playback_reverse: false,
            background_track_visible: true,
            midground_track_visible: true,
            foreground_track_visible: true,
            playing: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ActionMacroEvent {
    ClearLayer,
    FlipHorizontal,
    FlipVertical,
    Rotate90Cw,
    Rotate90Ccw,
    FillColor(ColorRgba),
    InvertColors,
    Desaturate,
    ImageAdjust(ImageAdjustParams),
    SetBlendMode(BlendMode),
    SetLayerOpacity(f32),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionMacro {
    pub id: String,
    pub name: String,
    pub events: Vec<ActionMacroEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyBinding {
    pub action: String,
    pub key: String,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CursorMode {
    #[default]
    BrushOutline,
    Crosshair,
    Dot,
    SystemDefault,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LagoonSide {
    #[default]
    BottomLeft,
    BottomRight,
    TopLeft,
    TopRight,
}

fn default_auto_check_updates() -> bool {
    true
}

fn default_glass_opacity() -> f32 {
    0.82
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserPreferences {
    pub theme_dark: bool,
    pub cursor_mode: CursorMode,
    pub lagoon_enabled: bool,
    pub lagoon_side: LagoonSide,
    pub auto_save_interval_ms: u64,
    pub max_undo_steps: usize,
    pub pressure_curve_gamma: f32,
    pub hotkeys: Vec<HotkeyBinding>,
    pub show_rulers: bool,
    pub show_grid: bool,
    #[serde(default = "default_auto_check_updates")]
    pub auto_check_updates: bool,
    #[serde(default = "default_glass_opacity")]
    pub glass_opacity: f32,
}

impl Default for UserPreferences {
    fn default() -> Self {
        Self {
            theme_dark: true,
            cursor_mode: CursorMode::BrushOutline,
            lagoon_enabled: true,
            lagoon_side: LagoonSide::BottomLeft,
            auto_save_interval_ms: AUTO_SAVE_INTERVALS_MS[1],
            max_undo_steps: 50,
            pressure_curve_gamma: 1.0,
            hotkeys: Vec::new(),
            show_rulers: false,
            show_grid: false,
            auto_check_updates: true,
            glass_opacity: default_glass_opacity(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ToolId {
    #[default]
    Brush,
    Eraser,
    Smudge,
    Fill,
    Gradient,
    Eyedropper,
    SelectRect,
    SelectLasso,
    SelectMagicWand,
    Transform,
    Crop,
    Text,
    Liquify,
    Pan,
    Zoom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentState {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    pub background_color: ColorRgba,
    pub background_visible: bool,
    pub layers: Vec<LayerNode>,
    pub active_layer_id: Option<String>,
    #[serde(default)]
    pub saved_selections: Vec<SavedSelection>,
    pub symmetry: SymmetryConfig,
    pub guides: GuideConfig,
    pub draw_style: DrawStyle,
    pub active_tool: ToolId,
    pub active_color: ColorRgba,
    pub secondary_color: ColorRgba,
    pub flipbook: Option<FlipBookState>,
    pub dirty: bool,
}

impl Default for DocumentState {
    fn default() -> Self {
        Self {
            id: "doc-1".to_string(),
            name: "Untitled".to_string(),
            width: 1920,
            height: 1080,
            dpi: 300,
            background_color: ColorRgba::WHITE,
            background_visible: true,
            layers: Vec::new(),
            active_layer_id: None,
            saved_selections: Vec::new(),
            symmetry: SymmetryConfig::default(),
            guides: GuideConfig::default(),
            draw_style: DrawStyle::Freehand,
            active_tool: ToolId::Brush,
            active_color: ColorRgba::BLACK,
            secondary_color: ColorRgba::WHITE,
            flipbook: None,
            dirty: false,
        }
    }
}
