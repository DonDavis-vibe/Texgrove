//! The panel: which models, which texture, how and where; a 3D view of the result; and the
//! button that makes the files.

use std::cell::RefCell;

use meshgrove_plugin_api::guest::{self, GuestPanel, MeshData, library};
use meshgrove_plugin_api::ui::{
    Choice, Effect, Event, FormRow, JobSpec, Level, MeshOverlay, MeshPaint, Node, PaintTool, StrokePhase, Tab,
    TableColumn, TableRow, TextStyle, Unit, View,
};
use meshgrove_plugin_api::{Bundle, BundleItem, BundleList, HostInfo, ListKind};
use serde::{Deserialize, Serialize};

use crate::lang::{self, tr};
use crate::recipe::{Format, MappingChoice, Place, QualityChoice, Recipe, ReliefChoice, StampAt};
use crate::tf;
use crate::work::{self, ExportJob, Exported, PaintOp, PreviewJob, Source, Stroke};

/// What the panel holds. What is not marked to be skipped comes back after a restart.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelState {
    /// What the state was written by: [`STATE_VERSION`]; none (0) is Texgrove 1.1 or before,
    /// whose steps and marks [`PanelState::migrate`] reads anew.
    pub version: u32,
    pub sources: Vec<Source>,
    /// The source shown in the 3D view.
    pub selected: usize,
    /// The textures on the model, the lowest first; never empty.
    pub layers: Vec<Recipe>,
    /// The layer the settings show and the tools paint for.
    pub active: usize,
    /// Show the model as it is instead of textured.
    pub plain: bool,
    /// The gallery group shown.
    pub group: String,
    /// What the left mouse button does in the 3D view.
    pub tool: Tool,
    /// The brush's radius in mm and how much of it marks fully, in percent.
    pub brush: f32,
    /// Where "Mark a surface" ends a surface: at edges sharper than this (degrees; 0 means the
    /// usual 30).
    pub fill_degrees: f32,
    pub hardness: f32,
    /// The step in front: model, texture, where, make.
    pub tab: usize,
    /// The furthest step the user went to: the steps before it carry a tick.
    pub reached: usize,
    /// The rarer texture settings are unfolded.
    #[serde(skip)]
    more: bool,
    /// What the user looks for among the textures (all groups).
    #[serde(skip)]
    texture_search: String,
    /// The notes stand in full under the tools.
    #[serde(skip)]
    show_notes: bool,
    /// Put what is made onto a print list as well, and the list's name (none: [`LIST`]).
    pub to_list: bool,
    pub list_name: String,
    /// Strokes taken back, newest last, for "redo".
    #[serde(skip)]
    undone: Vec<Stroke>,
    /// The brush stroke being drawn.
    #[serde(skip)]
    stroke: Vec<PaintOp>,
    /// What the user typed into the search field, what it found, and whether it found nothing.
    #[serde(skip)]
    search: String,
    #[serde(skip)]
    results: Vec<Source>,
    #[serde(skip)]
    nothing_found: bool,
    #[serde(skip)]
    view: ViewState,
    #[serde(skip)]
    batch: Batch,
    #[serde(skip)]
    message: Option<(Level, String)>,
    #[serde(skip)]
    host: Host,
}

/// The version of [`PanelState`] this Texgrove writes.
const STATE_VERSION: u32 = 2;

/// What the left mouse button does in the 3D view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    /// Turns the model, as everywhere in Meshgrove.
    #[default]
    Off,
    /// A click marks a whole smooth surface.
    Fill,
    /// Dragging marks what the brush touches.
    Brush,
    /// A click turns the model so the face that was hit lies on the bed.
    Lay,
}

/// The colour of what gets no texture, and of fresh marks until the preview has caught up.
/// The print list Texgrove's files go onto when the user names none.
const LIST: &str = "Texgrove";
const LEFT_OUT: &str = "#f0883e";
const INCLUDED: &str = "#3fb950";

/// What the 3D view shows and the preview being made.
#[derive(Debug, Default)]
struct ViewState {
    /// The preview file shown (below `/data/preview`), and how often it changed.
    shown: Option<String>,
    revision: u64,
    /// The model it shows, by its reference.
    shown_of: String,
    /// The file saying which of its triangles get no texture, and how often that changed.
    marks: Option<String>,
    marks_revision: u64,
    /// The preview job running: its key, and how far it is.
    running: Option<(String, f32, String)>,
    /// Why the last preview failed.
    failed: Option<String>,
    /// What the last preview had to say about the result.
    warnings: Vec<String>,
}

/// Making the files: what is left, what is done, what failed.
#[derive(Debug, Default)]
struct Batch {
    /// Sources still to do, in order.
    queue: Vec<usize>,
    /// The one being made, with its progress.
    current: Option<(usize, f32, String)>,
    /// Done but not yet handed over: the source and what came of it.
    done: Vec<(usize, Exported)>,
    failed: Vec<(usize, String)>,
    /// What the finished files had to say.
    warned: Vec<(usize, String)>,
    /// Files handed over so far in this batch, and how many of them came from outside the
    /// library (those go into a folder of their own, the others beside their originals).
    handed: usize,
    outside: usize,
}

#[derive(Debug, Clone)]
struct Host {
    nozzle: f32,
    bed: Option<[f32; 2]>,
}

impl Default for Host {
    fn default() -> Self {
        Host { nozzle: 0.4, bed: None }
    }
}

pub struct TexturePanel {
    state: RefCell<PanelState>,
}

impl TexturePanel {
    fn effects(&self, event: Event) -> Vec<Effect> {
        let mut s = self.state.borrow_mut();
        let mut effects = Vec::new();
        let mut changed = false;
        match event {
            Event::HostChanged { info } => {
                s.host_changed(&info);
                changed = true;
            }
            Event::ModelsOpened { ids } => {
                // The first of them shows, also when it was in the list already.
                let mut first = None;
                for id in ids {
                    let at = s.add(Source { name: file_name(&id), reference: id, ..Source::default() });
                    first.get_or_insert(at);
                }
                if let Some(first) = first {
                    s.undone.clear();
                    s.selected = first;
                    // The model is chosen: on to its texture.
                    if s.tab == STEP_MODEL {
                        s.go_to(STEP_TEXTURE);
                    }
                }
                changed = true;
            }
            Event::FilePicked { id, name, path } if id == "picture" => match crate::textures::add(&path, &name) {
                Ok(texture) => {
                    s.recipe_mut().texture = texture;
                    s.group = "own".into();
                    changed = true;
                }
                Err(e) => s.message = Some((Level::Error, e)),
            },
            Event::FilePicked { name, path, .. } => {
                s.selected = s.add(Source { reference: path, name, ..Source::default() });
                s.undone.clear();
                // As from the gallery: the model is chosen, on to its texture.
                if s.tab == STEP_MODEL {
                    s.go_to(STEP_TEXTURE);
                }
                changed = true;
            }
            Event::Click { id } => {
                if let Some(texture) = id.strip_prefix("texture:") {
                    s.recipe_mut().texture = texture.to_owned();
                    changed = true;
                }
                match id.as_str() {
                    "pick" => effects.push(Effect::OpenFileDialog {
                        id: "model".into(),
                        title: Some(tr("Modell wählen", "Choose a model").into()),
                        extensions: ["stl", "3mf", "obj", "ply", "step", "stp", "glb", "gltf"]
                            .map(String::from)
                            .to_vec(),
                        multiple: true,
                        into: meshgrove_plugin_api::ui::PickInto::Data,
                    }),
                    "remove" if s.selected < s.sources.len() && s.batch.idle() => {
                        let at = s.selected;
                        s.sources.remove(at);
                        s.selected = s.selected.min(s.sources.len().saturating_sub(1));
                        changed = true;
                    }
                    "own" => effects.push(Effect::OpenFileDialog {
                        id: "picture".into(),
                        title: Some(
                            tr("Bild als Textur wählen (hell = hoch)", "Choose a picture as texture (bright = high)")
                                .into(),
                        ),
                        extensions: ["png", "jpg", "jpeg"].map(String::from).to_vec(),
                        multiple: false,
                        into: meshgrove_plugin_api::ui::PickInto::Data,
                    }),
                    "star" => {
                        let texture = s.recipe().texture.clone();
                        if let Err(e) = crate::textures::toggle_favourite(&texture) {
                            s.message = Some((Level::Error, e));
                        }
                    }
                    "forget" if s.recipe().texture.starts_with(crate::textures::OWN) => {
                        let texture = s.recipe().texture.clone();
                        if let Err(e) = crate::textures::remove(&texture) {
                            s.message = Some((Level::Error, e));
                        }
                        s.recipe_mut().texture = "knurl".into();
                        changed = true;
                    }
                    "plain" => {
                        s.plain = !s.plain;
                        changed = true;
                    }
                    "undo" => {
                        let at = s.selected;
                        if let Some(stroke) = s.sources.get_mut(at).and_then(|source| source.strokes.pop()) {
                            s.undone.push(stroke);
                            changed = true;
                        }
                    }
                    "redo" => {
                        if let Some(stroke) = s.undone.pop() {
                            let at = s.selected;
                            if let Some(source) = s.sources.get_mut(at) {
                                source.strokes.push(stroke);
                                changed = true;
                            }
                        }
                    }
                    "clear_marks" => {
                        s.add_stroke(vec![PaintOp::Clear]);
                        changed = true;
                    }
                    "add_layer" if s.layers.len() < 4 => {
                        let uid = s.layers.iter().map(|layer| layer.uid).max().unwrap_or(0) + 1;
                        let (quality, format) = (s.layers[0].quality, s.layers[0].format);
                        // A new layer starts empty: it goes where the user marks surfaces for it.
                        s.layers.push(Recipe {
                            uid,
                            only_marked: true,
                            texture: "hexagons".into(),
                            quality,
                            format,
                            ..Recipe::default()
                        });
                        s.active = s.layers.len() - 1;
                        s.group.clear();
                        s.tool = Tool::Fill;
                        changed = true;
                    }
                    "remove_layer" if s.layers.len() > 1 => {
                        let at = s.active.min(s.layers.len() - 1);
                        s.remove_layer(at);
                        changed = true;
                    }
                    "upright" => {
                        let at = s.selected;
                        if let Some(source) = s.sources.get_mut(at).filter(|source| source.turned.is_some()) {
                            source.turned = None;
                            source.strokes.clear();
                            s.undone.clear();
                            s.layers.iter_mut().for_each(|layer| layer.stamp = None);
                            changed = true;
                        }
                    }
                    "unstamp" => {
                        s.recipe_mut().stamp = None;
                        changed = true;
                    }
                    "apply" => effects.extend(s.start_batch()),
                    pick if pick.starts_with("layer_pick:") => {
                        if let Some(i) = pick[11..].parse::<usize>().ok().filter(|&i| i < s.layers.len()) {
                            s.active = i;
                            s.group.clear();
                        }
                    }
                    gone if gone.starts_with("remove_layer:") && s.layers.len() > 1 => {
                        if let Some(i) = gone[13..].parse::<usize>().ok().filter(|&i| i < s.layers.len()) {
                            s.remove_layer(i);
                            changed = true;
                        }
                    }
                    "step_back" => {
                        let to = s.tab.min(STEP_MAKE).saturating_sub(1);
                        s.go_to(to);
                    }
                    "step_next" => {
                        let to = (s.tab + 1).min(STEP_MAKE);
                        s.go_to(to);
                    }
                    "more" => s.more = !s.more,
                    "notes" => s.show_notes = !s.show_notes,
                    "cancel" => {
                        if let Some((i, ..)) = s.batch.current {
                            effects.push(Effect::CancelJob { job: format!("export:{i}") });
                        }
                        s.batch = Batch::default();
                        s.message = Some((Level::Info, tr("Abgebrochen", "Cancelled").into()));
                    }
                    _ => {}
                }
            }
            Event::MeshPick { hit: Some(hit), shift, .. } => {
                if s.tool == Tool::Lay {
                    let at = s.selected;
                    if let Some(source) = s.sources.get_mut(at).filter(|source| source.parts.is_empty()) {
                        source.lay_on(hit.normal);
                        s.undone.clear();
                        // A stamp sat on the model as it stood before.
                        s.layers.iter_mut().for_each(|layer| layer.stamp = None);
                        s.tool = Tool::Off;
                        changed = true;
                    }
                } else if s.tool == Tool::Fill {
                    // What a mark means is the layer's (see `Source::ops`).
                    let degrees = s.fill_degrees();
                    s.add_stroke(vec![PaintOp::Fill {
                        point: hit.point,
                        normal: hit.normal,
                        old_include: None,
                        erase: shift,
                        degrees,
                    }]);
                    changed = true;
                } else if s.tool == Tool::Off && s.recipe().mapping == MappingChoice::Stamp {
                    s.recipe_mut().stamp = Some(StampAt { centre: hit.point, normal: hit.normal });
                    changed = true;
                }
            }
            Event::MeshStroke { phase, erase, hits, .. } => {
                if s.tool == Tool::Brush {
                    let (radius, hardness) = (s.brush_radius(), s.hardness.clamp(0.0, 100.0) / 100.0);
                    s.stroke.extend(hits.iter().map(|hit| PaintOp::Dab {
                        centre: hit.point,
                        normal: hit.normal,
                        radius,
                        hardness,
                        old_include: None,
                        erase,
                    }));
                    if phase == StrokePhase::End && !s.stroke.is_empty() {
                        let ops = std::mem::take(&mut s.stroke);
                        s.add_stroke(ops);
                        changed = true;
                    }
                }
            }
            Event::TableSelect { id, row: Some(row) } => match id.as_str() {
                "sources" => {
                    if let Ok(i) = row.parse::<usize>()
                        && i < s.sources.len()
                    {
                        s.undone.clear();
                        s.selected = i;
                        changed = true;
                    }
                }
                "results" => {
                    if let Some(found) = row.parse::<usize>().ok().and_then(|i| s.results.get(i).cloned()) {
                        s.selected = s.add(found);
                        s.undone.clear();
                        changed = true;
                    }
                }
                _ => {}
            },
            Event::Changed { id, value } => {
                changed = s.change(&id, &value);
            }
            Event::JobProgress { job, fraction, message } => {
                if job.starts_with("preview:") {
                    if let Some(running) = &mut s.view.running {
                        (running.1, running.2) = (fraction, message);
                    }
                } else if let Some(current) = &mut s.batch.current {
                    (current.1, current.2) = (fraction, message);
                }
            }
            Event::JobFinished { job, result, error } => {
                if let Some(key) = job.strip_prefix("preview:") {
                    s.preview_finished(key, result, error);
                    changed = true;
                } else if job.starts_with("export:") {
                    effects.extend(s.export_finished(result, error));
                }
            }
            Event::BundleFinished { outcome, .. } => {
                use meshgrove_plugin_api::ui::BundleOutcome;
                // Where the files went, and the print list if they were put on one.
                let landed = |s: &PanelState| {
                    let mut text: String = match (s.batch.handed, s.batch.outside) {
                        (1, 0) => tr(
                            "Die Datei liegt neben ihrem Original in der Bibliothek",
                            "The file is in the library, beside its original",
                        )
                        .into(),
                        (n, 0) => tf!(
                            "{} Dateien liegen neben ihren Originalen in der Bibliothek",
                            "{} files are in the library, each beside its original",
                            n
                        ),
                        (1, _) => tr(
                            "Die Datei liegt im Ordner „Texgrove“ der Bibliothek",
                            "The file is in the library's folder “Texgrove”",
                        )
                        .into(),
                        (n, _) => tf!("{} Dateien liegen in der Bibliothek", "{} files are in the library", n),
                    };
                    if s.to_list {
                        text += &tf!(" und auf der Druckliste „{}“", " and on the print list “{}”", s.print_list());
                    }
                    text
                };
                s.message = Some(match outcome {
                    BundleOutcome::Applied { .. } => (Level::Success, landed(&s)),
                    BundleOutcome::Queued => (Level::Info, tr("Wartet in der Prüfung", "Waiting in the review").into()),
                    BundleOutcome::Refused => (
                        Level::Error,
                        tr(
                            "Texgrove darf keine Dateien in die Bibliothek legen (Einstellungen → Plugins)",
                            "Texgrove may not put files into the library (Settings → Plugins)",
                        )
                        .into(),
                    ),
                    BundleOutcome::Failed { error } => (Level::Error, error),
                });
            }
            _ => {}
        }
        if changed {
            effects.extend(s.preview_effects());
        }
        effects
    }
}

