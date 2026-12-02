use serde::{Deserialize, Serialize};

use crate::types::{BlendMode, BrushBaseType, BrushPreset, BrushSetName};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrushPackFile {
    pub format: String,
    pub version: u32,
    pub pack_name: String,
    pub brushes: Vec<BrushPreset>,
}

struct BrushSpec<'a> {
    id: &'a str,
    name: &'a str,
    set: BrushSetName,
    base_type: BrushBaseType,
    size: f32,
    opacity: f32,
    flow: f32,
    hardness: f32,
    spacing: f32,
    roundness: f32,
    angle: f32,
    scatter: f32,
    size_jitter: f32,
    opacity_jitter: f32,
    angle_jitter: f32,
    pressure_size: bool,
    pressure_opacity: bool,
    smudge_strength: f32,
    paint_load: f32,
    color_mix: f32,
    glow_intensity: f32,
    nib_texture_id: Option<&'a str>,
    grain_texture_id: Option<&'a str>,
    grain_scale: f32,
    grain_depth: f32,
    blend_mode: BlendMode,
}

impl<'a> BrushSpec<'a> {
    fn new(id: &'a str, name: &'a str, set: BrushSetName, base_type: BrushBaseType) -> Self {
        Self {
            id,
            name,
            set,
            base_type,
            size: 16.0,
            opacity: 1.0,
            flow: 1.0,
            hardness: 0.85,
            spacing: 0.14,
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
        }
    }

    fn size(mut self, v: f32) -> Self {
        self.size = v;
        self
    }
    fn opacity(mut self, v: f32) -> Self {
        self.opacity = v;
        self
    }
    fn flow(mut self, v: f32) -> Self {
        self.flow = v;
        self
    }
    fn hardness(mut self, v: f32) -> Self {
        self.hardness = v;
        self
    }
    fn spacing(mut self, v: f32) -> Self {
        self.spacing = v;
        self
    }
    fn roundness(mut self, v: f32) -> Self {
        self.roundness = v;
        self
    }
    fn angle(mut self, v: f32) -> Self {
        self.angle = v;
        self
    }
    fn scatter(mut self, v: f32) -> Self {
        self.scatter = v;
        self
    }
    fn jitter(mut self, size: f32, opacity: f32, angle: f32) -> Self {
        self.size_jitter = size;
        self.opacity_jitter = opacity;
        self.angle_jitter = angle;
        self
    }
    fn pressure(mut self, size: bool, opacity: bool) -> Self {
        self.pressure_size = size;
        self.pressure_opacity = opacity;
        self
    }
    fn smudge(mut self, strength: f32) -> Self {
        self.smudge_strength = strength;
        self
    }
    fn wet(mut self, load: f32, mix: f32) -> Self {
        self.paint_load = load;
        self.color_mix = mix;
        self
    }
    fn glow(mut self, intensity: f32, mode: BlendMode) -> Self {
        self.glow_intensity = intensity;
        self.blend_mode = mode;
        self
    }
    fn nib(mut self, id: &'a str) -> Self {
        self.nib_texture_id = Some(id);
        self
    }
    fn grain(mut self, id: &'a str, scale: f32, depth: f32) -> Self {
        self.grain_texture_id = Some(id);
        self.grain_scale = scale;
        self.grain_depth = depth;
        self
    }
    fn blend(mut self, mode: BlendMode) -> Self {
        self.blend_mode = mode;
        self
    }

    fn build(self) -> BrushPreset {
        BrushPreset {
            id: self.id.to_string(),
            name: self.name.to_string(),
            set: self.set,
            base_type: self.base_type,
            size: self.size,
            min_size: 1.0,
            max_size: 500.0,
            opacity: self.opacity,
            flow: self.flow,
            hardness: self.hardness,
            spacing: self.spacing,
            roundness: self.roundness,
            angle: self.angle,
            scatter: self.scatter,
            size_jitter: self.size_jitter,
            opacity_jitter: self.opacity_jitter,
            angle_jitter: self.angle_jitter,
            pressure_size: self.pressure_size,
            pressure_opacity: self.pressure_opacity,
            smudge_strength: self.smudge_strength,
            paint_load: self.paint_load,
            color_mix: self.color_mix,
            glow_intensity: self.glow_intensity,
            nib_texture_id: self.nib_texture_id.map(str::to_string),
            grain_texture_id: self.grain_texture_id.map(str::to_string),
            grain_scale: self.grain_scale,
            grain_depth: self.grain_depth,
            blend_mode: self.blend_mode,
            is_custom: false,
        }
    }
}

