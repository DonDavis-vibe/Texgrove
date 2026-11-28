//! What the user set in the panel, in a form that goes into a snapshot and into a job's
//! parameters, and its translation into the kernel's settings.

use serde::{Deserialize, Serialize};
use texgrove_core::Mesh;
use texgrove_core::bvh::Bvh;
use texgrove_core::displace::Blend;
use texgrove_core::displace::Relief;
use texgrove_core::heightmap::Heightmap;
use texgrove_core::mask::{EXCLUDED, Mask, Op};
use texgrove_core::pattern::Pattern;
use texgrove_core::pipeline::{Finish, Layer};
use texgrove_core::project::{Mapping, Placement};
use texgrove_core::quality::{self, Quality};
use texgrove_core::select;
use texgrove_core::topology::Topology;

use crate::lang::tr;
use crate::work::Part;

/// How a texture goes onto a model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    /// A built-in pattern's id, or `own:<id>` for one of the user's pictures.
    pub texture: String,
    /// Blurs the texture over this part of a tile (percent): softens a photo's grain.
    pub smooth: f32,
    pub mapping: MappingChoice,
    /// The width of one tile in mm.
    pub tile: f32,
    /// From the texture's lowest to its highest point, in mm.
    pub depth: f32,
    pub relief: ReliefChoice,
    pub invert: bool,
    /// Degrees.
    pub rotation: f32,
    /// How soft seams and the way to a cap are, in percent.
    pub blend: f32,
    /// Where the stamp sits, in the coordinates of the model as shown.
    pub stamp: Option<StampAt>,
    /// A number that stays with the layer when others come and go: its strokes carry it.
    pub uid: u32,
    /// The layer's relief is added to the layers below instead of taking their place.
    pub add: bool,
    /// Texture only where the user marked it: a layer that starts empty.
    pub only_marked: bool,
    pub place: Place,
    /// Faces looking down within this many degrees stay smooth.
    pub bottom: f32,
    /// Faces looking up within this many degrees stay smooth.
    pub top: f32,
    pub quality: QualityChoice,
    pub format: Format,
}

impl Default for Recipe {
    fn default() -> Self {
        Recipe {
            texture: "knurl".into(),
            smooth: 0.0,
            mapping: MappingChoice::Triplanar,
            tile: 5.0,
            depth: 0.6,
            relief: ReliefChoice::Both,
            invert: false,
            rotation: 0.0,
            blend: 20.0,
            stamp: None,
            uid: 0,
            add: false,
            only_marked: false,
            place: Place::All,
            bottom: 5.0,
            top: 0.0,
            quality: QualityChoice::Normal,
            format: Format::ThreeMf,
        }
    }
}

/// Where a stamp was put: a point on the model and the way the surface faces there.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StampAt {
    pub centre: [f32; 3],
    pub normal: [f32; 3],
}

/// What a model brings to a recipe: the user's strokes on it, already in its own coordinates,
/// and, for an object of a project, where that object stands.
pub struct On<'a> {
    pub ops: &'a [Op],
    pub part: Option<&'a Part>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MappingChoice {
    #[default]
    Triplanar,
    Cubic,
    Cylindrical,
    Outline,
    Spherical,
    Stamp,
    Xy,
    Xz,
    Yz,
}

impl MappingChoice {
    pub const ALL: [MappingChoice; 9] = [
        MappingChoice::Triplanar,
        MappingChoice::Cubic,
        MappingChoice::Cylindrical,
        MappingChoice::Outline,
        MappingChoice::Spherical,
        MappingChoice::Xy,
        MappingChoice::Xz,
        MappingChoice::Yz,
        MappingChoice::Stamp,
    ];