impl PanelState {
    fn host_changed(&mut self, info: &HostInfo) {
        lang::set(&info.language);
        let printer = info.printers.first();
        self.host = Host {
            nozzle: printer.and_then(|p| p.nozzle).filter(|n| *n > 0.0).unwrap_or(0.4),
            bed: printer.map(|p| [p.bed[0], p.bed[1]]),
        };
    }

    /// Adds a model unless it is there already; a 3MF with the objects it is made of.
    /// Puts a model into the list, unless it is there already, and says where it stands.
    fn add(&mut self, mut source: Source) -> usize {
        if let Some(i) = self.sources.iter().position(|s| s.reference == source.reference) {
            return i;
        }
        source.find_parts();
        self.sources.push(source);
        self.sources.len() - 1
    }

    /// Takes layer `at` away with its marks; the one after it (or before) comes in front.
    fn remove_layer(&mut self, at: usize) {
        if self.layers.len() < 2 || at >= self.layers.len() {
            return;
        }
        let gone = self.layers.remove(at).uid;
        for source in &mut self.sources {
            source.strokes.retain(|stroke| stroke.layer != gone);
        }
        self.undone.clear();
        // The one in front stays in front, if it was not the one taken away.
        if self.active > at || self.active >= self.layers.len() {
            self.active = self.active.saturating_sub(1).min(self.layers.len() - 1);
        }
        self.group.clear();
    }

    /// One line for layer `i`: its size, how it lies on the ones below, where.
    fn layer_line(&self, i: usize) -> String {
        let l = &self.layers[i];
        let mut parts = vec![format!("{} × {} mm", lang::number(l.tile, 1), lang::number(l.depth, 2))];
        if i > 0 {
            parts.push(if l.add { tr("kommt dazu", "added") } else { tr("deckt ab", "covers") }.into());
        }
        parts.push(if l.only_marked {
            tr("nur markierte Flächen", "only marked surfaces").to_owned()
        } else {
            l.place.label().to_lowercase()
        });
        parts.join(" · ")
    }

    /// A state of Texgrove 1.1 or before, read as this one means it:
    /// - The steps were Texture, Where, Models, File; now Model, Texture, Where, Make.
    /// - A mark said itself whether it was "texture only here" or "no texture here"; now the
    ///   layer says it for all its marks. A layer whose marks asked for texture only there (on
    ///   every model) goes only on the marked surfaces now, as it did; on such a layer a "no
    ///   texture here" mark takes the texture away again, as an eraser. Where the models of a
    ///   layer disagree, a note says to look at its marks.
    fn migrate(&mut self) {
        self.tab = match self.tab {
            0 => STEP_TEXTURE,
            1 => STEP_WHERE,
            2 => STEP_MODEL,
            _ => STEP_MAKE,
        };
        self.reached = self.reached.max(self.tab);
        let sources = &mut self.sources;
        let mut moved = Vec::new();
        let mut unclear = Vec::new();
        for (n, layer) in self.layers.iter_mut().enumerate() {
            let uid = layer.uid;
            let picks = |source: &Source| {
                source.strokes.iter().filter(|stroke| stroke.layer == uid).flat_map(|stroke| &stroke.ops).any(|op| {
                    matches!(
                        op,
                        PaintOp::Fill { old_include: Some(true), erase: false, .. }
                            | PaintOp::Dab { old_include: Some(true), erase: false, .. }
                    )
                })
            };
            let picking = sources.iter().filter(|source| picks(source)).count();
            if !layer.only_marked && picking > 0 {
                if picking == sources.len() {
                    layer.only_marked = true;
                    layer.place = Place::All;
                    moved.push(n + 1);
                } else {
                    unclear.push(n + 1);
                }
            }
            if layer.only_marked {
                for op in sources
                    .iter_mut()
                    .flat_map(|source| &mut source.strokes)
                    .filter(|stroke| stroke.layer == uid)
                    .flat_map(|stroke| &mut stroke.ops)
                {
                    if let PaintOp::Fill { old_include: Some(false), erase, .. }
                    | PaintOp::Dab { old_include: Some(false), erase, .. } = op
                    {
                        *erase = true;
                    }
                }
            }
        }
        for op in sources.iter_mut().flat_map(|source| &mut source.strokes).flat_map(|stroke| &mut stroke.ops) {
            if let PaintOp::Fill { old_include, .. } | PaintOp::Dab { old_include, .. } = op {
                *old_include = None;
            }
        }
        let layers = |n: &[usize]| n.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
        if !unclear.is_empty() {
            self.message = Some((
                Level::Warn,
                tf!(
                    "Markierungen aus einem älteren Texgrove: Ebene {} hatte auf einem Modell „nur hier“, auf einem anderen „hier nicht“. Bitte die Markierungen dort prüfen.",
                    "Marks from an older Texgrove: layer {} had \"only here\" on one model and \"not here\" on another. Please check its marks.",
                    layers(&unclear)
                ),
            ));
        } else if !moved.is_empty() {
            self.message = Some((
                Level::Info,
                tf!(
                    "Markierungen aus einem älteren Texgrove: Ebene {} geht jetzt nur auf die markierten Flächen, wie ihre Markierungen sagten.",
                    "Marks from an older Texgrove: layer {} now goes only on the marked surfaces, as its marks said.",
                    layers(&moved)
                ),
            ));
        }
    }

    /// Whether the 3D view shows the model as it is: when the user asked, and while "Mark a
    /// surface" is in hand. The surface that lights up is worked out on the mesh shown, and a
    /// click marks the smooth surface of the model as it is: on the textured preview the relief
    /// breaks a face into small patches, and a patch would light up for a whole face marked.
    fn shows_plain(&self) -> bool {
        self.plain || self.tool == Tool::Fill
    }

    /// Puts step `to` in front; the steps before it count as reached.
    fn go_to(&mut self, to: usize) {
        self.tab = to.min(STEP_MAKE);
        self.reached = self.reached.max(self.tab);
    }

    /// The print list the files go onto: the name typed in, or Texgrove's own.
    fn print_list(&self) -> String {
        match self.list_name.trim() {
            "" => LIST.to_owned(),
            name => name.to_owned(),
        }
    }

    /// The layer the settings show.
    fn recipe(&self) -> &Recipe {
        &self.layers[self.active.min(self.layers.len() - 1)]
    }

    fn recipe_mut(&mut self) -> &mut Recipe {
        let at = self.active.min(self.layers.len() - 1);
        &mut self.layers[at]
    }

    /// Where "Mark a surface" ends a surface, in degrees.
    fn fill_degrees(&self) -> f32 {
        if self.fill_degrees > 0.0 { self.fill_degrees.clamp(1.0, 90.0) } else { crate::work::FILL_DEGREES }
    }

    /// The brush's radius in mm, within what makes sense.
    fn brush_radius(&self) -> f32 {
        if self.brush > 0.0 { self.brush.clamp(0.2, 100.0) } else { 3.0 }
    }

    /// Adds what one press of the mouse did to the shown model; "redo" starts over.
    fn add_stroke(&mut self, ops: Vec<PaintOp>) {
        let layer = self.recipe().uid;
        if let Some(source) = self.sources.get_mut(self.selected) {
            // Far more marks than anyone paints by hand: the oldest go.
            if source.strokes.len() >= 2000 {
                source.strokes.remove(0);
            }
            source.strokes.push(Stroke { layer, ops });
            self.undone.clear();
        }
    }

    /// Takes a changed setting; whether the preview has to follow.
    fn change(&mut self, id: &str, value: &serde_json::Value) -> bool {
        if let Some(index) = id.strip_prefix("part:").and_then(|i| i.parse::<usize>().ok()) {
            let Some(source) = self.sources.get_mut(self.selected) else { return false };
            let Some(token) = source.parts.get(index).map(|p| p.token.clone()) else { return false };
            source.skipped.retain(|t| *t != token);
            if value.as_bool() == Some(false) {
                source.skipped.push(token);
            }
            return true;
        }
        let number = value.as_f64().map(|v| v as f32).filter(|v| v.is_finite());
        let text = value.as_str().unwrap_or_default();
        match (id, number) {
            ("tool", _) => {
                self.tool = match text {
                    "fill" => Tool::Fill,
                    "brush" => Tool::Brush,
                    "lay" => Tool::Lay,
                    _ => Tool::Off,
                };
                self.stroke.clear();
                // "Mark a surface" shows the model as it is (see `shows_plain`).
                return true;
            }
            ("brush", Some(v)) => {
                self.brush = v.clamp(0.2, 100.0);
                return false;
            }
            ("fill_degrees", Some(v)) => {
                self.fill_degrees = v.clamp(1.0, 90.0);
                return false;
            }
            // "Marked": the layer goes only on the surfaces marked by hand; the others say where
            // it goes, and a marked surface gets none there.
            ("place", _) => {
                let r = self.recipe_mut();
                r.only_marked = text == "marked";
                r.place = if r.only_marked { Place::All } else { Place::from_id(text).unwrap_or(r.place) };
                return true;
            }
            ("hardness", Some(v)) => {
                self.hardness = v.clamp(0.0, 100.0);
                return false;
            }
            ("layer", _) => {
                self.active = text.parse::<usize>().unwrap_or(0).min(self.layers.len() - 1);
                // The gallery shows the group of the layer's texture, the tool what the layer asks for.
                self.group.clear();
                return false;
            }
            ("group", _) => {
                self.group = text.to_owned();
                // A group picked: the search is over.
                self.texture_search.clear();
                return false;
            }
            ("texture_search", _) => {
                self.texture_search = text.to_owned();
                return false;
            }
            ("search", _) => {
                self.search = text.trim().to_owned();
                self.run_search();
                return false;
            }
            ("tabs", _) => {
                self.go_to(value.as_u64().unwrap_or(0) as usize);
                return false;
            }
            ("to_list", _) => {
                self.to_list = value.as_bool().unwrap_or(self.to_list);
                return false;
            }
            ("list_name", _) => {
                self.list_name = text.trim().to_owned();
                return false;
            }
            // The file's quality and format are the same for all layers.
            ("quality", _) => {
                let quality = QualityChoice::from_id(text).unwrap_or(self.layers[0].quality);
                self.layers.iter_mut().for_each(|layer| layer.quality = quality);
                return false; // only the file to keep depends on it
            }
            ("format", _) => {
                let format = if text == "stl" { Format::Stl } else { Format::ThreeMf };
                self.layers.iter_mut().for_each(|layer| layer.format = format);
                return false;
            }
            _ => {}
        }
        let r = self.recipe_mut();
        match (id, number) {
            ("tile", Some(v)) => r.tile = v.clamp(0.2, 200.0),
            ("depth", Some(v)) => r.depth = v.clamp(0.0, 20.0),
            ("rotation", Some(v)) => r.rotation = v.clamp(-360.0, 360.0),
            ("blend", Some(v)) => r.blend = v.clamp(0.0, 100.0),
            ("smooth", Some(v)) => r.smooth = v.clamp(0.0, 25.0),
            ("bottom", Some(v)) => r.bottom = v.clamp(0.0, 90.0),
            ("top", Some(v)) => r.top = v.clamp(0.0, 90.0),
            ("mapping", _) => r.mapping = MappingChoice::from_id(text).unwrap_or(r.mapping),
            ("relief", _) => r.relief = ReliefChoice::from_id(text).unwrap_or(r.relief),
            ("invert", _) => r.invert = value.as_bool().unwrap_or(r.invert),
            ("layer_blend", _) => r.add = text == "add",
            _ => return false,
        }
        true
    }