pub fn factory_brushes() -> Vec<BrushPreset> {
    use BlendMode as BM;
    use BrushBaseType as BT;
    use BrushSetName as BS;

    let specs = vec![
        // 1. Basic (6 brushes)
        BrushSpec::new("basic-pencil", "Pencil", BS::Basic, BT::Standard)
            .size(6.0).opacity(0.92).hardness(0.8).spacing(0.10)
            .grain("cold-press-paper", 0.7, 0.25).pressure(true, true),
        BrushSpec::new("basic-airbrush", "Soft Airbrush", BS::Basic, BT::Standard)
            .size(48.0).opacity(0.45).flow(0.35).hardness(0.05).spacing(0.10)
            .nib("soft-round").pressure(false, true),
        BrushSpec::new("basic-ink-pen", "Inking Pen", BS::Basic, BT::Standard)
            .size(10.0).opacity(1.0).hardness(0.98).spacing(0.08)
            .nib("hard-round").pressure(true, false),
        BrushSpec::new("basic-felt-pen", "Felt Tip Pen", BS::Basic, BT::Marker)
            .size(14.0).opacity(0.85).hardness(0.9).spacing(0.10)
            .blend(BM::Multiply),
        BrushSpec::new("basic-hard-eraser", "Hard Eraser", BS::Basic, BT::Eraser)
            .size(28.0).opacity(1.0).hardness(0.95).spacing(0.10)
            .nib("hard-round"),
        BrushSpec::new("basic-soft-eraser", "Soft Eraser", BS::Basic, BT::Eraser)
            .size(44.0).opacity(0.75).hardness(0.15).spacing(0.12)
            .nib("soft-round").pressure(false, true),

        // 2. Classic (5 brushes)
        BrushSpec::new("classic-graphite", "Classic Graphite", BS::Classic, BT::Standard)
            .size(8.0).opacity(0.88).hardness(0.75).spacing(0.10)
            .grain("charcoal-grain", 0.8, 0.35).pressure(true, true),
        BrushSpec::new("classic-ballpoint", "Ballpoint Pen", BS::Classic, BT::Standard)
            .size(4.0).opacity(0.95).hardness(0.95).spacing(0.08)
            .pressure(true, true),
        BrushSpec::new("classic-fountain", "Fountain Nib", BS::Classic, BT::Standard)
            .size(12.0).opacity(1.0).hardness(0.96).roundness(0.35).angle(0.55)
            .spacing(0.07).pressure(true, false),
        BrushSpec::new("classic-chisel-marker", "Classic Chisel", BS::Classic, BT::Marker)
            .size(26.0).opacity(0.72).hardness(0.92).roundness(0.3).angle(0.78)
            .spacing(0.09).blend(BM::Multiply),
        BrushSpec::new("classic-kneaded-eraser", "Kneaded Eraser", BS::Classic, BT::Eraser)
            .size(34.0).opacity(0.45).hardness(0.25).spacing(0.14)
            .grain("cold-press-paper", 1.0, 0.3),

        // 3. Texture Essentials (5 brushes)
        BrushSpec::new("texess-paper-tooth", "Paper Tooth", BS::TextureEssentials, BT::Textured)
            .size(24.0).opacity(0.85).hardness(0.6).spacing(0.16)
            .grain("cold-press-paper", 1.0, 0.65).pressure(true, true),
        BrushSpec::new("texess-canvas-grain", "Canvas Grain", BS::TextureEssentials, BT::Textured)
            .size(36.0).opacity(0.82).hardness(0.55).spacing(0.18)
            .grain("canvas-weave", 1.1, 0.7),
        BrushSpec::new("texess-charcoal-tooth", "Charcoal Tooth", BS::TextureEssentials, BT::Textured)
            .size(28.0).opacity(0.9).hardness(0.5).spacing(0.15)
            .grain("charcoal-grain", 0.9, 0.72).jitter(0.1, 0.15, 0.5),
        BrushSpec::new("texess-stipple-grain", "Stipple Grain", BS::TextureEssentials, BT::Textured)
            .size(30.0).opacity(0.88).hardness(0.7).spacing(0.22)
            .grain("stipple-fine", 0.8, 0.75).scatter(0.2),
        BrushSpec::new("texess-grunge-roller", "Grunge Roller", BS::TextureEssentials, BT::Textured)
            .size(54.0).opacity(0.78).hardness(0.65).spacing(0.2)
            .grain("grunge-noise", 1.4, 0.8),

        // 4. Synthetic Paint (5 brushes)
        BrushSpec::new("synth-flat-bristle", "Synthetic Flat Bristle", BS::SyntheticPaint, BT::SyntheticPaint)
            .size(34.0).opacity(0.92).hardness(0.8).roundness(0.42).spacing(0.10)
            .nib("bristle").wet(0.85, 0.55).pressure(true, false),
        BrushSpec::new("synth-round-bristle", "Synthetic Round Bristle", BS::SyntheticPaint, BT::SyntheticPaint)
            .size(26.0).opacity(0.95).hardness(0.75).spacing(0.10)
            .nib("bristle").wet(0.9, 0.45).pressure(true, true),
        BrushSpec::new("synth-coarse-oil", "Coarse Oil Brush", BS::SyntheticPaint, BT::SyntheticPaint)
            .size(42.0).opacity(0.94).hardness(0.7).spacing(0.12)
            .nib("bristle").grain("canvas-weave", 1.0, 0.35).wet(0.8, 0.6),
        BrushSpec::new("synth-fan-blender", "Synthetic Fan", BS::SyntheticPaint, BT::SyntheticPaint)
            .size(48.0).opacity(0.75).hardness(0.45).roundness(0.28).spacing(0.12)
            .nib("bristle").wet(0.6, 0.75),
        BrushSpec::new("synth-palette-knife", "Palette Knife", BS::SyntheticPaint, BT::SyntheticPaint)
            .size(38.0).opacity(1.0).hardness(0.96).roundness(0.18).angle(0.4)
            .spacing(0.08).wet(0.95, 0.5),

        // 5. Traditional (5 brushes)
        BrushSpec::new("trad-2b-pencil", "2B Sketch Pencil", BS::Traditional, BT::Standard)
            .size(7.0).opacity(0.85).hardness(0.7).spacing(0.10)
            .grain("cold-press-paper", 0.75, 0.45).pressure(true, true),
        BrushSpec::new("trad-vine-charcoal", "Vine Charcoal", BS::Traditional, BT::Textured)
            .size(22.0).opacity(0.82).hardness(0.45).spacing(0.14)
            .grain("charcoal-grain", 0.85, 0.65).pressure(true, true),
        BrushSpec::new("trad-watercolor-wash", "Watercolor Wash", BS::Traditional, BT::NaturalBlend)
            .size(46.0).opacity(0.42).flow(0.45).hardness(0.2).spacing(0.14)
            .grain("watercolor-wash", 1.3, 0.5).wet(0.7, 0.65),
        BrushSpec::new("trad-gouache-flat", "Gouache Flat", BS::Traditional, BT::NaturalBlend)
            .size(30.0).opacity(0.92).hardness(0.85).roundness(0.45).spacing(0.11)
            .grain("cold-press-paper", 1.0, 0.25).wet(0.85, 0.35),
        BrushSpec::new("trad-sumi-ink", "Sumi-e Brush", BS::Traditional, BT::Standard)
            .size(20.0).opacity(0.96).hardness(0.82).spacing(0.09)
            .nib("bristle").pressure(true, true),

        // 6. Texture (5 brushes)
        BrushSpec::new("tex-fur-tuft", "Fur Tuft", BS::Texture, BT::Textured)
            .size(32.0).opacity(0.85).hardness(0.6).spacing(0.22)
            .nib("fur-strands").scatter(0.15).jitter(0.2, 0.15, 0.4),
        BrushSpec::new("tex-foliage-leaf", "Foliage Leaf", BS::Texture, BT::Textured)
            .size(38.0).opacity(0.9).hardness(0.85).spacing(0.45)
            .nib("leaf-stamp").scatter(0.45).jitter(0.35, 0.2, 1.0),
        BrushSpec::new("tex-cloud-wisp", "Cloud Puff", BS::Texture, BT::Textured)
            .size(64.0).opacity(0.45).hardness(0.2).spacing(0.28)
            .nib("cloud-puff").scatter(0.25).jitter(0.25, 0.2, 0.6),
        BrushSpec::new("tex-stone-grit", "Stone Grit", BS::Texture, BT::Textured)
            .size(36.0).opacity(0.8).hardness(0.6).spacing(0.2)
            .grain("grunge-noise", 0.9, 0.78).jitter(0.15, 0.2, 0.8),
        BrushSpec::new("tex-hex-mesh", "Hex Mesh", BS::Texture, BT::Textured)
            .size(44.0).opacity(0.75).hardness(0.8).spacing(0.2)
            .grain("hex-pattern", 1.0, 0.85),

        // 7. Shape (5 brushes)
        BrushSpec::new("shape-star-stamp", "Star Stamp", BS::Shape, BT::Standard)
            .size(34.0).opacity(0.95).hardness(0.95).spacing(0.65)
            .nib("star-pattern").scatter(0.35).jitter(0.3, 0.2, 1.0),
        BrushSpec::new("shape-cross-stamp", "Cross Stamp", BS::Shape, BT::Standard)
            .size(28.0).opacity(0.95).hardness(0.95).spacing(0.55)
            .nib("cross-pattern").jitter(0.15, 0.1, 0.4),
        BrushSpec::new("shape-leaf-ribbon", "Leaf Ribbon", BS::Shape, BT::Standard)
            .size(30.0).opacity(0.92).hardness(0.9).spacing(0.5)
            .nib("leaf-stamp").jitter(0.2, 0.1, 0.3),
        BrushSpec::new("shape-hex-tile", "Hex Tile", BS::Shape, BT::Textured)
            .size(40.0).opacity(0.88).hardness(0.9).spacing(0.25)
            .grain("hex-pattern", 0.85, 0.9),
        BrushSpec::new("shape-cloud-stamp", "Cloud Stamp", BS::Shape, BT::Standard)
            .size(56.0).opacity(0.7).hardness(0.4).spacing(0.45)
            .nib("cloud-puff").jitter(0.25, 0.15, 0.3),

        // 8. Splatter (5 brushes)
        BrushSpec::new("splat-fine-mist", "Fine Mist Splatter", BS::Splatter, BT::Standard)
            .size(44.0).opacity(0.65).hardness(0.8).spacing(0.35)
            .nib("splatter-dots").scatter(0.6).jitter(0.4, 0.35, 1.0),
        BrushSpec::new("splat-ink-drops", "Ink Drops", BS::Splatter, BT::Standard)
            .size(36.0).opacity(0.95).hardness(0.95).spacing(0.55)
            .nib("splatter-dots").scatter(0.5).jitter(0.5, 0.2, 1.0),
        BrushSpec::new("splat-paint-flick", "Paint Flick", BS::Splatter, BT::Standard)
            .size(52.0).opacity(0.9).hardness(0.9).roundness(0.65).spacing(0.45)
            .nib("splatter-dots").scatter(0.75).jitter(0.45, 0.25, 1.0),
        BrushSpec::new("splat-stipple-spray", "Stipple Spray", BS::Splatter, BT::Textured)
            .size(48.0).opacity(0.75).hardness(0.5).spacing(0.22)
            .grain("stipple-fine", 0.6, 0.85).scatter(0.35),
        BrushSpec::new("splat-grunge-spatter", "Grunge Spatter", BS::Splatter, BT::Textured)
            .size(60.0).opacity(0.8).hardness(0.7).spacing(0.4)
            .nib("splatter-dots").grain("grunge-noise", 1.2, 0.55).scatter(0.55).jitter(0.35, 0.25, 1.0),

        // 9. Glow (5 brushes)
        BrushSpec::new("glow-neon-beam", "Neon Beam", BS::Glow, BT::Glow)
            .size(22.0).opacity(0.9).hardness(0.35).spacing(0.08)
            .nib("soft-round").glow(1.0, BM::Glow),
        BrushSpec::new("glow-soft-aura", "Soft Aura", BS::Glow, BT::Glow)
            .size(58.0).opacity(0.55).hardness(0.05).spacing(0.12)
            .nib("soft-round").glow(0.85, BM::SoftGlow),
        BrushSpec::new("glow-spark-dust", "Spark Dust", BS::Glow, BT::Glow)
            .size(34.0).opacity(0.85).hardness(0.4).spacing(0.45)
            .nib("star-pattern").scatter(0.65).jitter(0.5, 0.35, 1.0).glow(0.95, BM::Add),
        BrushSpec::new("glow-plasma-ribbon", "Plasma Ribbon", BS::Glow, BT::Glow)
            .size(28.0).opacity(0.82).hardness(0.3).roundness(0.4).spacing(0.09)
            .nib("soft-round").glow(0.9, BM::Glow),
        BrushSpec::new("glow-bokeh-flare", "Bokeh Flare", BS::Glow, BT::Glow)
            .size(46.0).opacity(0.5).hardness(0.75).spacing(0.65)
            .nib("hard-round").scatter(0.7).jitter(0.45, 0.4, 0.0).glow(0.75, BM::Screen),

        // 10. Smudge (5 brushes)
        BrushSpec::new("smudge-soft-finger", "Soft Smudge", BS::Smudge, BT::Smudge)
            .size(34.0).opacity(0.8).hardness(0.15).spacing(0.10)
            .nib("soft-round").smudge(0.75),
        BrushSpec::new("smudge-hard-push", "Hard Push Smudge", BS::Smudge, BT::Smudge)
            .size(26.0).opacity(0.92).hardness(0.85).spacing(0.08)
            .nib("hard-round").smudge(0.9),
        BrushSpec::new("smudge-bristle-rake", "Bristle Rake Smudge", BS::Smudge, BT::Smudge)
            .size(38.0).opacity(0.85).hardness(0.65).spacing(0.10)
            .nib("bristle").smudge(0.82),
        BrushSpec::new("smudge-charcoal-rub", "Charcoal Tortillon", BS::Smudge, BT::Smudge)
            .size(24.0).opacity(0.72).hardness(0.35).spacing(0.12)
            .grain("charcoal-grain", 0.9, 0.45).smudge(0.65),
        BrushSpec::new("smudge-oil-drag", "Oil Drag", BS::Smudge, BT::Smudge)
            .size(44.0).opacity(0.88).hardness(0.5).spacing(0.10)
            .nib("bristle").grain("canvas-weave", 1.0, 0.3).smudge(0.85),

        // 11. Designer (5 brushes)
        BrushSpec::new("design-tech-liner", "Technical Liner", BS::Designer, BT::Standard)
            .size(3.0).opacity(1.0).hardness(1.0).spacing(0.06)
            .nib("hard-round").pressure(false, false),
        BrushSpec::new("design-draft-pencil", "Drafting Pencil", BS::Designer, BT::Standard)
            .size(5.0).opacity(0.85).hardness(0.88).spacing(0.08)
            .grain("cold-press-paper", 0.6, 0.2).pressure(true, true),
        BrushSpec::new("design-render-marker", "Concept Marker", BS::Designer, BT::Marker)
            .size(32.0).opacity(0.65).hardness(0.9).roundness(0.32).angle(0.78)
            .spacing(0.08).blend(BM::Multiply),
        BrushSpec::new("design-highlight-pen", "White Highlight Pen", BS::Designer, BT::Standard)
            .size(6.0).opacity(1.0).hardness(0.98).spacing(0.07)
            .nib("hard-round").pressure(true, false),
        BrushSpec::new("design-air-shader", "Industrial Air Shader", BS::Designer, BT::Standard)
            .size(64.0).opacity(0.38).flow(0.3).hardness(0.02).spacing(0.10)
            .nib("soft-round").pressure(false, true),

        // 12. Artist (5 brushes)
        BrushSpec::new("artist-filbert", "Artist Filbert", BS::Artist, BT::NaturalBlend)
            .size(32.0).opacity(0.92).hardness(0.72).roundness(0.6).spacing(0.10)
            .nib("bristle").wet(0.85, 0.45),
        BrushSpec::new("artist-impasto", "Impasto Dab", BS::Artist, BT::SyntheticPaint)
            .size(36.0).opacity(0.98).hardness(0.82).spacing(0.12)
            .nib("bristle").grain("canvas-weave", 1.1, 0.4).wet(0.95, 0.35),
        BrushSpec::new("artist-glaze", "Soft Glaze", BS::Artist, BT::NaturalBlend)
            .size(48.0).opacity(0.32).flow(0.35).hardness(0.2).spacing(0.12)
            .nib("soft-round").wet(0.8, 0.55),
        BrushSpec::new("artist-dry-brush", "Dry Bristle", BS::Artist, BT::Textured)
            .size(30.0).opacity(0.85).hardness(0.65).spacing(0.16)
            .nib("bristle").grain("cold-press-paper", 1.0, 0.72),
        BrushSpec::new("artist-detail-round", "Detail Round", BS::Artist, BT::Standard)
            .size(9.0).opacity(0.98).hardness(0.9).spacing(0.08)
            .pressure(true, true),

        // 13. Pastel (5 brushes)
        BrushSpec::new("pastel-soft-stick", "Soft Pastel Stick", BS::Pastel, BT::Textured)
            .size(28.0).opacity(0.85).hardness(0.55).roundness(0.5).spacing(0.14)
            .grain("charcoal-grain", 0.9, 0.65).pressure(true, true),
        BrushSpec::new("pastel-chalk-edge", "Chalk Edge", BS::Pastel, BT::Textured)
            .size(22.0).opacity(0.8).hardness(0.6).roundness(0.35).angle(0.45).spacing(0.14)
            .grain("cold-press-paper", 0.85, 0.7),
        BrushSpec::new("pastel-oil-crayon", "Oil Pastel", BS::Pastel, BT::NaturalBlend)
            .size(24.0).opacity(0.92).hardness(0.75).spacing(0.12)
            .grain("charcoal-grain", 0.8, 0.45).wet(0.8, 0.4),
        BrushSpec::new("pastel-dust-blend", "Pastel Dust", BS::Pastel, BT::Textured)
            .size(44.0).opacity(0.48).hardness(0.2).spacing(0.16)
            .grain("stipple-fine", 0.9, 0.65).pressure(false, true),
        BrushSpec::new("pastel-conte", "Conte Crayon", BS::Pastel, BT::Textured)
            .size(16.0).opacity(0.9).hardness(0.72).roundness(0.55).spacing(0.12)
            .grain("charcoal-grain", 0.75, 0.6),

        // 14. Colorless (5 brushes)
        BrushSpec::new("colorless-soft-blend", "Colorless Soft Blender", BS::Colorless, BT::Colorless)
            .size(36.0).opacity(0.65).hardness(0.15).spacing(0.10)
            .nib("soft-round").smudge(0.55),
        BrushSpec::new("colorless-bristle-blend", "Colorless Bristle Blender", BS::Colorless, BT::Colorless)
            .size(32.0).opacity(0.75).hardness(0.55).spacing(0.12)
            .nib("bristle").smudge(0.68),
        BrushSpec::new("colorless-water-dilute", "Water Diluter", BS::Colorless, BT::Colorless)
            .size(42.0).opacity(0.55).hardness(0.25).spacing(0.12)
            .grain("watercolor-wash", 1.2, 0.45).smudge(0.6),
        BrushSpec::new("colorless-paper-burnish", "Paper Burnisher", BS::Colorless, BT::Colorless)
            .size(28.0).opacity(0.7).hardness(0.45).spacing(0.12)
            .grain("cold-press-paper", 0.9, 0.4).smudge(0.5),
        BrushSpec::new("colorless-sharpen-smudge", "Fine Detail Blender", BS::Colorless, BT::Colorless)
            .size(14.0).opacity(0.8).hardness(0.7).spacing(0.09)
            .nib("hard-round").smudge(0.62),

        // 15. Fine Art (5 brushes)
        BrushSpec::new("fine-oil-linen", "Linen Oil Brush", BS::FineArt, BT::SyntheticPaint)
            .size(34.0).opacity(0.94).hardness(0.72).spacing(0.10)
            .nib("bristle").grain("canvas-weave", 1.0, 0.42).wet(0.85, 0.52),
        BrushSpec::new("fine-tempera", "Egg Tempera", BS::FineArt, BT::NaturalBlend)
            .size(20.0).opacity(0.82).hardness(0.78).spacing(0.10)
            .grain("cold-press-paper", 0.95, 0.35).wet(0.75, 0.4),
        BrushSpec::new("fine-watercolor-mop", "Sable Watercolor Mop", BS::FineArt, BT::NaturalBlend)
            .size(52.0).opacity(0.38).flow(0.4).hardness(0.15).spacing(0.12)
            .grain("watercolor-wash", 1.4, 0.55).wet(0.7, 0.7),
        BrushSpec::new("fine-silverpoint", "Silverpoint Stylus", BS::FineArt, BT::Standard)
            .size(3.5).opacity(0.78).hardness(0.92).spacing(0.08)
            .grain("cold-press-paper", 0.65, 0.3).pressure(true, true),
        BrushSpec::new("fine-dry-scumble", "Dry Scumble", BS::FineArt, BT::Textured)
            .size(40.0).opacity(0.68).hardness(0.45).spacing(0.18)
            .nib("bristle").grain("canvas-weave", 1.15, 0.72),

        // 16. HalfTone (5 brushes)
        BrushSpec::new("half-dot-screen", "Halftone Dots", BS::HalfTone, BT::Textured)
            .size(38.0).opacity(0.92).hardness(0.85).spacing(0.18)
            .grain("halftone-dots", 0.9, 0.92),
        BrushSpec::new("half-fine-dots", "Fine Comic Dots", BS::HalfTone, BT::Textured)
            .size(28.0).opacity(0.88).hardness(0.88).spacing(0.16)
            .grain("halftone-dots", 0.55, 0.92),
        BrushSpec::new("half-grid-screen", "Halftone Grid", BS::HalfTone, BT::Textured)
            .size(40.0).opacity(0.88).hardness(0.85).spacing(0.18)
            .grain("halftone-grid", 0.9, 0.9),
        BrushSpec::new("half-hex-screen", "Hex Screen Tone", BS::HalfTone, BT::Textured)
            .size(42.0).opacity(0.86).hardness(0.85).spacing(0.18)
            .grain("hex-pattern", 0.75, 0.9),
        BrushSpec::new("half-stipple-tone", "Stipple Tone", BS::HalfTone, BT::Textured)
            .size(34.0).opacity(0.84).hardness(0.75).spacing(0.2)
            .grain("stipple-fine", 0.7, 0.9),

        // 17. Markers (5 brushes)
        BrushSpec::new("marker-chisel-broad", "Broad Chisel Marker", BS::Markers, BT::Marker)
            .size(34.0).opacity(0.7).hardness(0.92).roundness(0.3).angle(0.78)
            .spacing(0.08).blend(BM::Multiply),
        BrushSpec::new("marker-brush-nib", "Brush Nib Marker", BS::Markers, BT::Marker)
            .size(18.0).opacity(0.76).hardness(0.82).spacing(0.08)
            .pressure(true, false).blend(BM::Multiply),
        BrushSpec::new("marker-bullet-tip", "Bullet Tip Marker", BS::Markers, BT::Marker)
            .size(12.0).opacity(0.8).hardness(0.94).spacing(0.08)
            .blend(BM::Multiply),
        BrushSpec::new("marker-highlighter", "Neon Highlighter", BS::Markers, BT::Marker)
            .size(28.0).opacity(0.45).hardness(0.95).roundness(0.26).angle(0.5)
            .spacing(0.08).blend(BM::Screen),
        BrushSpec::new("marker-alcohol-blender", "Alcohol Blender Marker", BS::Markers, BT::Colorless)
            .size(24.0).opacity(0.6).hardness(0.55).spacing(0.10)
            .smudge(0.58),

        // 18. Special FX (10 brushes: Glow, Darken, Multiply, Burn, Dodge, Lighten, Overlay, Colorize, Starlight)
        BrushSpec::new("sfx-neon-glow", "Neon Glow Brush", BS::SpecialFx, BT::Glow)
            .size(26.0).opacity(0.9).hardness(0.28).spacing(0.08)
            .glow(1.85, BM::Glow),
        BrushSpec::new("sfx-soft-aura", "Soft Aura Glow", BS::SpecialFx, BT::Glow)
            .size(56.0).opacity(0.55).hardness(0.08).spacing(0.10)
            .glow(1.25, BM::Screen),
        BrushSpec::new("sfx-sparkle-starlight", "Sparkle Starlight", BS::SpecialFx, BT::Glow)
            .size(22.0).opacity(0.95).hardness(0.45).spacing(0.45)
            .scatter(1.55).jitter(0.72, 0.35, 1.0).glow(1.95, BM::Add),
        BrushSpec::new("sfx-darken", "Darken Brush", BS::SpecialFx, BT::Standard)
            .size(40.0).opacity(0.55).hardness(0.22).spacing(0.10)
            .pressure(true, true).blend(BM::Darken),
        BrushSpec::new("sfx-shadow-multiply", "Shadow Multiply", BS::SpecialFx, BT::Standard)
            .size(46.0).opacity(0.42).hardness(0.18).spacing(0.10)
            .pressure(true, true).blend(BM::Multiply),
        BrushSpec::new("sfx-color-burn", "Color Burn Shader", BS::SpecialFx, BT::Standard)
            .size(38.0).opacity(0.38).hardness(0.20).spacing(0.10)
            .pressure(true, true).blend(BM::ColorBurn),
        BrushSpec::new("sfx-highlight-dodge", "Highlight Dodge", BS::SpecialFx, BT::Glow)
            .size(34.0).opacity(0.45).hardness(0.20).spacing(0.10)
            .pressure(true, true).glow(0.85, BM::ColorDodge),
        BrushSpec::new("sfx-lighten-mist", "Lighten Mist", BS::SpecialFx, BT::Standard)
            .size(48.0).opacity(0.42).hardness(0.15).spacing(0.10)
            .pressure(true, true).blend(BM::Lighten),
        BrushSpec::new("sfx-overlay-contrast", "Overlay Contrast", BS::SpecialFx, BT::Standard)
            .size(44.0).opacity(0.38).hardness(0.20).spacing(0.10)
            .pressure(true, true).blend(BM::Overlay),
        BrushSpec::new("sfx-colorize-tint", "Colorize Tint", BS::SpecialFx, BT::Standard)
            .size(44.0).opacity(0.65).hardness(0.25).spacing(0.10)
            .pressure(true, true).blend(BM::Color),
    ];

    specs.into_iter().map(BrushSpec::build).collect()
}

fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        "custom-brush".to_string()
    } else {
        trimmed.to_string()
    }
}

fn base_type_tag(base_type: BrushBaseType) -> &'static str {
    match base_type {
        BrushBaseType::Standard => "standard",
        BrushBaseType::Marker => "marker",
        BrushBaseType::Eraser => "eraser",
        BrushBaseType::Colorless => "colorless",
        BrushBaseType::NaturalBlend => "natural-blend",
        BrushBaseType::Smudge => "smudge",
        BrushBaseType::SyntheticPaint => "synthetic-paint",
        BrushBaseType::Glow => "glow",
        BrushBaseType::Textured => "textured",
    }
}

pub fn create_diy_brush(
    base_type: BrushBaseType,
    name: &str,
    source: Option<&BrushPreset>,
) -> BrushPreset {
    let clean_name = if name.trim().is_empty() {
        format!("Custom {}", base_type_tag(base_type))
    } else {
        name.trim().to_string()
    };
    let id = format!("diy-{}-{}", base_type_tag(base_type), slugify(&clean_name));

    let mut brush = if let Some(src) = source {
        let mut cloned = src.clone();
        cloned.id = id;
        cloned.name = clean_name;
        cloned.base_type = base_type;
        cloned.is_custom = true;
        cloned
    } else {
        let mut b = BrushPreset {
            id,
            name: clean_name,
            set: BrushSetName::Basic,
            base_type,
            is_custom: true,
            ..Default::default()
        };
        match base_type {
            BrushBaseType::Standard => {
                b.size = 16.0;
                b.hardness = 0.85;
                b.spacing = 0.12;
            }
            BrushBaseType::Marker => {
                b.set = BrushSetName::Markers;
                b.size = 24.0;
                b.opacity = 0.72;
                b.roundness = 0.35;
                b.angle = 0.65;
                b.blend_mode = BlendMode::Multiply;
            }
            BrushBaseType::Eraser => {
                b.size = 28.0;
                b.opacity = 1.0;
                b.hardness = 0.8;
            }
            BrushBaseType::Colorless => {
                b.set = BrushSetName::Colorless;
                b.size = 32.0;
                b.opacity = 0.65;
                b.hardness = 0.25;
                b.smudge_strength = 0.55;
            }
            BrushBaseType::NaturalBlend => {
                b.set = BrushSetName::Artist;
                b.size = 30.0;
                b.opacity = 0.85;
                b.hardness = 0.6;
                b.paint_load = 0.85;
                b.color_mix = 0.45;
            }
            BrushBaseType::Smudge => {
                b.set = BrushSetName::Smudge;
                b.size = 30.0;
                b.opacity = 0.85;
                b.hardness = 0.35;
                b.smudge_strength = 0.78;
            }
            BrushBaseType::SyntheticPaint => {
                b.set = BrushSetName::SyntheticPaint;
                b.size = 32.0;
                b.opacity = 0.92;
                b.hardness = 0.75;
                b.nib_texture_id = Some("bristle".to_string());
                b.paint_load = 0.88;
                b.color_mix = 0.52;
            }
            BrushBaseType::Glow => {
                b.set = BrushSetName::Glow;
                b.size = 28.0;
                b.opacity = 0.85;
                b.hardness = 0.25;
                b.glow_intensity = 0.9;
                b.blend_mode = BlendMode::Glow;
                b.nib_texture_id = Some("soft-round".to_string());
            }
            BrushBaseType::Textured => {
                b.set = BrushSetName::Texture;
                b.size = 30.0;
                b.opacity = 0.88;
                b.hardness = 0.65;
                b.grain_texture_id = Some("cold-press-paper".to_string());
                b.grain_scale = 1.0;
                b.grain_depth = 0.7;
            }
        }
        b
    };

    // Ensure essential parameters are valid when cloning from a different base_type.
    match base_type {
        BrushBaseType::Smudge | BrushBaseType::Colorless if brush.smudge_strength <= 0.0 => {
            brush.smudge_strength = 0.65;
        }
        BrushBaseType::SyntheticPaint | BrushBaseType::NaturalBlend => {
            if brush.paint_load <= 0.0 {
                brush.paint_load = 0.85;
            }
            if brush.color_mix <= 0.0 {
                brush.color_mix = 0.45;
            }
        }
        BrushBaseType::Glow => {
            if brush.glow_intensity <= 0.0 {
                brush.glow_intensity = 0.85;
            }
            if brush.blend_mode == BlendMode::Normal {
                brush.blend_mode = BlendMode::Glow;
            }
        }
        BrushBaseType::Textured => {
            if brush.grain_texture_id.is_none() {
                brush.grain_texture_id = Some("cold-press-paper".to_string());
            }
            if brush.grain_depth <= 0.0 {
                brush.grain_depth = 0.65;
            }
        }
        _ => {}
    }

    brush
}