    pub fn id(self) -> &'static str {
        match self {
            MappingChoice::Triplanar => "triplanar",
            MappingChoice::Cubic => "cubic",
            MappingChoice::Cylindrical => "cylindrical",
            MappingChoice::Outline => "outline",
            MappingChoice::Spherical => "spherical",
            MappingChoice::Xy => "xy",
            MappingChoice::Xz => "xz",
            MappingChoice::Yz => "yz",
            MappingChoice::Stamp => "stamp",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MappingChoice::Triplanar => tr("Rundum (triplanar)", "All round (triplanar)"),
            MappingChoice::Cubic => tr("Würfel", "Box"),
            MappingChoice::Cylindrical => tr("Zylinder", "Cylinder"),
            MappingChoice::Outline => tr("Umriss (wie ein Band herum)", "Outline (round like a band)"),
            MappingChoice::Spherical => tr("Kugel", "Sphere"),
            MappingChoice::Xy => tr("Von oben", "From above"),
            MappingChoice::Xz => tr("Von vorn", "From the front"),
            MappingChoice::Yz => tr("Von der Seite", "From the side"),
            MappingChoice::Stamp => tr("Stempel (einmal, per Klick setzen)", "Stamp (once, placed by a click)"),
        }
    }

    pub fn from_id(id: &str) -> Option<MappingChoice> {
        MappingChoice::ALL.into_iter().find(|m| m.id() == id)
    }

    /// Whether the mapping has a seam or a cap to blend.
    pub fn blends(self) -> bool {
        matches!(self, MappingChoice::Cubic | MappingChoice::Cylindrical | MappingChoice::Outline)
    }

    /// The kernel's mapping; `blend` (0 to 1) softens seams and the way from side to cap, and
    /// `stamp` is where a stamp sits (its centre and the way it faces). A stamp not placed yet
    /// lands nowhere.
    fn mapping(self, blend: f32, stamp: Option<([f32; 3], [f32; 3])>) -> Mapping {
        let blend = blend.clamp(0.0, 1.0);
        match self {
            MappingChoice::Triplanar => Mapping::default(),
            MappingChoice::Cubic => Mapping::Cubic { blend },
            MappingChoice::Cylindrical => Mapping::Cylindrical { cap_degrees: 30.0, cap_blend: 40.0 * blend },
            MappingChoice::Outline => Mapping::Outline { cap_degrees: 30.0, cap_blend: 40.0 * blend },
            MappingChoice::Spherical => Mapping::Spherical,
            MappingChoice::Xy => Mapping::PlanarXY,
            MappingChoice::Xz => Mapping::PlanarXZ,
            MappingChoice::Yz => Mapping::PlanarYZ,
            MappingChoice::Stamp => {
                let (centre, normal) = stamp.unwrap_or(([1e9; 3], [0.0, 0.0, 1.0]));
                Mapping::Stamp { centre, normal }
            }
        }
    }
}

/// Which way the relief goes from the surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ReliefChoice {
    /// Bright parts out, dark parts in: the part keeps its volume.
    #[default]
    Both,
    /// Only outwards.
    Raise,
    /// Only inwards: the part keeps its outline.
    Sink,
}

impl ReliefChoice {
    pub const ALL: [ReliefChoice; 3] = [ReliefChoice::Both, ReliefChoice::Raise, ReliefChoice::Sink];

    pub fn id(self) -> &'static str {
        match self {
            ReliefChoice::Both => "both",
            ReliefChoice::Raise => "raise",
            ReliefChoice::Sink => "sink",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ReliefChoice::Both => tr("Rein und raus", "In and out"),
            ReliefChoice::Raise => tr("Nur raus", "Only out"),
            ReliefChoice::Sink => tr("Nur rein", "Only in"),
        }
    }

    pub fn from_id(id: &str) -> Option<ReliefChoice> {
        ReliefChoice::ALL.into_iter().find(|r| r.id() == id)
    }
}

/// Where on the model the texture goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    #[default]
    All,
    Outside,
    Inside,
}

impl Place {
    pub const ALL: [Place; 3] = [Place::All, Place::Outside, Place::Inside];