    fn run_search(&mut self) {
        self.results.clear();
        self.nothing_found = false;
        if self.search.is_empty() {
            return;
        }
        match library::search(&self.search, 30) {
            Ok(json) => {
                let value: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
                self.results = hits(&value);
                self.nothing_found = self.results.is_empty();
            }
            Err(e) => self.message = Some((Level::Warn, e)),
        }
    }

    /// Shows the preview for what is set, from the cache or by starting a job for it.
    fn preview_effects(&mut self) -> Vec<Effect> {
        let mut effects = Vec::new();
        let Some(source) = self.sources.get(self.selected).cloned() else {
            self.view.shown = None;
            self.view.marks = None;
            return effects;
        };
        let turned = source.turned.map(|rows| rows.map(|row| row.map(f32::to_bits)));
        let plain = format!("p-{}", work::cache_key(&(&source.reference, turned)));
        // The file's quality and format do not change the look.
        let look: Vec<Recipe> = self
            .layers
            .iter()
            .map(|layer| Recipe { quality: QualityChoice::Normal, format: Format::ThreeMf, ..layer.clone() })
            .collect();
        // The parts left out and the strokes painted change the look as well. The first entry
        // is the way marks are read: since the layer decides what a mark means, previews made
        // before (each stroke deciding) are made anew.
        let key = work::cache_key(&(
            PREVIEW_RULES,
            &source.reference,
            source.turned.map(|rows| rows.map(|row| row.map(f32::to_bits))),
            &source.skipped,
            serde_json::to_string(&source.strokes).unwrap_or_default(),
            serde_json::to_string(&look).unwrap_or_default(),
            self.host.nozzle.to_bits(),
        ));
        let textured = format!("t-{key}");
        let (plain_marks, textured_marks) = (format!("q-{key}"), format!("o-{key}"));
        let ready = [&plain, &textured, &plain_marks, &textured_marks].iter().all(|file| work::exists(file));
        if ready {
            if let Some((running, ..)) = self.view.running.take() {
                effects.push(Effect::CancelJob { job: format!("preview:{running}") });
            }
            let (file, marks) = if self.shows_plain() { (plain, plain_marks) } else { (textured, textured_marks) };
            self.show(file, Some(marks), &source.reference);
            // What was said about this look when it was made, not about the one shown before.
            self.view.warnings = work::notes(&format!("w-{key}"));
            return effects;
        }
        // Meanwhile what is shown stays, so the picture does not jump; a model not seen yet
        // shows as it is, if that is there already.
        if self.view.shown_of != source.reference {
            // Another model: what was said about the last one does not hold for it.
            self.view.warnings.clear();
            if work::exists(&plain) {
                self.show(plain.clone(), None, &source.reference);
            } else {
                self.view.shown = None;
                self.view.marks = None;
            }
        }
        if self.view.running.as_ref().is_some_and(|(running, ..)| *running == key) {
            return effects;
        }
        if let Some((running, ..)) = self.view.running.take() {
            effects.push(Effect::CancelJob { job: format!("preview:{running}") });
        }
        let job = PreviewJob {
            source,
            layers: look,
            nozzle: self.host.nozzle,
            plain,
            textured,
            plain_marks,
            textured_marks,
            notes: format!("w-{key}"),
        };
        self.view.running = Some((key.clone(), 0.0, String::new()));
        self.view.failed = None;
        effects.push(Effect::StartJobs {
            jobs: vec![JobSpec {
                id: format!("preview:{key}"),
                kind: "preview".into(),
                params: serde_json::to_value(&job).unwrap_or_default(),
                label: Some(tr("Vorschau", "Preview").into()),
            }],
        });
        effects
    }

    fn show(&mut self, file: String, marks: Option<String>, of: &str) {
        if self.view.shown.as_ref() != Some(&file) {
            self.view.shown = Some(file);
            self.view.revision += 1;
        }
        if self.view.marks != marks {
            self.view.marks = marks;
            self.view.marks_revision += 1;
        }
        self.view.shown_of = of.to_owned();
    }

    fn preview_finished(&mut self, key: &str, result: Option<serde_json::Value>, error: Option<String>) {
        if self.view.running.as_ref().is_some_and(|(running, ..)| running == key) {
            self.view.running = None;
            self.view.warnings = result
                .and_then(|r| r.get("warnings").cloned())
                .and_then(|w| serde_json::from_value(w).ok())
                .unwrap_or_default();
            if let Some(error) = error.filter(|e| !e.contains("cancel")) {
                self.view.failed = Some(error);
            }
        }
    }

    fn start_batch(&mut self) -> Vec<Effect> {
        if self.sources.is_empty() {
            self.message = Some((Level::Warn, tr("Erst ein Modell wählen", "Choose a model first").into()));
            return Vec::new();
        }
        if !self.batch.idle() {
            return Vec::new();
        }
        // Library by library, so each lands as one step in the history: the files a bundle
        // takes are all that is in the staging folder.
        let mut order: Vec<usize> = (0..self.sources.len()).collect();
        order.sort_by_key(|&i| (self.sources[i].library().map(str::to_owned), i));
        self.batch = Batch { queue: order, ..Batch::default() };
        self.message = None;
        self.next_export()
    }

    /// Starts the next file, or hands over what is done when a library's turn is over.
    fn next_export(&mut self) -> Vec<Effect> {
        let mut effects = Vec::new();
        let library_of = |s: &PanelState, i: usize| s.sources[i].library().map(str::to_owned);
        let next = self.batch.queue.first().copied();
        let turn_over = match (next, self.batch.done.last()) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(next), Some((last, _))) => library_of(self, next) != library_of(self, *last),
        };
        if turn_over {
            effects.extend(self.hand_over());
        }
        let Some(next) = next else {
            self.batch.current = None;
            if !self.batch.warned.is_empty() {
                let lines: Vec<String> =
                    self.batch.warned.iter().map(|(i, w)| format!("{}: {w}", self.sources[*i].name)).collect();
                self.message = Some((Level::Warn, lines.join("\n")));
            }
            if !self.batch.failed.is_empty() {
                let names: Vec<String> =
                    self.batch.failed.iter().map(|(i, e)| format!("{}: {e}", self.sources[*i].name)).collect();
                self.message = Some((Level::Error, names.join("\n")));
            }
            return effects;
        };
        self.batch.queue.remove(0);
        let source = self.sources[next].clone();
        let job =
            ExportJob { file: self.file_name(next), source, layers: self.layers.clone(), nozzle: self.host.nozzle };
        self.batch.current = Some((next, 0.0, String::new()));
        effects.push(Effect::StartJobs {
            jobs: vec![JobSpec {
                id: format!("export:{next}"),
                kind: "export".into(),
                params: serde_json::to_value(&job).unwrap_or_default(),
                label: Some(self.sources[next].name.clone()),
            }],
        });
        effects
    }

    /// The new file's name. Two models of the same name in one batch get a number.
    fn file_name(&self, i: usize) -> String {
        let source = &self.sources[i];
        let same = self.sources[..i].iter().filter(|s| s.stem() == source.stem()).count();
        work::file_name(source.stem(), same + 1, &self.layers)
    }

    fn export_finished(&mut self, result: Option<serde_json::Value>, error: Option<String>) -> Vec<Effect> {
        let Some((i, ..)) = self.batch.current.take() else { return Vec::new() };
        match (result.and_then(|r| serde_json::from_value::<Exported>(r).ok()), error) {
            (Some(done), _) => {
                for warning in &done.warnings {
                    self.batch.warned.push((i, warning.clone()));
                }
                self.batch.done.push((i, done));
            }
            (None, Some(error)) => self.batch.failed.push((i, error)),
            (None, None) => self.batch.failed.push((i, tr("keine Antwort", "no answer").into())),
        }
        self.next_export()
    }

    /// The files made so far, as one bundle.
    fn hand_over(&mut self) -> Vec<Effect> {
        let done = std::mem::take(&mut self.batch.done);
        let Some((first, _)) = done.first() else { return Vec::new() };
        let in_library = self.sources[*first].in_library();
        let tag = tr("Texturiert", "Textured").to_owned();
        let files = done
            .iter()
            .map(|(i, made)| {
                let source = &self.sources[*i];
                made.bundle_file(source, work::note(source, &self.layers, made.triangles))
            })
            .collect::<Vec<_>>();
        self.batch.handed += files.len();
        if !in_library {
            self.batch.outside += files.len();
        }
        let texture = crate::textures::name(&self.layers[0].texture);
        let title = match &done[..] {
            [(i, _)] => format!("{} – {texture}", self.sources[*i].stem()),
            more => tf!("{} auf {} Modellen", "{} on {} models", texture, more.len()),
        };
        // On a print list too, if asked: Meshgrove adds to a list of that name or makes it.
        let lists = if self.to_list {
            let items = files.iter().map(|file| BundleItem { path: file.path.clone(), quantity: 1 }).collect();
            vec![BundleList { name: self.print_list(), kind: ListKind::Print, items }]
        } else {
            Vec::new()
        };
        vec![Effect::ApplyBundle {
            bundle: Bundle {
                title,
                folder: (!in_library).then(|| "Texgrove".to_owned()),
                files,
                tags: vec![tag],
                lists,
                ..Bundle::default()
            },
        }]
    }
}

impl Batch {
    fn idle(&self) -> bool {
        self.current.is_none() && self.queue.is_empty()
    }
}

/// The last part of an id.
fn file_name(id: &str) -> String {
    id.rsplit('/').next().unwrap_or(id).to_owned()
}

/// The models in a search's answer: the first list of things with an id in it.
fn hits(value: &serde_json::Value) -> Vec<Source> {
    let list = match value {
        serde_json::Value::Array(list) => Some(list),
        serde_json::Value::Object(map) => {
            map.values().find_map(|v| v.as_array().filter(|a| a.iter().any(|x| x.get("id").is_some())))
        }
        _ => None,
    };
    list.into_iter()
        .flatten()
        .filter_map(|hit| {
            let id = hit.get("id")?.as_str()?.to_owned();
            let name = hit.get("name").and_then(|n| n.as_str()).map_or_else(|| file_name(&id), str::to_owned);
            Some(Source { reference: id, name, ..Source::default() })
        })
        .collect()
}

// ---- Drawing ----

fn choices<T: Copy>(all: &[T], id: impl Fn(T) -> &'static str, label: impl Fn(T) -> &'static str) -> Vec<Choice> {
    all.iter().map(|&x| Choice { value: id(x).into(), label: label(x).into() }).collect()
}

fn number(id: &str, value: f32, min: f64, max: f64, step: f64, unit: Unit, decimals: u8) -> Node {
    Node::NumberInput {
        id: id.into(),
        value: f64::from(value),
        min: Some(min),
        max: Some(max),
        step: Some(step),
        unit,
        decimals: Some(decimals),
        enabled: true,
    }
}

impl PanelState {
    /// The preview with its tools beside the four steps.
    fn render(&self) -> Node {
        Node::Split { vertical: false, ratio: 0.58, first: Box::new(self.view_part()), second: Box::new(self.steps()) }
    }

    /// Left: a message of the last run, the notes when opened, and the 3D view with its tools,
    /// which takes the room that is left.
    fn view_part(&self) -> Node {
        let mut children = Vec::new();
        if let Some((level, text)) = &self.message {
            children.push(Node::Notice { level: *level, text: text.clone() });
        }
        let Some(_) = self.sources.get(self.selected) else {
            children.push(Node::Notice {
                level: Level::Info,
                text: tr(
                    "Ein Modell in der Galerie rechts anklicken und „Textur auftragen …“ wählen, oder in Schritt 1 eine Datei wählen.",
                    "Right-click a model in the gallery and choose “Apply texture …”, or choose a file in step 1.",
                )
                .into(),
            });
            return Node::column(children);
        };
        if self.show_notes {
            for warning in &self.view.warnings {
                children.push(Node::Notice { level: Level::Warn, text: warning.clone() });
            }
        }
        if let Some(error) = &self.view.failed {
            children.push(Node::Notice { level: Level::Error, text: error.clone() });
        }
        match &self.view.shown {
            Some(shown) => children.push(self.mesh_view(shown)),
            None => children.push(Node::Progress {
                fraction: None,
                text: Some(tr("Modell wird geladen …", "Loading the model …").into()),
            }),
        }
        Node::column(children)
    }