pub fn serialize_brush_pack(brushes: &[BrushPreset], pack_name: &str) -> Result<String, String> {
    let pack = BrushPackFile {
        format: "skbrushes".to_string(),
        version: 1,
        pack_name: pack_name.to_string(),
        brushes: brushes.to_vec(),
    };
    serde_json::to_string_pretty(&pack).map_err(|e| format!("Failed to serialize .skbrushes: {e}"))
}

pub fn parse_brush_pack(json: &str) -> Result<Vec<BrushPreset>, String> {
    let trimmed = json.trim();
    if trimmed.is_empty() {
        return Err("Empty .skbrushes payload".to_string());
    }

    if let Ok(pack) = serde_json::from_str::<BrushPackFile>(trimmed) {
        if pack.format != "skbrushes" {
            return Err(format!("Unsupported brush pack format: {}", pack.format));
        }
        return Ok(pack.brushes);
    }

    serde_json::from_str::<Vec<BrushPreset>>(trimmed)
        .map_err(|e| format!("Failed to parse .skbrushes JSON: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::textures::PROCEDURAL_TEXTURE_IDS;
    use crate::types::ALL_BRUSH_SETS;
    use std::collections::{HashMap, HashSet};

    const ALL_BASE_TYPES: [BrushBaseType; 9] = [
        BrushBaseType::Standard,
        BrushBaseType::Marker,
        BrushBaseType::Eraser,
        BrushBaseType::Colorless,
        BrushBaseType::NaturalBlend,
        BrushBaseType::Smudge,
        BrushBaseType::SyntheticPaint,
        BrushBaseType::Glow,
        BrushBaseType::Textured,
    ];

    #[test]
    fn factory_brushes_cover_all_17_sets_all_9_types_and_at_least_85_brushes() {
        let brushes = factory_brushes();
        assert!(
            brushes.len() >= 85,
            "expected >= 85 brushes, got {}",
            brushes.len()
        );

        let mut ids = HashSet::new();
        let mut per_set: HashMap<BrushSetName, usize> = HashMap::new();
        let mut seen_types = HashSet::new();
        let valid_tex: HashSet<&str> = PROCEDURAL_TEXTURE_IDS.into_iter().collect();

        for b in &brushes {
            assert!(ids.insert(b.id.clone()), "duplicate brush id: {}", b.id);
            assert!(!b.name.is_empty());
            assert!(!b.is_custom);
            assert!(b.size >= b.min_size && b.size <= b.max_size);
            *per_set.entry(b.set).or_insert(0) += 1;
            seen_types.insert(b.base_type);

            if let Some(ref nib) = b.nib_texture_id {
                assert!(valid_tex.contains(nib.as_str()), "invalid nib texture: {nib}");
            }
            if let Some(ref grain) = b.grain_texture_id {
                assert!(valid_tex.contains(grain.as_str()), "invalid grain texture: {grain}");
            }
        }

        assert_eq!(per_set.len(), ALL_BRUSH_SETS.len());
        for set in ALL_BRUSH_SETS {
            let count = per_set.get(&set).copied().unwrap_or(0);
            assert!(
                count >= 4,
                "brush set {:?} only has {} brushes (need >= 4)",
                set,
                count
            );
        }

        for bt in ALL_BASE_TYPES {
            assert!(
                seen_types.contains(&bt),
                "factory brushes missing base type {:?}",
                bt
            );
        }
    }

    #[test]
    fn create_diy_brush_supports_all_9_base_types_with_and_without_source() {
        let template = factory_brushes().into_iter().next().unwrap();

        for bt in ALL_BASE_TYPES {
            let fresh = create_diy_brush(bt, "My Custom Brush", None);
            assert!(fresh.is_custom);
            assert_eq!(fresh.base_type, bt);
            assert_eq!(fresh.name, "My Custom Brush");
            assert!(fresh.id.starts_with("diy-"));

            let cloned = create_diy_brush(bt, "Cloned Brush", Some(&template));
            assert!(cloned.is_custom);
            assert_eq!(cloned.base_type, bt);
            assert_eq!(cloned.name, "Cloned Brush");
            assert_ne!(cloned.id, template.id);
        }
    }

    #[test]
    fn skbrushes_pack_round_trip() {
        let brushes = factory_brushes();
        let subset = &brushes[..12];

        let json = serialize_brush_pack(subset, "Studio Pack").expect("serialize");
        assert!(json.contains("\"skbrushes\""));
        assert!(json.contains("\"Studio Pack\""));

        let parsed = parse_brush_pack(&json).expect("parse");
        assert_eq!(parsed.len(), subset.len());
        assert_eq!(parsed, subset);

        assert!(parse_brush_pack("").is_err());
        assert!(parse_brush_pack("{invalid json").is_err());
    }
}