    pub fn id(self) -> &'static str {
        match self {
            Place::All => "all",
            Place::Outside => "outside",
            Place::Inside => "inside",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Place::All => tr("Überall", "Everywhere"),
            Place::Outside => tr("Nur außen", "Outside only"),
            Place::Inside => tr("Nur innen", "Inside only"),
        }
    }

    pub fn from_id(id: &str) -> Option<Place> {
        Place::ALL.into_iter().find(|p| p.id() == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum QualityChoice {
    Draft,
    #[default]
    Normal,
    Fine,
}

impl QualityChoice {
    pub const ALL: [QualityChoice; 3] = [QualityChoice::Draft, QualityChoice::Normal, QualityChoice::Fine];

    pub fn id(self) -> &'static str {
        match self {
            QualityChoice::Draft => "draft",
            QualityChoice::Normal => "normal",
            QualityChoice::Fine => "fine",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            QualityChoice::Draft => tr("Entwurf", "Draft"),
            QualityChoice::Normal => tr("Normal", "Normal"),
            QualityChoice::Fine => tr("Fein", "Fine"),
        }
    }

    pub fn from_id(id: &str) -> Option<QualityChoice> {
        QualityChoice::ALL.into_iter().find(|q| q.id() == id)
    }

    fn quality(self) -> Quality {
        match self {
            QualityChoice::Draft => Quality::Draft,
            QualityChoice::Normal => Quality::Normal,
            QualityChoice::Fine => Quality::Fine,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    #[default]
    #[serde(rename = "3mf")]
    ThreeMf,
    Stl,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::ThreeMf => "3mf",
            Format::Stl => "stl",
        }
    }
}

/// How fine to work for the file to keep: the first layer's quality, for the finest thing any
/// layer shows, on this nozzle.
pub fn finish(layers: &[Recipe], maps: &[Heightmap], nozzle: f32) -> Finish {
    let feature = layers.iter().zip(maps).map(|(layer, map)| layer.feature(map)).fold(f32::INFINITY, f32::min);
    let quality = layers.first().map_or(Quality::Normal, |layer| layer.quality.quality());
    quality::finish(quality, if feature.is_finite() { feature } else { 1.0 }, nozzle)
}

/// How fine to work for a quick look: at most about `budget` triangles, nothing reduced.
pub fn preview_finish(layers: &[Recipe], maps: &[Heightmap], nozzle: f32, budget: usize) -> Finish {
    let feature = layers.iter().zip(maps).map(|(layer, map)| layer.feature(map)).fold(f32::INFINITY, f32::min);
    let draft = quality::finish(Quality::Draft, if feature.is_finite() { feature } else { 1.0 }, nozzle);
    Finish { max_triangles: budget, triangles: usize::MAX, tolerance: 0.0, ..draft }
}

/// A pattern's name for people.
pub fn pattern_label(pattern: Pattern) -> &'static str {
    match pattern {
        Pattern::Knurl => tr("Rändel", "Knurl"),
        Pattern::Grooves => tr("Rillen", "Grooves"),
        Pattern::Ribs => tr("Rippen", "Ribs"),
        Pattern::Stripes => tr("Streifen", "Stripes"),
        Pattern::Dots => tr("Noppen", "Dots"),
        Pattern::Hexagons => tr("Waben", "Hexagons"),
        Pattern::Voronoi => tr("Zellen", "Cells"),
        Pattern::Noise => tr("Rauschen", "Noise"),
        Pattern::Bricks => tr("Ziegel", "Bricks"),
        Pattern::Weave => tr("Geflecht", "Weave"),
    }
}

impl Recipe {
    /// The built-in pattern, if the texture is one.
    pub fn pattern(&self) -> Option<Pattern> {
        Pattern::from_id(&self.texture)
    }

    /// The height map of the texture, smoothed as asked.
    pub fn map(&self) -> Result<Heightmap, String> {
        let map = crate::textures::map(&self.texture)?;
        let radius = self.smooth.clamp(0.0, 25.0) / 100.0 * map.width() as f32;
        Ok(if radius >= 0.5 { map.blurred(radius, texgrove_core::heightmap::Tiling::Repeat) } else { map })
    }

    /// The size of the finest thing the texture shows, in mm.
    pub fn feature(&self, map: &Heightmap) -> f32 {
        let detail = match self.pattern() {
            Some(pattern) if self.smooth <= 0.0 => pattern.detail(),
            _ => map.detail(),
        };
        self.tile.max(0.1) * detail
    }

    fn relief(&self) -> Relief {
        let midlevel = match self.relief {
            ReliefChoice::Both => 0.5,
            ReliefChoice::Raise => 0.0,
            ReliefChoice::Sink => 1.0,
        };
        Relief { depth: self.depth.max(0.0), midlevel, invert: self.invert }
    }