    /// The 3D view, painted on as the tool in hand says, with the tools over it.
    fn mesh_view(&self, shown: &str) -> Node {
        let stamping = self.tool == Tool::Off && self.recipe().mapping == MappingChoice::Stamp;
        let tint = Some(if self.recipe().only_marked { INCLUDED } else { LEFT_OUT }.to_owned());
        let paint = match self.tool {
            // The surface a click would mark lights up first (Meshgrove 0.15.0 on).
            Tool::Fill => Some(MeshPaint {
                tool: PaintTool::Click,
                tint,
                surface_degrees: Some(self.fill_degrees()),
                ..MeshPaint::default()
            }),
            Tool::Brush => {
                Some(MeshPaint { tool: PaintTool::Brush, radius_mm: self.brush_radius(), tint, ..MeshPaint::default() })
            }
            Tool::Lay => Some(MeshPaint { tool: PaintTool::Click, ..MeshPaint::default() }),
            Tool::Off if stamping => Some(MeshPaint { tool: PaintTool::Click, ..MeshPaint::default() }),
            Tool::Off => None,
        };
        // While a tool is in hand, what gets no texture shows in colour.
        let marking = matches!(self.tool, Tool::Fill | Tool::Brush);
        let overlay = self.view.marks.as_ref().filter(|_| marking).map(|marks| MeshOverlay {
            key: marks.clone(),
            revision: self.view.marks_revision,
            palette: vec!["#00000000".into(), format!("{LEFT_OUT}b0")],
        });
        let (tools, caption) = self.tools();
        Node::MeshView {
            id: "view".into(),
            key: shown.to_owned(),
            revision: self.view.revision,
            height: None,
            bed: self.host.bed,
            frame: None,
            paint,
            overlay,
            tools,
            caption: Some(caption),
            fit_model: false,
            dimensions: Vec::new(),
        }
    }

    /// The tools over the 3D view, a line each: what the left mouse button does with undo and
    /// redo; the model without its texture, the notes, and what the tool in hand takes (the
    /// edge angle of a surface, the brush). And the caption: how the tool in hand works.
    fn tools(&self) -> (Vec<Node>, String) {
        let source = self.sources.get(self.selected);
        let strokes = source.map_or(0, |source| source.strokes.len());
        // A project's objects stand where the slicer put them; one mesh can be laid down here.
        let one_mesh = source.is_some_and(|source| source.parts.is_empty());
        let choice = |value: &str, label: &str| Choice { value: value.into(), label: label.into() };
        let button = |id: &str, label: &str, enabled: bool| Node::Button {
            id: id.into(),
            label: label.into(),
            primary: false,
            enabled,
        };
        let first = Node::row(vec![Node::Radio {
            id: "tool".into(),
            options: vec![
                choice("off", tr("↻ Drehen", "↻ Turn")),
                choice("fill", tr("Fläche markieren", "Mark a surface")),
                choice("brush", tr("Pinsel", "Brush")),
                choice("lay", tr("Auf Fläche legen", "Lay on a face")),
            ],
            selected: match self.tool {
                Tool::Off => "off",
                Tool::Fill => "fill",
                Tool::Brush => "brush",
                Tool::Lay => "lay",
            }
            .into(),
        }]);
        let mut second = vec![
            button("undo", tr("↶ Rückgängig", "↶ Undo"), strokes > 0),
            button("redo", tr("↷ Wiederholen", "↷ Redo"), !self.undone.is_empty()),
            // While "Mark a surface" is in hand the model shows as it is anyway.
            button(
                "plain",
                if self.shows_plain() {
                    tr("Mit Textur", "With texture")
                } else {
                    tr("Ohne Textur", "Without texture")
                },
                self.tool != Tool::Fill,
            ),
        ];
        // The notes in one button: their whole text on a click, and in step 4.
        let notes = self.view.warnings.len();
        if notes > 0 {
            let label = if notes == 1 {
                tr("⚠ 1 Hinweis", "⚠ 1 note").to_owned()
            } else {
                tf!("⚠ {} Hinweise", "⚠ {} notes", notes)
            };
            second.push(button("notes", &label, true));
        }
        // What the tool in hand takes, on a line of its own.
        let third = match self.tool {
            // How far a surface reaches: low for only the flat faces of a rounded part. The
            // slider shows its number itself.
            Tool::Fill => vec![
                Node::Label {
                    text: tr("Fläche endet an Kanten schärfer als (°)", "Surface stops at edges sharper than (°)")
                        .into(),
                    style: TextStyle::Body,
                },
                Node::Slider {
                    id: "fill_degrees".into(),
                    value: f64::from(self.fill_degrees()),
                    min: 1.0,
                    max: 90.0,
                    step: Some(1.0),
                    enabled: true,
                },
            ],
            Tool::Brush => vec![
                Node::Label { text: tr("Größe", "Size").into(), style: TextStyle::Body },
                number("brush", self.brush_radius(), 0.2, 100.0, 0.5, Unit::Mm, 1),
                Node::Label { text: tr("Härte", "Hardness").into(), style: TextStyle::Body },
                number("hardness", self.hardness, 0.0, 100.0, 10.0, Unit::Percent, 0),
            ],
            _ => Vec::new(),
        };
        if let Some((_, fraction, message)) = &self.view.running {
            second.push(Node::Progress {
                fraction: Some(*fraction),
                text: Some(tf!("Vorschau: {}", "Preview: {}", message)),
            });
        }
        let marked = self.recipe().only_marked;
        let caption = match self.tool {
            Tool::Fill if marked => tr(
                "Die Fläche unter dem Zeiger leuchtet auf; ein Klick markiert sie bis zu Kanten, die schärfer sind als eingestellt: diese Ebene kommt nur dorthin. Umschalt+Klick nimmt die Markierung zurück.",
                "The surface under the pointer lights up; a click marks it up to edges sharper than set: this layer goes only there. Shift+click takes the mark back.",
            ),
            Tool::Fill => tr(
                "Die Fläche unter dem Zeiger leuchtet auf; ein Klick markiert sie bis zu Kanten, die schärfer sind als eingestellt: sie bekommt keine Textur. Umschalt+Klick nimmt die Markierung zurück.",
                "The surface under the pointer lights up; a click marks it up to edges sharper than set: it gets no texture. Shift+click takes the mark back.",
            ),
            Tool::Brush => tr(
                "Ziehen malt, Umschalt beim Drücken radiert. Rechte Taste dreht, mittlere verschiebt, das Rad zoomt.",
                "Dragging paints, Shift at the press erases. The right button turns, the middle one moves, the wheel zooms.",
            ),
            Tool::Lay if !one_mesh => tr(
                "Die Teile eines Projekts stehen so, wie der Slicer sie gestellt hat: bitte dort ausrichten.",
                "The objects of a project stand as the slicer put them: please turn them there.",
            ),
            Tool::Lay => tr(
                "Ein Klick auf eine Fläche dreht das Modell so, dass sie auf dem Druckbett liegt. Markierungen von Hand gehen dabei verloren.",
                "A click on a face turns the model so that it lies on the print bed. Marks made by hand are lost by it.",
            ),
            Tool::Off if self.recipe().mapping == MappingChoice::Stamp => tr(
                "Ein Klick aufs Modell setzt den Stempel dorthin. Die Kachelgröße ist seine Breite, die Drehung dreht ihn.",
                "A click on the model puts the stamp there. The tile size is its width, the rotation turns it.",
            ),
            Tool::Off => {
                tr("Die Vorschau ist gröber als die fertige Datei.", "The preview is coarser than the finished file.")
            }
        };
        let mut lines = vec![first, Node::row(second)];
        if !third.is_empty() {
            lines.push(Node::row(third));
        }
        (lines, caption.into())
    }

    /// Right: the four steps, one at a time; under each what will be made, Back and Next, and
    /// on the right the button that makes it.
    fn steps(&self) -> Node {
        let current = self.tab.min(STEP_MAKE);
        let names = [tr("Modell", "Model"), tr("Textur", "Texture"), tr("Wo", "Where"), tr("Erzeugen", "Make")];
        // Reached steps carry a tick, the one in front its number, as in Bingrove; Model only
        // once a model is chosen.
        let label = |i: usize| {
            let done = i != STEP_MODEL || !self.sources.is_empty();
            if i <= self.reached.max(current) && i != current && done {
                format!("✔ {}", names[i])
            } else {
                format!("{} {}", i + 1, names[i])
            }
        };
        let step = |i: usize, children: Vec<Node>| {
            let mut nav = Vec::new();
            if i > STEP_MODEL {
                nav.push(Node::Button {
                    id: "step_back".into(),
                    label: tr("← Zurück", "← Back").into(),
                    primary: false,
                    enabled: true,
                });
            }
            if i < STEP_MAKE {
                nav.push(Node::Button {
                    id: "step_next".into(),
                    label: tf!("Weiter: {} →", "Next: {} →", names[i + 1]),
                    primary: false,
                    enabled: !self.sources.is_empty(),
                });
            }
            nav.push(Node::Spacer);
            nav.extend(self.apply_button());
            let mut tab = vec![Node::Scroll { max_height: None, children }, Node::Separator];
            tab.extend(self.summary());
            tab.push(Node::row(nav));
            Tab { label: label(i), children: tab }
        };
        Node::Tabs {
            id: "tabs".into(),
            selected: current,
            tabs: vec![
                step(STEP_MODEL, self.model_step()),
                step(STEP_TEXTURE, self.texture_step()),
                step(STEP_WHERE, self.where_step()),
                step(STEP_MAKE, self.make_step()),
            ],
        }
    }

    /// Step 1: the models, adding more, and the parts of a project.
    fn model_step(&self) -> Vec<Node> {
        let mut children = Vec::new();
        section(&mut children, tr("Modelle", "Models"));
        if !self.sources.is_empty() {
            children.push(Node::Table {
                id: "sources".into(),
                columns: vec![TableColumn { title: tr("Datei", "File").into(), width: None, numeric: false }],
                rows: self
                    .sources
                    .iter()
                    .enumerate()
                    .map(|(i, s)| TableRow { id: i.to_string(), cells: vec![s.name.clone()] })
                    .collect(),
                selected: Some(self.selected.to_string()),
                max_height: Some(160.0),
            });
        }
        children.push(Node::row(vec![
            Node::Button {
                id: "pick".into(),
                label: tr("+ Modell wählen …", "+ Add a model …").into(),
                primary: false,
                enabled: true,
            },
            Node::Button {
                id: "remove".into(),
                label: tr("Entfernen", "Remove").into(),
                primary: false,
                enabled: !self.sources.is_empty() && self.batch.idle(),
            },
        ]));
        children.push(Node::TextInput {
            id: "search".into(),
            value: self.search.clone(),
            hint: Some(tr("In der Bibliothek suchen (Enter)", "Search the library (Enter)").into()),
            multiline: false,
            enabled: true,
            live: false,
        });
        if self.nothing_found {
            // Said right below the field.
            children.push(Node::Label {
                text: tf!("Nichts gefunden für „{}“", "Nothing found for \"{}\"", self.search),
                style: TextStyle::Small,
            });
        }
        if !self.results.is_empty() {
            children.push(Node::Table {
                id: "results".into(),
                columns: vec![TableColumn {
                    title: tr("Gefunden – anklicken zum Hinzufügen", "Found – click to add").into(),
                    width: None,
                    numeric: false,
                }],
                rows: self
                    .results
                    .iter()
                    .enumerate()
                    .map(|(i, s)| TableRow { id: i.to_string(), cells: vec![s.reference.clone()] })
                    .collect(),
                selected: None,
                max_height: Some(140.0),
            });
        } else {
            children.push(Node::Label {
                text: tr(
                    "Mehrere Modelle bekommen dieselbe Textur, eins nach dem anderen.",
                    "Several models get the same texture, one after the other.",
                )
                .into(),
                style: TextStyle::Small,
            });
        }
        if let Some(source) = self.sources.get(self.selected) {
            if source.turned.is_some() {
                section(&mut children, tr("Wie es liegt", "How it lies"));
                children.push(Node::row(vec![
                    Node::Label {
                        text: tr("Gedreht mit „Auf Fläche legen“", "Turned with “Lay on a face”").into(),
                        style: TextStyle::Body,
                    },
                    Node::Button {
                        id: "upright".into(),
                        label: tr("Wie in der Datei hinstellen", "Stand as in the file").into(),
                        primary: false,
                        enabled: true,
                    },
                ]));
            }
            if source.parts.len() > 1 {
                section(&mut children, tr("Teile", "Parts"));
                children.push(Node::Label {
                    text: tr(
                        "Nur die angehakten Teile bekommen die Textur; als 3MF bleibt der Rest der Datei, wie er ist.",
                        "Only the ticked parts get the texture; as 3MF the rest of the file stays as it is.",
                    )
                    .into(),
                    style: TextStyle::Small,
                });
                children.extend(source.parts.iter().enumerate().map(|(i, part)| Node::Checkbox {
                    id: format!("part:{i}"),
                    label: tf!(
                        "{} ({} Dreiecke)",
                        "{} ({} triangles)",
                        part.name,
                        lang::count(part.triangles as usize)
                    ),
                    checked: !source.skipped.contains(&part.token),
                    enabled: true,
                }));
            }
        }
        children
    }

    /// Step 2: the layers, the texture of the one in front, and its size.
    fn texture_step(&self) -> Vec<Node> {
        let r = self.recipe();
        let row = |label: &str, node: Node| FormRow { label: label.into(), node };
        let mut children = Vec::new();
        let active = self.active.min(self.layers.len() - 1);
        if self.layers.len() > 1 {
            // A row per layer: its picture (a click puts it in front), what it is, and Remove.
            section(&mut children, tr("Ebenen", "Layers"));
            for (i, layer) in self.layers.iter().enumerate() {
                let name = crate::textures::name(&layer.texture);
                let mut line = vec![
                    match crate::thumbs::of(&layer.texture) {
                        Some(data) => Node::Image {
                            data,
                            mime: "image/png".into(),
                            width: Some(40.0),
                            alt: Some(name.clone()),
                            id: Some(format!("layer_pick:{i}")),
                            selected: i == active,
                            caption: None,
                        },
                        None => Node::button(format!("layer_pick:{i}"), format!("{}", i + 1)),
                    },
                    Node::column(vec![
                        Node::Label { text: format!("{} · {name}", i + 1), style: TextStyle::Strong },
                        Node::Label { text: self.layer_line(i), style: TextStyle::Small },
                    ]),
                ];
                line.push(Node::Spacer);
                line.push(Node::button(format!("remove_layer:{i}"), tr("Entfernen", "Remove")));
                children.push(Node::Group { title: None, collapsible: false, children: vec![Node::row(line)] });
            }
        }
        children.push(Node::row(vec![
            Node::Button {
                id: "add_layer".into(),
                label: tr("+ Ebene", "+ Layer").into(),
                primary: false,
                enabled: self.layers.len() < 4,
            },
            Node::Label {
                text: tr(
                    "bis zu vier, jede mit eigener Textur und eigenem Ort",
                    "up to four, each with its own texture and place",
                )
                .into(),
                style: TextStyle::Small,
            },
        ]));

        section(
            &mut children,
            &if self.layers.len() > 1 {
                tf!("Ebene {} · Textur", "Layer {} · Texture", active + 1)
            } else {
                tr("Textur", "Texture").to_owned()
            },
        );
        use crate::textures::Group;
        let group = if self.group.is_empty() { Group::of(&r.texture) } else { Group::from_id(&self.group) };
        let searching = !self.texture_search.trim().is_empty();
        children.push(Node::row(vec![
            Node::Radio {
                id: "group".into(),
                options: Group::ALL.iter().map(|g| Choice { value: g.id().into(), label: g.short().into() }).collect(),
                // While searching, the tiles come from all groups.
                selected: if searching { String::new() } else { group.id().into() },
            },
            Node::TextInput {
                id: "texture_search".into(),
                value: self.texture_search.clone(),
                hint: Some(tr("Suchen …", "Search …").into()),
                multiline: false,
                enabled: true,
                // Follows the typing: each keystroke shows what fits.
                live: true,
            },
        ]));
        let shown: Vec<(String, String)> =
            if searching { crate::textures::search(&self.texture_search) } else { group.textures() };
        let tiles: Vec<Node> = shown
            .iter()
            .filter_map(|(id, name)| {
                Some(Node::Image {
                    data: crate::thumbs::of(id)?,
                    mime: "image/png".into(),
                    width: Some(64.0),
                    alt: Some(name.clone()),
                    id: Some(format!("texture:{id}")),
                    selected: r.texture == *id,
                    caption: Some(name.clone()),
                })
            })
            .collect();
        if tiles.is_empty() {
            children.push(Node::Label {
                text: match group {
                    _ if searching => {
                        tf!("Nichts gefunden für „{}“", "Nothing found for “{}”", self.texture_search.trim())
                    }
                    Group::Favourites => tr(
                        "Noch keine Favoriten: der Stern unter einer Textur merkt sie hier vor.",
                        "No favourites yet: the star below a texture keeps it here.",
                    )
                    .into(),
                    _ => tr(
                        "Noch keine eigenen Bilder: „Eigenes Bild …“ wählt eins.",
                        "No pictures of your own yet: “Own picture …” picks one.",
                    )
                    .into(),
                },
                style: TextStyle::Weak,
            });
        } else {
            // One row: Meshgrove wraps it to the width the panel has.
            children.push(Node::row(tiles));
        }
        let own = r.texture.starts_with(crate::textures::OWN);
        let mut named = vec![
            Node::Label { text: crate::textures::name(&r.texture), style: TextStyle::Strong },
            Node::Button {
                id: "star".into(),
                label: if crate::textures::favourites().contains(&r.texture) {
                    tr("★ Favorit", "★ Favourite")
                } else {
                    tr("☆ Als Favorit", "☆ Favourite")
                }
                .into(),
                primary: false,
                enabled: true,
            },
            Node::Button {
                id: "own".into(),
                label: tr("+ Eigenes Bild …", "+ Own picture …").into(),
                primary: false,
                enabled: true,
            },
        ];
        // Only a picture of one's own can be taken out again.
        if own {
            named.push(Node::Button {
                id: "forget".into(),
                label: tr("Entfernen", "Remove").into(),
                primary: false,
                enabled: true,
            });
        }
        children.push(Node::row(named));
        if let Some(credit) = crate::textures::credit(&r.texture) {
            children.push(Node::Label { text: credit.into(), style: TextStyle::Small });
        }

        section(&mut children, tr("Größe", "Size"));
        let mut rows = vec![
            row(
                tr("Kachel × Tiefe", "Tile × depth"),
                Node::row(vec![
                    number("tile", r.tile, 0.2, 200.0, 0.5, Unit::Mm, 1),
                    Node::Label { text: "×".into(), style: TextStyle::Body },
                    number("depth", r.depth, 0.0, 20.0, 0.1, Unit::Mm, 2),
                ]),
            ),
            row(
                tr("Richtung", "Direction"),
                Node::Radio {
                    id: "relief".into(),
                    options: choices(&ReliefChoice::ALL, ReliefChoice::id, ReliefChoice::label),
                    selected: r.relief.id().into(),
                },
            ),
        ];
        if active > 0 {
            rows.push(row(
                &tf!("Mit Ebene {}", "With layer {}", active),
                Node::Radio {
                    id: "layer_blend".into(),
                    options: vec![
                        Choice { value: "cover".into(), label: tr("Deckt sie ab", "Covers it").into() },
                        Choice { value: "add".into(), label: tr("Kommt dazu", "Is added").into() },
                    ],
                    selected: if r.add { "add" } else { "cover" }.into(),
                },
            ));
        }
        children.push(Node::Form { id: "size".into(), rows, submit: None });
        if r.mapping == MappingChoice::Stamp {
            children.push(Node::Label {
                text: tr(
                    "Der Stempel: ein Klick aufs Modell (mit „Drehen“) setzt ihn.",
                    "The stamp: a click on the model (with “Turn”) puts it.",
                )
                .into(),
                style: TextStyle::Small,
            });
            if r.stamp.is_some() {
                children.push(Node::button("unstamp", tr("Stempel entfernen", "Remove the stamp")));
            }
        }

        // The rarer settings fold away, with what they are set to in one line.
        let more_label = tf!(
            "{} Mehr: {}, Drehung {}°, Glätten {} %",
            "{} More: {}, rotation {}°, smoothing {} %",
            if self.more { "▾" } else { "▸" },
            r.mapping.label(),
            lang::number(r.rotation, 0),
            lang::number(r.smooth, 1)
        );
        children.push(Node::Button { id: "more".into(), label: more_label, primary: false, enabled: true });
        if self.more {
            let mut rows = vec![
                row(
                    tr("Auftragen", "Laid on"),
                    Node::Select {
                        id: "mapping".into(),
                        options: choices(&MappingChoice::ALL, MappingChoice::id, MappingChoice::label),
                        selected: r.mapping.id().into(),
                        enabled: true,
                    },
                ),
                row(tr("Drehung", "Rotation"), number("rotation", r.rotation, -360.0, 360.0, 15.0, Unit::Degrees, 0)),
                row(tr("Glätten", "Smoothing"), number("smooth", r.smooth, 0.0, 25.0, 0.5, Unit::Percent, 1)),
            ];
            // Only where faces of several directions meet is there an edge to blend.
            if r.mapping.blends() {
                rows.push(row(
                    tr("Übergang an Kanten", "Blend at edges"),
                    number("blend", r.blend, 0.0, 100.0, 5.0, Unit::Percent, 0),
                ));
            }
            rows.push(row(
                "",
                Node::Checkbox {
                    id: "invert".into(),
                    label: tr("Hoch und tief tauschen", "Swap high and low").into(),
                    checked: r.invert,
                    enabled: true,
                },
            ));
            children.push(Node::Form { id: "more_form".into(), rows, submit: None });
        }
        children
    }

    /// Step 3: where the layer in front goes, and the marks made by hand.
    fn where_step(&self) -> Vec<Node> {
        let r = self.recipe();
        let row = |label: &str, node: Node| FormRow { label: label.into(), node };
        let mut children = Vec::new();
        let active = self.active.min(self.layers.len() - 1);
        if self.layers.len() > 1 {
            children.push(Node::Radio {
                id: "layer".into(),
                options: self
                    .layers
                    .iter()
                    .enumerate()
                    .map(|(i, layer)| Choice {
                        value: i.to_string(),
                        label: format!("{} · {}", i + 1, crate::textures::name(&layer.texture)),
                    })
                    .collect(),
                selected: active.to_string(),
            });
        }
        section(
            &mut children,
            &if self.layers.len() > 1 {
                tf!("Wohin Ebene {} kommt", "Where layer {} goes", active + 1)
            } else {
                tr("Wohin die Textur kommt", "Where the texture goes").to_owned()
            },
        );
        // Marked is a place of its own: the texture only on the surfaces marked by hand. Short
        // words, so the four fit one row of buttons.
        let choice = |value: &str, label: &str| Choice { value: value.into(), label: label.into() };
        let options = vec![
            choice("all", tr("Alle", "All")),
            choice("outside", tr("Außen", "Outside")),
            choice("inside", tr("Innen", "Inside")),
            choice("marked", tr("Markiert", "Marked")),
        ];
        let mut rows = vec![row(
            tr("Flächen", "Surfaces"),
            Node::Radio {
                id: "place".into(),
                options,
                selected: if r.only_marked { "marked" } else { r.place.id() }.into(),
            },
        )];
        let hint = if r.only_marked {
            tr(
                "Nur die Flächen, die du über der Vorschau markierst, bekommen diese Textur.",
                "Only the surfaces you mark over the preview get this texture.",
            )
        } else if r.place != Place::All {
            tr(
                "Innen ist, was über einen Hohlraum auf eine andere Wand blickt (Bohrungen, Becher). Was du markierst, bekommt keine Textur.",
                "Inside is what looks across a hollow at another wall (bores, cups). What you mark gets no texture.",
            )
        } else {
            tr(
                "Was du über der Vorschau markierst, bekommt keine Textur.",
                "What you mark over the preview gets no texture.",
            )
        };
        rows.push(row("", Node::Label { text: hint.into(), style: TextStyle::Small }));
        rows.push(row(
            tr("Unten glatt bis", "Bottom smooth up to"),
            number("bottom", r.bottom, 0.0, 90.0, 5.0, Unit::Degrees, 0),
        ));
        rows.push(row(
            tr("Oben glatt bis", "Top smooth up to"),
            number("top", r.top, 0.0, 90.0, 5.0, Unit::Degrees, 0),
        ));
        rows.push(row(
            "",
            Node::Label {
                text: tr(
                    "So flache Flächen bleiben glatt: die Unterseite druckt sauber aufs Bett.",
                    "Faces this flat stay smooth: the bottom prints clean on the bed.",
                )
                .into(),
                style: TextStyle::Small,
            },
        ));
        children.push(Node::Form { id: "where".into(), rows, submit: None });

        section(&mut children, tr("Von Hand markiert", "Marked by hand"));
        // This layer's marks since they were last cleared.
        let strokes = self.sources.get(self.selected).map_or(0, |source| source.marks(r.uid));
        children.push(Node::row(vec![
            Node::Label {
                text: match strokes {
                    0 => tr("Noch nichts markiert", "Nothing marked yet").to_owned(),
                    1 => tr("1 Markierung", "1 mark").to_owned(),
                    n => tf!("{} Markierungen", "{} marks", n),
                },
                style: TextStyle::Body,
            },
            Node::Button {
                id: "clear_marks".into(),
                label: tr("Alle löschen", "Clear all").into(),
                primary: false,
                enabled: strokes > 0,
            },
        ]));
        if !matches!(self.tool, Tool::Fill | Tool::Brush) {
            children.push(Node::Label {
                text: tr(
                    "Zum Markieren „Fläche markieren“ oder „Pinsel“ über der Vorschau wählen.",
                    "To mark, choose “Mark a surface” or “Brush” over the preview.",
                )
                .into(),
                style: TextStyle::Small,
            });
        }
        children
    }