    /// Where on `source` (a welded mesh) the texture goes: what the settings say, then the
    /// user's strokes on top.
    pub fn mask(&self, source: &Mesh, on: &On) -> Mask {
        let mut mask = Mask { bottom_degrees: self.bottom, top_degrees: self.top, ..Mask::default() };
        // Marked is a place of its own: the marks alone say where (an "outside only" kept from
        // before, when both could be set, no longer counts).
        if self.place != Place::All && !self.only_marked {
            let inside = select::inside(source, &Topology::build(source), &Bvh::build(source), 30.0);
            let wanted = self.place == Place::Inside;
            mask.faces = inside.iter().map(|inside| if *inside == wanted { 0 } else { EXCLUDED }).collect();
        }
        // A click on the textured preview lies off the model's own surface by the relief at most.
        mask.apply_ops(source, on.ops, self.depth.max(0.0) + 1.0);
        mask.only_picked = self.only_marked;
        mask
    }

    /// The layer for the kernel: this recipe on `source` (a welded mesh) with its height map.
    pub fn layer<'a>(&self, source: &Mesh, map: &'a Heightmap, on: &On) -> Layer<'a> {
        let stamp = self.stamp.filter(|_| self.mapping == MappingChoice::Stamp).map(|at| {
            let (centre, normal) = match on.part {
                Some(part) => (part.to_local(at.centre), part.dir_to_local(at.normal)),
                None => (at.centre, at.normal),
            };
            // The click hit the textured preview: its relief tilts the face that was hit and
            // lifts the point. The model's own surface there says how the stamp sits.
            match Bvh::build(source).closest(source, centre) {
                Some((triangle, point, distance)) if distance <= self.depth.max(0.0) + 1.0 => {
                    let facing = texgrove_core::normals::face_normal(source, triangle as usize);
                    (point, if texgrove_core::vec::dot(facing, normal) > 0.2 { facing } else { normal })
                }
                _ => (centre, normal),
            }
        });
        Layer {
            map,
            mapping: self.mapping.mapping(self.blend / 100.0, stamp),
            placement: Placement { tile: self.tile.max(0.1), rotation: self.rotation, ..Placement::default() },
            relief: self.relief(),
            mask: self.mask(source, on),
            blend: if self.add { Blend::Add } else { Blend::Cover },
        }
    }

    /// What the settings were, in words, for the note on the file.
    pub fn describe(&self, on_strokes: usize) -> String {
        use crate::lang::number;
        let mut parts = vec![
            crate::textures::name(&self.texture),
            crate::tf!("Kachel {} mm", "tile {} mm", number(self.tile, 1)),
            crate::tf!("Tiefe {} mm", "depth {} mm", number(self.depth, 2)),
            self.relief.label().to_lowercase(),
            self.mapping.label().to_owned(),
        ];
        // Marked says where by itself (below).
        if !self.only_marked {
            parts.push(self.place.label().to_lowercase());
        }
        if self.rotation != 0.0 {
            parts.push(crate::tf!("gedreht um {}°", "turned by {}°", number(self.rotation, 0)));
        }
        if self.smooth > 0.0 {
            parts.push(crate::tf!("geglättet {} %", "smoothed {} %", number(self.smooth, 1)));
        }
        if self.invert {
            parts.push(tr("umgekehrt", "inverted").into());
        }
        if self.only_marked {
            parts.push(tr("nur auf markierten Flächen", "only on marked surfaces").into());
        }
        if self.add {
            parts.push(tr("zu den Ebenen darunter addiert", "added to the layers below").into());
        }
        if self.bottom > 0.0 {
            parts.push(crate::tf!("Unterseite frei ({}°)", "bottom left smooth ({}°)", number(self.bottom, 0)));
        }
        if self.top > 0.0 {
            parts.push(crate::tf!("Oberseite frei ({}°)", "top left smooth ({}°)", number(self.top, 0)));
        }
        if on_strokes > 0 {
            parts.push(crate::tf!("{} Markierung(en) von Hand", "{} mark(s) by hand", on_strokes));
        }
        parts.push(crate::tf!("Qualität {}", "quality {}", self.quality.label()));
        if let Some(credit) = crate::textures::credit(&self.texture) {
            parts.push(crate::tf!("Textur: {}", "texture: {}", credit));
        }
        parts.join(", ")
    }
}