    /// Step 4: the file, the print list, and the notes in full.
    fn make_step(&self) -> Vec<Node> {
        let r = self.recipe();
        let row = |label: &str, node: Node| FormRow { label: label.into(), node };
        let mut children = Vec::new();
        section(&mut children, tr("Datei", "File"));
        let mut rows = vec![
            row(
                tr("Qualität", "Quality"),
                Node::Radio {
                    id: "quality".into(),
                    options: choices(&QualityChoice::ALL, QualityChoice::id, QualityChoice::label),
                    selected: r.quality.id().into(),
                },
            ),
            row(
                "",
                Node::Label {
                    text: tf!(
                        "Für eine Düse von {} mm (der Drucker in Meshgrove)",
                        "For a {} mm nozzle (the printer in Meshgrove)",
                        lang::number(self.host.nozzle, 2)
                    ),
                    style: TextStyle::Small,
                },
            ),
            row(
                tr("Format", "Format"),
                Node::Radio {
                    id: "format".into(),
                    options: vec![
                        Choice { value: "3mf".into(), label: "3MF".into() },
                        Choice { value: "stl".into(), label: "STL".into() },
                    ],
                    selected: r.format.extension().into(),
                },
            ),
            row(
                tr("Druckliste", "Print list"),
                Node::Checkbox {
                    id: "to_list".into(),
                    label: tr("Neues Modell dazusetzen", "Add the new model").into(),
                    checked: self.to_list,
                    enabled: true,
                },
            ),
        ];
        // Which list: asked only when one is wanted.
        if self.to_list {
            rows.push(row(
                tr("Liste", "List"),
                Node::TextInput {
                    id: "list_name".into(),
                    value: self.list_name.clone(),
                    hint: Some(LIST.into()),
                    multiline: false,
                    enabled: true,
                    live: false,
                },
            ));
            rows.push(row(
                "",
                Node::Label {
                    text: tr(
                        "Gibt es keine Liste mit diesem Namen, legt Meshgrove sie an.",
                        "If there is no list of that name, Meshgrove makes it.",
                    )
                    .into(),
                    style: TextStyle::Small,
                },
            ));
        }
        children.push(Node::Form { id: "file".into(), rows, submit: None });
        if !self.view.warnings.is_empty() {
            section(&mut children, tr("Hinweise", "Notes"));
            for warning in &self.view.warnings {
                children.push(Node::Notice { level: Level::Warn, text: warning.clone() });
            }
        }
        children
    }

    /// The button that makes the files, at the right end of the line under the steps; while
    /// files are made, Cancel.
    fn apply_button(&self) -> Option<Node> {
        if self.batch.current.is_some() {
            return Some(Node::Button {
                id: "cancel".into(),
                label: tr("Abbrechen", "Cancel").into(),
                primary: false,
                enabled: true,
            });
        }
        let label = match self.sources.len() {
            0 | 1 => tr("Textur auftragen", "Apply texture").to_owned(),
            n => tf!("Auf alle {} Modelle auftragen", "Apply to all {} models", n),
        };
        Some(Node::Button { id: "apply".into(), label, primary: true, enabled: !self.sources.is_empty() })
    }

    /// What will be made, above Back and Next: the model, the texture, where, the file; while
    /// files are made, how far it is.
    fn summary(&self) -> Vec<Node> {
        let r = self.recipe();
        // In the labels' own size, so each line stands level with its label.
        let row = |label: &str, text: String| FormRow {
            label: label.into(),
            node: Node::Label { text, style: TextStyle::Body },
        };
        let model = match self.sources.len() {
            0 => tr("noch keins", "none yet").to_owned(),
            1 => self.sources[0].name.clone(),
            n => tf!("{} Modelle", "{} models", n),
        };
        let size = |l: &Recipe| {
            format!(
                "{} {} × {} mm",
                crate::textures::name(&l.texture),
                lang::number(l.tile, 1),
                lang::number(l.depth, 2)
            )
        };
        let place = |l: &Recipe| {
            if l.only_marked {
                tr("nur auf markierten Flächen", "only on marked surfaces").to_owned()
            } else {
                l.place.label().to_lowercase()
            }
        };
        let (texture, place) = if self.layers.len() > 1 {
            let texture = self.layers.iter().map(size).collect::<Vec<_>>().join(", ");
            let place =
                self.layers.iter().enumerate().map(|(i, l)| format!("{} {}", i + 1, place(l))).collect::<Vec<_>>();
            (texture, place.join(", "))
        } else {
            (size(r), place(r))
        };
        let list = if self.to_list {
            tf!(" → Druckliste „{}“", " → print list “{}”", self.print_list())
        } else {
            String::new()
        };
        let file = format!("{} · {}{list}", r.quality.label(), r.format.extension().to_uppercase());
        let mut nodes = vec![Node::Form {
            id: "summary".into(),
            rows: vec![
                row(tr("Modell", "Model"), model),
                row(if self.layers.len() > 1 { tr("Ebenen", "Layers") } else { tr("Textur", "Texture") }, texture),
                row(tr("Wo", "Where"), place),
                row(tr("Datei", "File"), file),
            ],
            submit: None,
        }];
        if let Some((i, fraction, message)) = &self.batch.current {
            let left = self.batch.queue.len();
            let name = self.sources.get(*i).map_or("", |s| s.name.as_str());
            nodes.push(Node::Progress {
                fraction: Some(*fraction),
                text: Some(tf!("{}: {} (noch {})", "{}: {} ({} more)", name, message, left)),
            });
        }
        nodes
    }
}

/// How previews read marks; a new value makes the cached previews anew.
const PREVIEW_RULES: &str = "marks follow the layer; marked alone says where";

/// The steps, in order.
const STEP_MODEL: usize = 0;
const STEP_TEXTURE: usize = 1;
const STEP_WHERE: usize = 2;
const STEP_MAKE: usize = 3;

/// A heading with a line above it, as Bingrove's sections.
fn section(nodes: &mut Vec<Node>, title: &str) {
    if !nodes.is_empty() {
        nodes.push(Node::Separator);
    }
    nodes.push(Node::Label { text: title.into(), style: TextStyle::Strong });
}

impl GuestPanel for TexturePanel {
    fn new(_id: String, state: Option<String>) -> TexturePanel {
        let saved: Option<PanelState> = state.and_then(|s| serde_json::from_str(&s).ok());
        let old = saved.as_ref().is_some_and(|s| s.version < STATE_VERSION);
        let mut state = saved.unwrap_or_default();
        if state.layers.is_empty() {
            state.layers.push(Recipe::default());
        }
        state.active = state.active.min(state.layers.len() - 1);
        if state.hardness <= 0.0 && state.brush <= 0.0 {
            (state.brush, state.hardness) = (3.0, 50.0);
        }
        if old {
            state.migrate();
        }
        state.version = STATE_VERSION;
        state.host_changed(&crate::host_info());
        TexturePanel { state: RefCell::new(state) }
    }

    fn render(&self) -> String {
        guest::json(&View::new(self.state.borrow().render()))
    }

    fn event(&self, event: String) -> String {
        let Ok(event) = serde_json::from_str::<Event>(&event) else { return guest::effects(&[]) };
        guest::effects(&self.effects(event))
    }

    fn mesh(&self, key: String) -> Option<MeshData> {
        // Only names the panel made itself: no way out of the preview folder.
        if !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return None;
        }
        let path = format!("{}/{key}", work::PREVIEW_DIR);
        // Names starting with o or q are lists of triangles without texture, for the overlay.
        let data = if key.starts_with(['o', 'q']) { work::read_marks(&path) } else { work::read_mesh(&path) };
        data.map(Into::into)
    }

    fn snapshot(&self) -> String {
        guest::json(&*self.state.borrow())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    pub(super) fn open() -> TexturePanel {
        crate::lang::set("en");
        TexturePanel::new("texture".into(), None)
    }

    pub(super) fn view(panel: &TexturePanel) -> Value {
        serde_json::from_str(&panel.render()).unwrap()
    }

    pub(super) fn send(panel: &TexturePanel, event: Event) -> Vec<Effect> {
        panel.effects(event)
    }

    pub(super) fn change(panel: &TexturePanel, id: &str, value: Value) -> Vec<Effect> {
        send(panel, Event::Changed { id: id.into(), value })
    }

    pub(super) fn click(panel: &TexturePanel, id: &str) -> Vec<Effect> {
        send(panel, Event::Click { id: id.into() })
    }

    /// Every node of the view, depth first, hidden tabs included.
    pub(super) fn nodes(v: &Value) -> Vec<&Value> {
        let mut out = Vec::new();
        let mut stack = vec![v];
        while let Some(n) = stack.pop() {
            out.push(n);
            match n {
                Value::Object(map) => stack.extend(map.values().rev()),
                Value::Array(items) => stack.extend(items.iter().rev()),
                _ => {}
            }
        }
        out.into_iter().filter(|n| n.get("type").is_some()).collect()
    }

    pub(super) fn by_id<'a>(v: &'a Value, id: &str) -> Option<&'a Value> {
        nodes(v).into_iter().find(|n| n["id"] == id)
    }

    /// The panel as Meshgrove opens it from a model in the gallery, its preview shown.
    pub(super) fn with_model() -> TexturePanel {
        let panel = open();
        send(&panel, Event::ModelsOpened { ids: vec!["Lib/Airsoft/mount.stl".into()] });
        {
            let mut s = panel.state.borrow_mut();
            s.view.shown = Some("p1".into());
            s.view.shown_of = "Lib/Airsoft/mount.stl".into();
        }
        panel
    }

    /// The labels of the step tabs, as shown.
    fn step_labels(v: &Value) -> Vec<String> {
        by_id(v, "tabs").unwrap()["tabs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["label"].as_str().unwrap().to_owned())
            .collect()
    }

    fn selected_step(v: &Value) -> u64 {
        by_id(v, "tabs").unwrap()["selected"].as_u64().unwrap()
    }

    /// The nodes of the step in front only.
    fn step_nodes(v: &Value) -> Vec<&Value> {
        let tabs = by_id(v, "tabs").unwrap();
        let at = tabs["selected"].as_u64().unwrap() as usize;
        nodes(&tabs["tabs"][at])
    }

    fn ids_in<'a>(list: &[&'a Value]) -> Vec<&'a str> {
        list.iter().filter_map(|n| n["id"].as_str()).collect()
    }

    /// The line under the step in front: Back, Next, the spacer and Apply.
    fn nav(v: &Value) -> &Value {
        let tabs = by_id(v, "tabs").unwrap();
        let at = tabs["selected"].as_u64().unwrap() as usize;
        tabs["tabs"][at]["children"].as_array().unwrap().last().unwrap()
    }

    /// The button at the right end of that line.
    fn apply(v: &Value) -> &Value {
        nav(v)["children"].as_array().unwrap().last().unwrap()
    }

    /// The summary under the step in front, row by row: (label, text).
    fn summary(v: &Value) -> Vec<(String, String)> {
        let tabs = by_id(v, "tabs").unwrap();
        let at = tabs["selected"].as_u64().unwrap() as usize;
        let form = nodes(&tabs["tabs"][at]).into_iter().find(|n| n["id"] == "summary").expect("a summary");
        form["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r["label"].as_str().unwrap().to_owned(), r["node"]["text"].as_str().unwrap().to_owned()))
            .collect()
    }

    /// The tools over the 3D view.
    fn tools(v: &Value) -> Vec<&Value> {
        let view = by_id(v, "view").expect("the 3D view");
        nodes(&view["tools"])
    }

    #[test]
    fn a_model_from_the_gallery_opens_at_the_texture_step() {
        let panel = with_model();
        let v = view(&panel);
        assert_eq!(selected_step(&v), STEP_TEXTURE as u64);
        assert_eq!(step_labels(&v), ["✔ Model", "2 Texture", "3 Where", "4 Make"]);
        // Under the step: what will be made, then Back and Next, and Apply at the right end.
        assert_eq!(
            summary(&v),
            [
                ("Model".to_owned(), "mount.stl".to_owned()),
                ("Texture".to_owned(), "Knurl 5.0 × 0.60 mm".to_owned()),
                ("Where".to_owned(), "everywhere".to_owned()),
                ("File".to_owned(), "Normal · 3MF".to_owned()),
            ]
        );
        let kinds: Vec<&str> =
            nav(&v)["children"].as_array().unwrap().iter().map(|n| n["type"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["button", "button", "spacer", "button"]);
        assert_eq!((apply(&v)["id"].as_str(), apply(&v)["primary"].as_bool()), (Some("apply"), Some(true)));
        // The tools stand in the 3D view, with how the tool works in its corner.
        assert!(ids_in(&tools(&v)).contains(&"tool") && !ids_in(&step_nodes(&v)).contains(&"tool"));
        assert_eq!(by_id(&v, "view").unwrap()["caption"], "The preview is coarser than the finished file.");
    }

    #[test]
    fn next_and_back_walk_the_steps_and_the_ticks_stay() {
        let panel = with_model();
        click(&panel, "step_next");
        click(&panel, "step_next");
        let v = view(&panel);
        assert_eq!(selected_step(&v), STEP_MAKE as u64);
        assert!(by_id(&v, "quality").is_some());
        assert!(!ids_in(&step_nodes(&v)).contains(&"step_next"), "no Next in the last step");
        click(&panel, "step_back");
        click(&panel, "step_back");
        click(&panel, "step_back");
        click(&panel, "step_back");
        let v = view(&panel);
        assert_eq!(selected_step(&v), STEP_MODEL as u64);
        assert!(!ids_in(&step_nodes(&v)).contains(&"step_back"), "no Back in the first step");
        assert_eq!(step_labels(&v), ["1 Model", "✔ Texture", "✔ Where", "✔ Make"], "reached steps keep their tick");
        // A fresh panel: only the step in front, no ticks.
        assert_eq!(step_labels(&view(&open())), ["1 Model", "2 Texture", "3 Where", "4 Make"]);
        // A tab clicked directly counts as well.
        change(&panel, "tabs", json!(2));
        assert_eq!(selected_step(&view(&panel)), 2);
    }

    #[test]
    fn without_a_model_the_panel_says_how_to_start() {
        let panel = open();
        let v = view(&panel);
        assert_eq!(selected_step(&v), STEP_MODEL as u64);
        let next = by_id(&v, "step_next").unwrap();
        assert_eq!(next["enabled"], false);
        assert_eq!(apply(&v)["enabled"], false, "nothing to apply to");
        assert_eq!(summary(&v)[0].1, "none yet");
        assert!(
            nodes(&v).iter().any(|n| n["type"] == "notice" && n["text"].as_str().unwrap().contains("Apply texture"))
        );
        assert!(by_id(&v, "view").is_none());
        // Ahead to Texture without a model: Model carries no tick.
        change(&panel, "tabs", json!(STEP_TEXTURE));
        assert_eq!(step_labels(&view(&panel)), ["1 Model", "2 Texture", "3 Where", "4 Make"]);
        // A model chosen in the file dialog: on to its texture, as from the gallery.
        let panel = open();
        send(&panel, Event::FilePicked { id: "model".into(), name: "a.stl".into(), path: "/tmp/a.stl".into() });
        let v = view(&panel);
        assert_eq!(selected_step(&v), STEP_TEXTURE as u64);
        assert_eq!(step_labels(&v), ["✔ Model", "2 Texture", "3 Where", "4 Make"]);
    }

    #[test]
    fn the_rarer_settings_fold_away() {
        let panel = with_model();
        let v = view(&panel);
        let more = by_id(&v, "more").unwrap();
        assert!(more["label"].as_str().unwrap().starts_with("▸ More: All round"), "{more}");
        assert!(by_id(&v, "rotation").is_none() && by_id(&v, "mapping").is_none());
        click(&panel, "more");
        let v = view(&panel);
        assert!(by_id(&v, "rotation").is_some() && by_id(&v, "mapping").is_some() && by_id(&v, "invert").is_some());
        // All round blends nothing: the setting is hidden, not greyed out. A box blends its sides.
        assert!(by_id(&v, "blend").is_none());
        change(&panel, "mapping", json!("cubic"));
        assert!(by_id(&view(&panel), "blend").is_some());
        change(&panel, "mapping", json!("xy"));
        assert!(by_id(&view(&panel), "blend").is_none());
        click(&panel, "more");
        assert!(by_id(&view(&panel), "rotation").is_none(), "folded again");
    }

    #[test]
    fn layers_show_once_there_are_two() {
        let panel = with_model();
        let v = view(&panel);
        assert!(by_id(&v, "layer").is_none() && by_id(&v, "layer_blend").is_none());
        click(&panel, "add_layer");
        let v = view(&panel);
        let layer = by_id(&v, "layer").unwrap();
        assert_eq!(layer["options"].as_array().unwrap().len(), 2);
        assert_eq!(layer["selected"], "1", "the new layer is in front");
        assert!(by_id(&v, "layer_blend").is_some(), "with layer 1: covers it or is added");
        let rows = summary(&v);
        assert_eq!(rows[1], ("Layers".to_owned(), "Knurl 5.0 × 0.60 mm, Hexagons 5.0 × 0.60 mm".to_owned()));
        assert_eq!(rows[2].1, "1 everywhere, 2 only on marked surfaces", "a new layer goes on marked surfaces");
        change(&panel, "layer", json!("0"));
        assert!(by_id(&view(&panel), "layer_blend").is_none());
        click(&panel, "remove_layer");
        assert!(by_id(&view(&panel), "layer").is_none());
    }

    #[test]
    fn the_brush_settings_show_while_the_brush_is_in_hand() {
        let panel = with_model();
        assert!(by_id(&view(&panel), "brush").is_none());
        change(&panel, "tool", json!("brush"));
        let v = view(&panel);
        assert!(ids_in(&tools(&v)).contains(&"brush") && ids_in(&tools(&v)).contains(&"hardness"), "in the tools");
        change(&panel, "tool", json!("fill"));
        assert!(by_id(&view(&panel), "brush").is_none());
    }

    /// "Mark a surface": the edge angle is a slider in the tools; the light and each click
    /// take it, and a mark keeps the angle it was made with.
    #[test]
    fn the_edge_angle_of_a_surface_can_be_set() {
        let panel = with_model();
        assert!(by_id(&view(&panel), "fill_degrees").is_none(), "only with the tool in hand");
        change(&panel, "tool", json!("fill"));
        let v = view(&panel);
        let slider = by_id(&v, "fill_degrees").expect("the slider");
        assert_eq!(slider["value"], 30.0);
        assert_eq!(by_id(&v, "view").unwrap()["paint"]["surface_degrees"], 30.0);
        change(&panel, "fill_degrees", json!(8.0));
        assert_eq!(by_id(&view(&panel), "view").unwrap()["paint"]["surface_degrees"], 8.0, "the light follows");
        change(&panel, "fill_degrees", json!(500.0));
        assert_eq!(by_id(&view(&panel), "fill_degrees").unwrap()["value"], 90.0, "kept in range");
        change(&panel, "fill_degrees", json!(12.0));
        let hit = meshgrove_plugin_api::ui::MeshHit { triangle: 0, point: [0.0; 3], normal: [0.0, 0.0, 1.0] };
        send(&panel, Event::MeshPick { id: "view".into(), hit: Some(hit), shift: false });
        let s = panel.state.borrow();
        let op = s.sources[0].strokes.last().unwrap().ops[0];
        assert!(matches!(op, PaintOp::Fill { degrees, .. } if degrees == 12.0), "{op:?}");
    }

    /// While "Mark a surface" is in hand the model shows as it is: the surface that lights up is
    /// then the one a click marks (on the textured preview the relief cuts faces into patches).
    #[test]
    fn marking_a_surface_shows_the_model_as_it_is() {
        let panel = with_model();
        let plain_button = |panel: &TexturePanel| {
            let v = view(panel);
            let b = by_id(&v, "plain").unwrap();
            (b["label"].as_str().unwrap().to_owned(), b["enabled"].as_bool().unwrap_or(true))
        };
        assert!(!panel.state.borrow().shows_plain());
        assert_eq!(plain_button(&panel), ("Without texture".into(), true));
        change(&panel, "tool", json!("fill"));
        assert!(panel.state.borrow().shows_plain(), "the model as it is");
        assert_eq!(plain_button(&panel), ("With texture".into(), false), "nothing to switch meanwhile");
        change(&panel, "tool", json!("brush"));
        assert!(!panel.state.borrow().shows_plain(), "the brush paints on the textured preview");
        change(&panel, "tool", json!("off"));
        assert!(!panel.state.borrow().shows_plain());
    }

    /// The count under "Marked by hand" is the layer's marks since its last Clear: 3 marks, Clear
    /// all, and nothing is marked (Clear disabled); another layer's marks are its own.
    #[test]
    fn the_mark_count_is_the_layers_since_it_was_cleared() {
        let panel = with_model();
        change(&panel, "tabs", json!(STEP_WHERE));
        change(&panel, "tool", json!("fill"));
        let pick = |panel: &TexturePanel| {
            let hit = meshgrove_plugin_api::ui::MeshHit { triangle: 0, point: [0.0; 3], normal: [0.0, 0.0, 1.0] };
            send(panel, Event::MeshPick { id: "view".into(), hit: Some(hit), shift: false });
        };
        let count = |panel: &TexturePanel| {
            let v = view(panel);
            let text = nodes(&v)
                .into_iter()
                .filter_map(|n| n["text"].as_str())
                .find(|t| t.ends_with("marks") || t.ends_with("mark") || t.starts_with("Nothing marked"))
                .unwrap()
                .to_owned();
            (text, by_id(&v, "clear_marks").unwrap()["enabled"].as_bool().unwrap_or(true))
        };
        for _ in 0..3 {
            pick(&panel);
        }
        assert_eq!(count(&panel), ("3 marks".into(), true));
        click(&panel, "clear_marks");
        assert_eq!(count(&panel), ("Nothing marked yet".into(), false), "cleared");
        pick(&panel);
        assert_eq!(count(&panel), ("1 mark".into(), true), "marked anew");
        click(&panel, "add_layer");
        change(&panel, "tabs", json!(STEP_WHERE));
        assert_eq!(count(&panel), ("Nothing marked yet".into(), false), "a new layer has none");
        pick(&panel);
        pick(&panel);
        assert_eq!(count(&panel).0, "2 marks");
        change(&panel, "layer", json!("0"));
        assert_eq!(count(&panel).0, "1 mark", "the first layer's own");
    }

    /// Where: "Marked" is a place of its own, and what a mark means follows it.
    #[test]
    fn marked_is_a_place_and_marks_follow_it() {
        let panel = with_model();
        change(&panel, "tabs", json!(STEP_WHERE));
        let v = view(&panel);
        let place = by_id(&v, "place").unwrap();
        let values: Vec<&str> =
            place["options"].as_array().unwrap().iter().map(|o| o["value"].as_str().unwrap()).collect();
        assert_eq!(values, ["all", "outside", "inside", "marked"]);
        assert!(by_id(&v, "only_marked").is_none() && by_id(&v, "effect").is_none(), "no checkbox, no second switch");
        change(&panel, "place", json!("marked"));
        let v = view(&panel);
        assert_eq!(by_id(&v, "place").unwrap()["selected"], "marked");
        assert!(panel.state.borrow().recipe().only_marked);
        assert_eq!(summary(&v)[2].1, "only on marked surfaces");
        change(&panel, "tool", json!("fill"));
        let caption = by_id(&view(&panel), "view").unwrap()["caption"].as_str().unwrap().to_owned();
        assert!(caption.contains("this layer goes only there"), "{caption}");
        // A mark made now and one made before mean the same: what the layer says.
        let hit = meshgrove_plugin_api::ui::MeshHit { triangle: 0, point: [0.0; 3], normal: [0.0, 0.0, 1.0] };
        send(&panel, Event::MeshPick { id: "view".into(), hit: Some(hit), shift: false });
        let ops = |s: &PanelState| s.sources[0].ops(None, s.recipe().uid, s.recipe().only_marked);
        let is_include = |op: &texgrove_core::mask::Op| format!("{op:?}").contains("Include");
        assert!(ops(&panel.state.borrow()).iter().all(is_include));
        change(&panel, "place", json!("outside"));
        let s = panel.state.borrow();
        assert!(!s.recipe().only_marked && s.recipe().place == Place::Outside);
        assert!(ops(&s).iter().all(|op| !is_include(op)), "the same mark now keeps the texture off");
    }

    /// Marks of Texgrove 1.1 said themselves what they meant; read now, they keep it (Davis's
    /// example: a "texture only here" click on the top of a 10 mm cube, on a normal layer,
    /// textures the top alone, 2 of 12 triangles, as in 1.1). The old steps open where they did,
    /// and a state saved again is read as it is.
    #[test]
    fn marks_and_steps_of_texgrove_1_1_keep_their_meaning() {
        crate::lang::set("en");
        let cube = texgrove_core::shapes::cuboid([10.0, 10.0, 10.0]);
        let textured = |panel: &TexturePanel| {
            let s = panel.state.borrow();
            let r = s.recipe();
            let ops = s.sources[0].ops(None, r.uid, r.only_marked);
            let on = crate::recipe::On { ops: &ops, part: None };
            r.mask(&cube, &on).active(&cube).iter().filter(|&&a| a).count()
        };
        let click = |at: [f32; 3], normal: [f32; 3], include: bool| json!({"op": "fill", "point": at, "normal": normal, "include": include, "erase": false});
        let (top, side) = (([5.0, 5.0, 10.0], [0.0, 0.0, 1.0]), ([10.0, 5.0, 5.0], [1.0, 0.0, 0.0]));
        let old = |only_marked: bool, ops: Vec<Value>, tab: usize| {
            let state = json!({"sources": [{"reference": "Lib/cube.stl", "name": "cube.stl",
                                            "strokes": [{"layer": 0, "ops": ops}]}],
                               "layers": [{"only_marked": only_marked}], "tab": tab, "include": true});
            TexturePanel::new("texture".into(), Some(state.to_string()))
        };
        // "Only here" on the top of a normal layer: the layer goes only on the marked surfaces.
        let panel = old(false, vec![click(top.0, top.1, true)], 0);
        assert_eq!(textured(&panel), 2, "the top alone, as in 1.1");
        assert!(panel.state.borrow().recipe().only_marked);
        assert_eq!(panel.state.borrow().tab, STEP_TEXTURE, "the old Texture step");
        let note = panel.state.borrow().message.clone().unwrap().1;
        assert!(note.contains("layer 1") && note.contains("only on the marked"), "{note}");
        // Read again after a restart: the same, and nothing moves twice.
        let saved = panel.snapshot();
        assert!(!saved.contains("\"include\""), "{saved}");
        let again = TexturePanel::new("texture".into(), Some(saved));
        assert_eq!(textured(&again), 2);
        assert_eq!(again.state.borrow().tab, STEP_TEXTURE);
        assert!(again.state.borrow().message.is_none());
        // "No texture here" on the top of a normal layer: all but top and bottom, as before.
        let panel = old(false, vec![click(top.0, top.1, false)], 2);
        assert_eq!(textured(&panel), 8);
        assert!(!panel.state.borrow().recipe().only_marked);
        assert_eq!(panel.state.borrow().tab, STEP_MODEL, "the old Models step");
        // On a layer that went only where marked: "only here" on top and side, then "not here" on
        // the top: the side alone, as in 1.1 (read as "only here", it was top and side).
        let panel =
            old(true, vec![click(top.0, top.1, true), click(side.0, side.1, true), click(top.0, top.1, false)], 1);
        assert_eq!(textured(&panel), 2, "the side alone");
        assert_eq!(panel.state.borrow().tab, STEP_WHERE, "the old Where step");
    }

    /// A project saved with "outside only" and "only on surfaces I mark" both on opens as Marked,
    /// and Marked alone says where: the old place no longer counts, also in the file's note.
    #[test]
    fn an_old_only_marked_layer_shows_as_marked() {
        let old = json!({"sources": [{"reference": "Lib/a.stl", "name": "a.stl"}],
                         "layers": [{"place": "outside", "only_marked": true}], "tab": 2});
        let panel = TexturePanel::new("texture".into(), Some(old.to_string()));
        assert_eq!(by_id(&view(&panel), "place").unwrap()["selected"], "marked");
        let note = panel.state.borrow().recipe().describe(1);
        assert!(!note.contains("outside") && note.contains("only on marked surfaces"), "{note}");
        // A hollow box (a box with a box-shaped hollow): "outside only" keeps the hollow's walls
        // off; with Marked the old place keeps nothing off (the marks alone do).
        let mesh = {
            let mut mesh = texgrove_core::shapes::cuboid([30.0, 30.0, 30.0]);
            let hollow = texgrove_core::shapes::cuboid([20.0, 20.0, 20.0]);
            let base = mesh.positions.len() as u32;
            mesh.positions.extend(hollow.positions.iter().map(|p| p.map(|c| c + 5.0)));
            // Its faces look inwards, into the hollow.
            mesh.triangles.extend(hollow.triangles.iter().map(|[a, b, c]| [base + a, base + c, base + b]));
            mesh
        };
        let on = crate::recipe::On { ops: &[], part: None };
        let mut r = panel.state.borrow().recipe().clone();
        let kept_off = |r: &Recipe| r.mask(&mesh, &on).faces.iter().filter(|&&f| f != 0).count();
        r.only_marked = false;
        assert!(kept_off(&r) > 0, "outside only keeps the inner side off");
        r.only_marked = true;
        assert_eq!(kept_off(&r), 0, "with Marked the place no longer counts");
        // Choosing Marked anew clears the place too.
        change(&panel, "place", json!("inside"));
        change(&panel, "place", json!("marked"));
        assert_eq!(panel.state.borrow().recipe().place, Place::All);
    }

    /// The layer rows: a picture to put a layer in front, what it is, Remove for each.
    #[test]
    fn layers_are_rows_with_their_pictures() {
        let panel = with_model();
        click(&panel, "add_layer");
        click(&panel, "add_layer");
        let v = view(&panel);
        let picks: Vec<&Value> =
            (0..3).map(|i| by_id(&v, &format!("layer_pick:{i}")).expect("a picture per layer")).collect();
        assert_eq!(
            picks.iter().map(|p| p["selected"].as_bool().unwrap_or(false)).collect::<Vec<_>>(),
            [false, false, true]
        );
        let texts: Vec<&str> = step_nodes(&v).iter().filter_map(|n| n["text"].as_str()).collect();
        assert!(
            texts.contains(&"2 · Hexagons") && texts.contains(&"5.0 × 0.60 mm · covers · only marked surfaces"),
            "{texts:?}"
        );
        assert!(texts.contains(&"5.0 × 0.60 mm · everywhere"), "the first layer: {texts:?}");
        assert!(by_id(&v, "remove_layer:2").is_some());
        // Its own marks for the middle layer, then it goes: the marks go with it, the first one
        // stays in front.
        click(&panel, "layer_pick:1");
        change(&panel, "tool", json!("fill"));
        let hit = meshgrove_plugin_api::ui::MeshHit { triangle: 0, point: [0.0; 3], normal: [0.0, 0.0, 1.0] };
        send(&panel, Event::MeshPick { id: "view".into(), hit: Some(hit), shift: false });
        click(&panel, "layer_pick:0");
        let middle = panel.state.borrow().layers[1].uid;
        click(&panel, "remove_layer:1");
        let s = panel.state.borrow();
        assert_eq!((s.layers.len(), s.active), (2, 0), "the one in front stays in front");
        assert!(s.sources[0].strokes.iter().all(|st| st.layer != middle), "its marks went with it");
        drop(s);
        // The one in front goes: the one before comes forward. The last one cannot go.
        click(&panel, "layer_pick:1");
        click(&panel, "remove_layer:1");
        assert_eq!((panel.state.borrow().layers.len(), panel.state.borrow().active), (1, 0));
        click(&panel, "remove_layer:0");
        assert_eq!(panel.state.borrow().layers.len(), 1);
        assert!(by_id(&view(&panel), "layer_pick:0").is_none(), "one layer: no rows");
        // Nonsense from outside changes nothing.
        click(&panel, "layer_pick:9");
        click(&panel, "remove_layer:x");
        assert_eq!(panel.state.borrow().active, 0);
    }

    /// The tiles carry their names; the search looks through every group.
    #[test]
    fn tiles_have_names_and_the_search_finds_in_all_groups() {
        let panel = with_model();
        let tiles = |v: &Value| -> Vec<(String, String)> {
            nodes(v)
                .into_iter()
                .filter(|n| n["id"].as_str().is_some_and(|id| id.starts_with("texture:")))
                .map(|n| {
                    (n["id"].as_str().unwrap()[8..].to_owned(), n["caption"].as_str().unwrap_or_default().to_owned())
                })
                .collect()
        };
        let v = view(&panel);
        assert!(tiles(&v).contains(&("knurl".to_owned(), "Knurl".to_owned())), "{:?}", tiles(&v));
        assert!(tiles(&v).iter().all(|(_, caption)| !caption.is_empty()), "every tile named");
        change(&panel, "texture_search", json!("  BRICK "));
        let v = view(&panel);
        assert_eq!(by_id(&v, "texture_search").unwrap()["live"], true, "follows the typing");
        let found: Vec<String> = tiles(&v).into_iter().map(|(id, _)| id).collect();
        assert!(
            found.contains(&"bricks".to_owned()) && found.contains(&"cc0_red_brick".to_owned()),
            "patterns and nature: {found:?}"
        );
        assert_eq!(by_id(&v, "group").unwrap()["selected"], "", "no group while searching");
        // A found texture is taken like any.
        click(&panel, "texture:cc0_red_brick");
        assert_eq!(panel.state.borrow().recipe().texture, "cc0_red_brick");
        change(&panel, "texture_search", json!("zzzz"));
        let v = view(&panel);
        assert!(tiles(&v).is_empty());
        assert!(step_nodes(&v).iter().any(|n| n["text"] == "Nothing found for “zzzz”"));
        // A group picked ends the search.
        change(&panel, "group", json!("patterns"));
        let v = view(&panel);
        assert_eq!(by_id(&v, "texture_search").unwrap()["value"], "");
        assert_eq!(tiles(&v).len(), 10);
    }

    #[test]
    fn the_notes_fold_into_one_button() {
        let panel = with_model();
        panel.state.borrow_mut().view.warnings = vec!["Not cleanly closed".into(), "Too steep in 4,601 places".into()];
        let v = view(&panel);
        let button = by_id(&v, "notes").unwrap();
        assert_eq!(button["label"], "⚠ 2 notes");
        panel.state.borrow_mut().view.warnings.pop();
        assert_eq!(by_id(&view(&panel), "notes").unwrap()["label"], "⚠ 1 note", "one is a note");
        panel.state.borrow_mut().view.warnings.push("Too steep in 4,601 places".into());
        let warns = |list: Vec<&Value>| list.iter().filter(|n| n["type"] == "notice" && n["level"] == "warn").count();
        // Over the preview: the first part of the split.
        let over = |v: &Value| warns(nodes(&v["root"]["first"]));
        // In step 4 they stand in full; over the preview only when asked.
        click(&panel, "step_next");
        click(&panel, "step_next");
        let v = view(&panel);
        assert_eq!((warns(step_nodes(&v)), over(&v)), (2, 0), "in step 4");
        change(&panel, "tabs", json!(STEP_TEXTURE));
        let v = view(&panel);
        assert_eq!((warns(step_nodes(&v)), over(&v)), (0, 0));
        click(&panel, "notes");
        assert_eq!(over(&view(&panel)), 2, "over the preview");
    }

    #[test]
    fn while_files_are_made_the_bar_shows_how_far_and_cancel() {
        let panel = with_model();
        panel.state.borrow_mut().batch.current = Some((0, 0.62, "putting the texture on".into()));
        let v = view(&panel);
        assert_eq!(apply(&v)["id"], "cancel");
        assert!(step_nodes(&v).iter().any(|n| n["type"] == "progress"), "how far, under the step");
        click(&panel, "cancel");
        assert_eq!(apply(&view(&panel))["id"], "apply");
    }

    #[test]
    fn a_saved_state_from_before_the_steps_opens() {
        // Texgrove 1.1 kept the tab as 0 texture, 1 where, 2 models, 3 file.
        let old = json!({"sources": [{"reference": "Lib/a.stl", "name": "a.stl"}], "layers": [{}], "tab": 3});
        let panel = TexturePanel::new("texture".into(), Some(old.to_string()));
        let v = view(&panel);
        assert!(selected_step(&v) <= STEP_MAKE as u64);
        assert!(by_id(&v, "apply").is_some());
    }

    /// Every form keeps the tidy rules: no checkbox beside a field in a row.
    fn tidy(v: &Value) -> Result<(), String> {
        for n in nodes(v) {
            if n["type"] == "row" {
                let kinds: Vec<&str> =
                    n["children"].as_array().unwrap().iter().filter_map(|c| c["type"].as_str()).collect();
                if kinds.contains(&"checkbox")
                    && kinds.iter().any(|k| ["select", "number_input", "text_input"].contains(k))
                {
                    return Err(format!("checkbox beside a field: {n}"));
                }
            }
        }
        Ok(())
    }

    /// A user clicking about: steps, tabs, tools, layers, settings, folding and unfolding. The
    /// panel renders every time, keeps its numbers in range and its forms tidy.
    #[test]
    fn clicking_about_keeps_the_panel_whole() {
        let mut seed = 0x51_7cc1_b727_220a_u64;
        let mut rnd = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n.max(1) as u64) as usize
        };
        let clicks = [
            "step_next",
            "step_back",
            "add_layer",
            "remove_layer",
            "more",
            "notes",
            "plain",
            "undo",
            "redo",
            "clear_marks",
            "upright",
            "unstamp",
            "texture:hexagons",
            "texture:dots",
            "layer_pick:0",
            "layer_pick:2",
            "layer_pick:3",
            "remove_layer:0",
            "remove_layer:1",
            "remove_layer:3",
        ];
        let changes: Vec<(&str, Vec<Value>)> = vec![
            ("tabs", (0..5).map(|i| json!(i)).collect()),
            ("tool", ["off", "fill", "brush", "lay"].map(|t| json!(t)).to_vec()),
            ("layer", (0..5).map(|i| json!(i.to_string())).collect()),
            ("mapping", ["triplanar", "stamp", "xy", "cylindrical"].map(|t| json!(t)).to_vec()),
            ("place", ["all", "outside", "inside"].map(|t| json!(t)).to_vec()),
            ("group", ["favourites", "patterns", "nature", "hero", "own"].map(|t| json!(t)).to_vec()),
            ("tile", vec![json!(0.0), json!(5.0), json!(1e9), json!(-3.0)]),
            ("depth", vec![json!(0.6), json!(50.0)]),
            ("to_list", vec![json!(true), json!(false)]),
            ("quality", ["draft", "normal", "fine"].map(|t| json!(t)).to_vec()),
            ("fill_degrees", vec![json!(1.0), json!(45.0), json!(-5.0)]),
            ("texture_search", vec![json!("brick"), json!(""), json!("zz")]),
            ("place", vec![json!("marked")]),
            ("layer_blend", ["add", "cover"].map(|t| json!(t)).to_vec()),
        ];
        for round in 0..20 {
            let panel = if round % 4 == 0 { open() } else { with_model() };
            for step in 0..150 {
                if rnd(3) == 0 {
                    click(&panel, clicks[rnd(clicks.len())]);
                } else {
                    let (id, values) = &changes[rnd(changes.len())];
                    change(&panel, id, values[rnd(values.len())].clone());
                }
                let v = view(&panel);
                let s = panel.state.borrow();
                assert!(!s.layers.is_empty() && s.layers.len() <= 4, "round {round} step {step}");
                assert!(s.active < s.layers.len(), "round {round} step {step}: active layer");
                assert!(s.tab <= STEP_MAKE && s.reached >= s.tab, "round {round} step {step}: steps");
                assert!(selected_step(&v) <= STEP_MAKE as u64);
                let last = apply(&v)["id"].as_str().unwrap_or_default();
                assert!(last == "apply" || last == "cancel", "round {round} step {step}: {last}");
                tidy(&v).unwrap_or_else(|e| panic!("round {round} step {step}: {e}"));
            }
        }
    }
}
