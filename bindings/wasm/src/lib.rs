//! # kition-cad-kit
//!
//! The CAD engine for Kition's in-page editor, on the Kition SDK. [`CadDocument`] implements
//! [`KitDocument`] for a Kition CAD drawing (DXF) and [`KitTools`] for Kition CAD's way of working:
//! a drawing tool starts its command, a click answers the command's prompt with a point (object
//! snaps applied), and with no command running a click or drag selects. The prompt shows as a
//! status line. The command line is the `command.runLine` command (`{"text": "line"}`), for the host's
//! command-line bar and for agents; the rail follows the command it starts.
//!
//! Document pixels: the drawing's limits and extents, with a margin, y down, at a power-of-two
//! scale that puts the longer side between half of [`DOC_SIDE`] and [`DOC_SIDE`] pixels. The scale
//! follows the drawing alone, so a saved drawing reopens to the same pixels, and it changes only
//! when the drawing doubles or halves in size. Model space is drawn on
//! white paper, colour 7 black, as on a plot; the on-screen editor gives its canvas colour instead
//! (`setBackdrop`), colour 7 then black or white against it, and draws the grid itself.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod acts;
pub mod agent_face;
pub mod agent_text;
pub mod check;
mod collab;
mod command_line;
#[cfg(test)]
mod command_line_tests;
mod comments;
#[cfg(test)]
mod conformance;
mod context;
#[cfg(test)]
mod cursor_tests;
pub mod document_text;
#[cfg(test)]
mod drafting_tests;
mod dynamic_input;
#[cfg(test)]
mod dynamic_input_tests;
mod files;
mod fonts;
mod grip_edit;
#[cfg(test)]
mod grip_edit_tests;
#[cfg(test)]
mod handling_tests;
mod in_place;
#[cfg(test)]
mod in_place_tests;
mod interaction;
pub mod links;
mod live;
mod params;
mod place;
mod properties;
#[cfg(test)]
mod properties_tests;
mod query;
mod read_fields;
mod render;
mod scan;
mod selection;
#[cfg(test)]
mod status_bar_tests;
mod tools;

use std::cell::RefCell;

use kition_cad_color::Rgb;
use kition_cad_engine::prompt::Input;
use kition_cad_engine::{Session, View};
use kition_cad_geom::{Bounds2, Vec2};
use kition_cad_render::raster::{self as cad_raster, RasterOptions};
use kition_cad_render::{DisplayList, Kind};
use kition_kit::raster::{self, Frame};
use kition_kit::tools::{KitTools, PointerAction, ToolInfo, ToolMods, ToolOverlay, ToolPointer, ToolRequest, ToolResponse};
use kition_kit::{KitCommand, KitDocument, MAX_RENDER_SIDE};
use serde_json::{Value, json};

pub use context::AGENT_TOLERANCE;
/// The engine, for the headless kit's tests of the agent's face ([`kition_cad_engine::agent`]).
pub use kition_cad_engine as engine;

/// The editor's state in [`KitDocument::inspect`], as JSON Pointers: the space shown and its
/// MSPACE viewport, the view, the selection and the selected objects, the view the editor is asked
/// to show, the command line's prompt and running command, the drafting modes, and the canvas's
/// drawing units per pixel (which follow the space shown). It describes the editing session, not
/// the drawing, so a headless host leaves it out of what an agent reads
/// (`kition_headless::KitInfo::volatile`) and `testing::check_context` does not compare it; every
/// space's own facts are in `/layouts`, and `entities {layout}` lists any space's entities.
pub const EDITOR_STATE: &[&str] =
    &["/space", "/viewport", "/view", "/selection", "/selectedObjects", "/viewRequest", "/prompt", "/running", "/drafting", "/units"];

/// The most document pixels on a drawing's longer side.
pub const DOC_SIDE: f64 = 2000.0;
/// Margin around the drawing's limits and extents, as a fraction of its size.
const MARGIN: f64 = 0.05;
/// The viewport height (pixels) the engine's pick and snap apertures are measured against.
const VIEWPORT_PX: f64 = 1000.0;
/// The width of zero-lineweight lines in document pixels at 1:1.
const HAIRLINE: f64 = 2.0;
/// Hairline widths per millimetre of lineweight while lineweights are shown (LWDISPLAY): a 0.25 mm
/// line is drawn as a hairline, thinner ones too (a line is never thinner than a hairline).
const LINEWEIGHT_PX_PER_MM: f32 = 4.0;
/// A drag shorter than this (screen pixels) is a click.
const DRAG_PX: f64 = 4.0;

const PAPER: Rgb = Rgb(255, 255, 255);
/// Kition CAD's brand colour (`ui.brand.light` in `kit.json`) for the tool previews.
const ACCENT: [u8; 4] = [79, 109, 138, 255];
const SELECTED: [u8; 4] = [37, 99, 235, 255];
const SNAP: [u8; 4] = [234, 140, 0, 255];
const WINDOW: [u8; 4] = [37, 99, 235, 255];
const CROSSING: [u8; 4] = [22, 163, 74, 255];
/// The selection window's see-through fill, blue for a window and green for a crossing.
const WINDOW_FILL: [u8; 4] = [37, 99, 235, 38];
const CROSSING_FILL: [u8; 4] = [22, 163, 74, 38];
/// A preview's guide that is not part of the result (MOVE's line from the base point to the
/// cursor), so it does not read as a line being drawn.
const GUIDE: [u8; 4] = [47, 107, 255, 255];
/// The cursor's own overlays (the crosshair's anchor and the coordinate readout's label) are fully
/// transparent: the editor draws the crosshair and the readout itself (`web/src/cursor.ts`), and a
/// host that draws overlays plainly shows nothing for them.
pub const CURSOR: [u8; 4] = [0, 0, 0, 0];

/// The drawing tools on the rail, in the classic order: (command, group, icon). Icon names are
/// `tool-<kind>`, which Kition's editor maps to its own icons.
const TOOLS: &[(&str, usize, &str)] = &[
    ("line.add", 1, "tool-line"),
    ("polyline.add", 1, "tool-pen"),
    ("circle.add", 2, "tool-ellipse"),
    ("arc.add", 2, "tool-arc"),
    ("ellipse.add", 2, "tool-ellipse"),
    ("rectangle.add", 3, "tool-rect"),
    ("polygon.add", 3, "tool-polygon"),
    ("spline.add", 4, "tool-curvature"),
    ("hatch.add", 4, "tool-bucket"),
    ("multilineText.add", 5, "tool-type"),
    ("text.add", 5, "tool-type"),
    ("dimension.addLinear", 6, "tool-measure"),
    ("dimension.addAligned", 6, "tool-measure"),
    ("dimension.addRadius", 6, "tool-measure"),
    ("object.move", 7, "tool-move"),
    ("object.copy", 7, "tool-copy"),
    ("object.rotate", 8, "tool-rotate"),
    ("object.scale", 8, "tool-scale"),
    ("object.mirror", 8, "tool-reflect"),
    ("object.offset", 9, "tool-offset"),
    ("object.trim", 9, "tool-scissors"),
    ("object.extend", 9, "tool-extend"),
    ("object.fillet", 9, "tool-fillet"),
    ("object.delete", 10, "tool-eraser"),
];

/// Document pixels of the drawing: `px = (x - x0) * k`, `py = (y1 - y) * k`.
#[derive(Clone, Copy, Debug)]
struct Placement {
    x0: f64,
    y1: f64,
    k: f64,
    width: f64,
    height: f64,
}

impl Placement {
    fn of(bounds: Bounds2, k: f64) -> Self {
        Self { x0: bounds.min.x, y1: bounds.max.y, k, width: (bounds.width() * k).max(1.0), height: (bounds.height() * k).max(1.0) }
    }

    fn to_world(self, x: f64, y: f64) -> Vec2 {
        Vec2::new(self.x0 + x / self.k, self.y1 - y / self.k)
    }

    fn to_doc(self, p: Vec2) -> (f64, f64) {
        ((p.x - self.x0) * self.k, (self.y1 - p.y) * self.k)
    }
}

/// The display list of the drawing, built once per revision.
struct Built {
    revision: u64,
    space: kition_cad_doc::Space,
    /// Built with lineweights and transparency shown (LWDISPLAY, TRANSPARENCYDISPLAY).
    shown: (bool, bool),
    /// The fonts its text was laid out with ([`kition_cad_fonts::package::epoch`]).
    fonts: u64,
    list: DisplayList,
}

/// One open Kition CAD drawing.
pub struct CadDocument {
    session: Session,
    // The isolated command machine at the same prompt, for lease planning.
    plan_running: Option<kition_cad_engine::Running>,
    built: RefCell<Option<Built>>,
    /// Whether the drawing's words were looked through for the package's fonts they need ([`fonts`]).
    fonts_looked: std::cell::Cell<bool>,
    /// Where the pointer is, in drawing units, and what it snapped to.
    cursor: Option<Vec2>,
    snapped: Option<(Vec2, &'static str)>,
    /// What the cursor pipeline made of the pointer ([`interaction`]): the point a click there
    /// gives, the object snap behind it and the tracking path it lies on.
    aim: Option<Vec2>,
    hit: Option<kition_cad_engine::snap::SnapHit>,
    track: Option<kition_cad_engine::snap::tracking::Track>,
    /// The object snap under the press not yet released (a deferred tangent goes in as one).
    press_hit: Option<kition_cad_engine::snap::SnapHit>,
    /// Whether Shift was held at the last pointer event.
    shift: bool,
    /// The object under the pick box, for the rollover highlight: picked again only when the
    /// pointer moves ([`interaction`]).
    hover: Option<kition_cad_doc::Handle>,
    /// The editor's canvas colour (`setBackdrop`): drawn behind the drawing instead of white paper,
    /// and the editor then draws the grid itself over the whole canvas.
    backdrop: Option<Rgb>,
    /// The tracking clock, in seconds ([`interaction`]): only a pointer move repeated where the
    /// last one was (the page sends one when the pointer rests) moves it on.
    clock: f64,
    rest: Option<(f64, f64)>,
    /// What the acquired tracking points belong to (the running command, or a hot grip).
    tracking_for: Option<String>,
    /// A press not yet released: where it went down (drawing units, document pixels).
    press: Option<(Vec2, (f64, f64))>,
    dragging: bool,
    /// The grip edit going on ([`grip_edit`]): hot grips, their mode and options.
    hot_grip: Option<grip_edit::GripEdit>,
    /// Grips made hot with Shift+click, waiting for the click that starts their edit.
    marked: Vec<grip_edit::HotGrip>,
    /// The grip under the pointer (warm), and the grip a press not yet released went down on (the
    /// release clicks it however far the pointer went).
    hover_grip: Option<grip_edit::HotGrip>,
    press_grip: Option<grip_edit::HotGrip>,
    viewport_synced: bool,
    view_request: Option<Value>,
    view_serial: u64,
    /// The tool the host was last told is active; the next answer switches the host's rail when
    /// the running command differs (one a menu or the command line started, or one that ended).
    reported: RefCell<String>,
    /// The editor states [`KitDocument::editor_state`] answered, for
    /// [`KitDocument::restore_editor_state`] ([`context`]).
    kept: std::sync::Mutex<context::Kept>,
    /// Refreshed by model_export before every exchange transaction, including after commands.
    batch_entities: std::sync::Arc<std::sync::Mutex<std::collections::BTreeSet<kition_kit::kdm::ObjectId>>>,
    /// Imported names without persisted IDs or DXF handles cannot prove reread continuity.
    unproven_record_ids: std::collections::BTreeSet<String>,
    /// A DXF as it was opened: its bytes and the drawing. Saved by an agent's tools without a
    /// change, it is written back as it was: the kit's own records (its record ids) go into the
    /// file only once the drawing changed.
    foreign: Option<(Vec<u8>, kition_cad_doc::Drawing)>,
    /// The command line's history ([`command_line`]): what the person's entries and the commands
    /// they ran wrote, the last [`command_line::HISTORY_LINES`] lines, and how many lines it has
    /// ever had.
    history: std::collections::VecDeque<String>,
    history_serial: u64,
    /// What the `.kcad` file the drawing was opened from holds besides its content (its document
    /// and the entries this build does not know, written back by [`KitDocument::save`]); `None`
    /// for a DXF or a new drawing.
    native: Option<kdm_model::file::FileBase>,
    /// A drawing made for a `.kcad` file ([`KitDocument::create`]): it saves as one.
    kcad: bool,
    /// A comment was written since the last save: there is something to save although the drawing
    /// itself is as it was. A `.kcad` keeps the comment in the file; a DXF's goes into the comments
    /// part beside it, which a host keeps when it saves the drawing.
    comments_unsaved: bool,
    /// The comment threads as they are saved, once some changed or were saved here.
    saved_threads: Option<Vec<kition_kit::kdm::comment::CommentThread>>,
    /// What the person the editor serves may do with comments (`setCommentRole`, KitCommon
    /// CM-C12): every comment command runs with it.
    comment_role: kition_kit::comments::Role,
    /// The display name of the person the editor serves (`setCommentName`, KitCommon CM-C12): a
    /// comment whose author is only a name is theirs when it is this name.
    comment_name: Option<String>,
    /// What is typed in the dynamic input boxes ([`dynamic_input`]): a locked value holds the
    /// cursor.
    dynamic_entry: dynamic_input::DynamicEntry,
    /// The last double-click's request to edit an object in place ([`in_place`]), and how many
    /// there have been.
    edit_request: Option<Value>,
    edit_serial: u64,
}

/// The parameter names of commands that read or write files outside the document, as
/// `kition-headless` refuses them for agents. The command line refuses these commands too, so it
/// is no way around that.
const FILE_PARAMS: &[&str] = &["path", "paths", "folder", "dir", "directory", "output", "outputDir", "file", "files", "target"];

/// Whether a command's parameter notation (`{path, format?: dxf|dwg}`) names a file parameter.
fn names_a_file(params: &str) -> bool {
    let mut rest = params;
    while let Some(start) = rest.find(|c: char| c.is_ascii_alphabetic()) {
        let word_end = rest[start..].find(|c: char| !c.is_ascii_alphanumeric()).map_or(rest.len(), |end| start + end);
        let word = &rest[start..word_end];
        let next = rest[word_end..].trim_start().chars().next();
        if FILE_PARAMS.contains(&word) && matches!(next, Some('?' | ':' | ',' | '}')) {
            return true;
        }
        rest = &rest[word_end..];
    }
    false
}

/// The command line's gate ([`kition_cad_engine::Session::step_gate`]): what typed text may start or
/// run, however it is written (`_RECOVER`, `.open`, `-insert`, a `'recover` typed while another
/// command runs, `name {json}`, a script line). A command that reads or writes files never runs
/// from the command line: the host opens, saves and exports drawings (KHP A28, A29). A command
/// typed with its parameters then asks the host's gate, as a direct call does
/// (`kition_kit::dispatch::may_run`; without a host it allows everything), so the command line runs
/// nothing its caller could not run directly. The commands whose top level takes any DIM* key
/// ([`OPEN_PARAMETERS`]) check their keys themselves.
fn command_line_gate(command: &str, params: Option<&Value>) -> Result<(), String> {
    if kition_cad_engine::cmd::find_command(command).is_some_and(|spec| names_a_file(spec.params)) {
        return Err(format!(
            "{} reads or writes files, which the command line cannot do here",
            kition_cad_engine::cmd::typed_name(command).to_ascii_uppercase()
        ));
    }
    match params {
        Some(params) if !OPEN_PARAMETERS.contains(&command) => kition_kit::dispatch::may_run(command, params),
        _ => Ok(()),
    }
}

/// Commands that change the drawing although the engine does not record them as undoable steps:
/// the history itself, and the commands that make, open, close, recover, save, or switch drawings.
const DOCUMENT_COMMANDS: &[&str] = &[
    "edit.undoStep",
    "edit.undoMany",
    "edit.redoStep",
    "file.new",
    "file.open",
    "file.close",
    "file.closeAll",
    "file.recover",
    "file.save",
    "file.saveAs",
    "file.switch",
];

/// Whether running a command changes the drawing (the catalog's `mutates`): its edits (the
/// engine's undoable commands) and [`DOCUMENT_COMMANDS`]. Selection, zoom and pan, drafting
/// toggles, queries, and outputs (plot, PDF, the drawing's bytes) do not.
fn changes_document(spec: &kition_cad_engine::cmd::CommandSpec) -> bool {
    spec.undoable || DOCUMENT_COMMANDS.contains(&spec.id)
}

/// A layout's page as an agent reads it: the members plot.pageSetup takes, margins by side, the
/// paper by its name where it is one of the kit's paper sizes (else by its width and height).
fn agent_page(page: &kition_cad_doc::PageSetup) -> Value {
    let [left, bottom, right, top] = page.margins_mm;
    let mut out = json!({
        "width": page.width_mm,
        "height": page.height_mm,
        "landscape": page.landscape,
        "margins": { "left": left, "top": top, "right": right, "bottom": bottom },
        "scale": page.scale,
        "scaleToFit": page.scale_to_fit,
        "plotStyleTable": page.plot_style_table,
        "lineweights": page.lineweights,
    });
    if kition_cad_render::paper_size(&page.paper).is_some() {
        out["paper"] = json!(page.paper);
    }
    out
}

fn engine_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Writes an export to `path` through a file beside it, so a failed write leaves no part of a file.
#[cfg(not(target_arch = "wasm32"))]
fn write_export(path: &str, bytes: &[u8]) -> Result<(), String> {
    let partial = format!("{path}.kition-cad-tmp");
    std::fs::write(&partial, bytes).map_err(|error| format!("{path}: {error}"))?;
    std::fs::rename(&partial, path).map_err(|error| format!("{path}: {error}"))
}

#[cfg(target_arch = "wasm32")]
fn write_export(_path: &str, _bytes: &[u8]) -> Result<(), String> {
    Err("file.export: the browser writes no paths; omit `path` to get the file as base64 `data`".into())
}

fn union(a: Bounds2, b: Bounds2) -> Bounds2 {
    if a.is_empty() {
        return b;
    }
    if b.is_empty() {
        return a;
    }
    Bounds2::new(Vec2::new(a.min.x.min(b.min.x), a.min.y.min(b.min.y)), Vec2::new(a.max.x.max(b.max.x), a.max.y.max(b.max.y)))
}

/// The formats the drawing exports to (`kit.json` `exports`, KHP A41), all through `file.export`:
/// model space (or the `layout` named) framed to its extents, as `kition_cad_io` writes images (PDF
/// on its page setup's paper, fitted in model space; SVG and PNG with a small margin). Text is
/// drawn with the kit's own stroke font or, natively, the TrueType font a style names. DWG is left
/// out: the web build cannot write it.
const EXPORTS: &[&str] = &["pdf", "svg", "png"];

/// The zoom `view.zoom` takes, a ratio of the drawing's actual size (1 is 100%).
const MIN_ZOOM: f64 = 0.01;
const MAX_ZOOM: f64 = 100.0;

/// A PNG's size at `scale` 1: the space's extents, with a small margin, in 1200 × 800 pixels.
const PNG_BASE: (f64, f64) = (1200.0, 800.0);
/// The PNG's `scale` when none is given (2400 × 1600 pixels), and the largest one.
const PNG_DEFAULT_SCALE: f64 = 2.0;
const PNG_MAX_SCALE: f64 = 4.0;

/// `file.export`'s parameter `key`, absent when missing or null; another type than `T` is refused.
/// A new Kition document id (a drawing that is no document yet: a new one, a DXF that names none).
fn new_doc_id() -> String {
    kdm_model::kition_kit::kdm::DocId::new().to_string()
}

/// A file name's extension in lower case, empty for none.
fn extension(name: &str) -> String {
    std::path::Path::new(name).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Whether `name` is a `.kcad` file's (Kition CAD's own drawing file).
fn native_name(name: &str) -> bool {
    extension(name) == "kcad"
}

fn export_param<'a, T>(params: &'a Value, key: &str, read: fn(&'a Value) -> Option<T>, kind: &str) -> Result<Option<T>, String> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => read(value).map(Some).ok_or_else(|| format!("file.export: `{key}` is {kind}, not {value}")),
    }
}

/// Commands whose top level takes any dimension style field as a key (as DIMSTYLE and
/// DIMOVERRIDE do), so a schema cannot list them; every other command refuses a key
/// its schema does not name (platform rule E7a).
const OPEN_PARAMETERS: &[&str] = &["dimensionStyle.open", "dimensionStyle.openManager", "dimensionStyle.override", "dimension.override"];

/// The binding's own commands, which refuse a value in another form themselves, typed and naming
/// the one form (`render.rs`, [`CadDocument::export_bytes`]).
const SELF_CHECKED: &[&str] = &[render::RENDER, "file.export"];

/// Refuses, before the command runs, a call its parameter schema does not take: a key the schema
/// does not name (platform rule E7a), and a value given in another form than its key's (`"2"` for
/// a number, `"yes"` for true or false, a list for a name), in the words kition-headless's gate
/// answers, so the editor (a person's call, a script, an agent in the editor) is told what the
/// headless kit tells, instead of the command running with the value dropped or replaced by a
/// default. A key left out is not asked for here: a command started without its parameters
/// prompts for them, and one that needs a key says so itself.
fn refuse_call(command: &str, schema: &Value, params: &Value) -> Result<(), String> {
    kition_kit::schema::refuse_unknown(command, schema, params)?;
    if SELF_CHECKED.contains(&command) {
        return Ok(());
    }
    let (Some(members), Some(given)) = (schema.as_object(), params.as_object()) else { return Ok(()) };
    let present: serde_json::Map<String, Value> = members
        .iter()
        .filter(|(key, _)| given.get(key.as_str()).is_some_and(|value| !value.is_null()))
        .map(|(key, node)| (key.clone(), node.clone()))
        .collect();
    let errors = kition_kit::schema::param_errors(&Value::Object(present), given);
    if errors.is_empty() { Ok(()) } else { Err(kition_kit::schema::refusal(&errors)) }
}

impl CadDocument {
    /// Each command's parameter schema, as the catalogue offers it to agents; read once, since a
    /// command's parameters do not change with the drawing.
    fn parameter_schemas(&self) -> &'static std::collections::HashMap<String, Value> {
        static SCHEMAS: std::sync::OnceLock<std::collections::HashMap<String, Value>> = std::sync::OnceLock::new();
        SCHEMAS.get_or_init(|| self.editor_commands().into_iter().filter_map(|command| Some((command.id, command.schema?))).collect())
    }

    /// The drawing exported as `format`, one of [`EXPORTS`], with `file.export`'s parameters
    /// (`layout`; for a PDF its page setup, `kition_cad_io::pdf::PAGE_SETUP_PARAMS`; for a PNG its
    /// `scale`); the drawing is left as it is.
    fn export_bytes(&self, format: &str, params: &Value) -> Result<Vec<u8>, String> {
        let format = format.trim().trim_start_matches('.').to_ascii_lowercase();
        if !EXPORTS.contains(&format.as_str()) {
            return Err(format!(
                "a drawing exports to {}, not {}; to save the drawing itself, save it as .dxf",
                EXPORTS.join(", "),
                if format.is_empty() { "an empty format".to_owned() } else { format!(".{format}") }
            ));
        }
        let given = |key: &str| params.get(key).is_some_and(|value| !value.is_null());
        if format != "pdf"
            && let Some(key) = kition_cad_io::pdf::PAGE_SETUP_PARAMS.iter().find(|key| given(key))
        {
            return Err(format!("file.export: `{key}` applies to pdf only, not {format}"));
        }
        if format != "png" && given("scale") {
            return Err(format!("file.export: `scale` applies to png only, not {format}"));
        }
        let doc = self.session.doc().map_err(engine_error)?;
        let space = match export_param(params, "layout", Value::as_str, "\"Model\" or a layout's name")? {
            None => kition_cad_doc::Space::Model,
            Some(name) if name.eq_ignore_ascii_case("model") => kition_cad_doc::Space::Model,
            Some(name) => kition_cad_doc::Space::Paper(
                doc.layout(name).map(|layout| layout.name.clone()).ok_or_else(|| format!("file.export: no layout `{name}`"))?,
            ),
        };
        match format.as_str() {
            "pdf" => kition_cad_io::pdf(doc, &space, &kition_cad_io::PdfOptions::from_params(params, "file.export")?),
            "svg" => Ok(kition_cad_io::svg::export_window(doc, &space, None).into_bytes()),
            _ => {
                let scale = export_param(params, "scale", Value::as_f64, "a number")?.unwrap_or(PNG_DEFAULT_SCALE);
                if !(scale.is_finite() && scale > 0.0 && scale <= PNG_MAX_SCALE) {
                    return Err(format!("file.export: `scale` is a number above 0 and at most {PNG_MAX_SCALE}, not {scale}"));
                }
                let (width, height) = ((PNG_BASE.0 * scale).round().max(1.0) as u32, (PNG_BASE.1 * scale).round().max(1.0) as u32);
                kition_cad_io::png(doc, &space, width, height)
            }
        }
        .map_err(engine_error)
    }

    /// `file.export {format, path?, layout?, ...}` (KitCommon CM-F1, CM-F2), the command `cad_export`
    /// runs (`kit.json` `agent.export`, Kition platform K21) and the editor's File › Export...
    /// Without `path` it answers the file as base64 `data` and the caller writes it (the editor
    /// through the host); with `path` it writes the file there, where the drawing may reach files
    /// by path (never in the browser, never where a host owns every file).
    fn export_command(&self, params: &Value) -> Result<Value, String> {
        let format =
            params.get("format").and_then(Value::as_str).ok_or_else(|| format!("file.export needs `format`: one of {}", EXPORTS.join(", ")))?;
        let bytes = self.export_bytes(format, params)?;
        let format = format.trim().trim_start_matches('.').to_ascii_lowercase();
        match export_param(params, "path", Value::as_str, "a file's path")? {
            None => Ok(json!({ "format": format, "data": kition_cad_engine::cmd::file::base64_encode(&bytes), "bytes": bytes.len() })),
            Some(path) => {
                let extension = std::path::Path::new(path).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                if extension != format {
                    return Err(format!("file.export: `path` names a .{extension} file, not a .{format} file"));
                }
                self.session.files_by_path("file.export").map_err(engine_error)?;
                write_export(path, &bytes)?;
                Ok(json!({ "format": format, "path": path, "bytes": bytes.len() }))
            }
        }
    }

    /// The bytes of the DXF the drawing was opened from, where a save gives them back: the drawing
    /// is as it was opened, and an agent's tools save it, a comment alone is to save (a DXF has
    /// none, their home is beside it) or the drawing lacks some of the file. They are without the
    /// kit's own records (decisions batch 4).
    fn as_opened(&self) -> Option<&[u8]> {
        let state = self.session.state().ok()?;
        let (bytes, opened) = self.foreign.as_ref()?;
        let asked = agent_face::agent_face() || self.comments_unsaved || !state.unread.is_empty();
        let kept = asked && !state.repairs_to_save() && state.doc.same_content(opened);
        kept.then_some(bytes.as_slice())
    }

    /// The document of `session`, which reaches no file by path when a host owns every file
    /// (`kition_kit::host::hosting`, KHP A29: kition-headless says so before it opens or creates a
    /// drawing, and [`KitDocument::hosted`] after), and whose command line passes
    /// [`command_line_gate`].
    fn from_session(mut session: Session) -> Self {
        // DXF regenerates these caches on every save. Keep them out of the agent model;
        // the raw Drawing/KDM bridge still preserves imported headers exactly.
        let has_kdm_state = session.kdm().is_some();
        if let Ok(state) = session.state_mut() {
            let clean = !state.is_dirty();
            let header = &mut std::sync::Arc::make_mut(&mut state.doc).header.vars;
            for key in ["EXTMIN", "EXTMAX", "HANDSEED"] {
                header.remove(key);
            }
            if clean {
                state.saved = state.doc.clone();
            }
        }
        if has_kdm_state {
            session.sync_kdm();
        }
        session.host_files_only |= kition_kit::host::hosting().files_only;
        let gate: kition_cad_engine::StepGate = std::sync::Arc::new(command_line_gate);
        session.step_gate = Some(gate);
        Self {
            session,
            plan_running: None,
            built: RefCell::new(None),
            fonts_looked: std::cell::Cell::new(false),
            cursor: None,
            snapped: None,
            aim: None,
            hit: None,
            track: None,
            press_hit: None,
            shift: false,
            hover: None,
            backdrop: None,
            clock: 0.0,
            rest: None,
            tracking_for: None,
            press: None,
            dragging: false,
            hot_grip: None,
            marked: Vec::new(),
            hover_grip: None,
            press_grip: None,
            viewport_synced: false,
            view_request: None,
            view_serial: 0,
            reported: RefCell::new("select".into()),
            kept: std::sync::Mutex::default(),
            unproven_record_ids: std::collections::BTreeSet::new(),
            foreign: None,
            batch_entities: Default::default(),
            history: std::collections::VecDeque::new(),
            history_serial: 0,
            native: None,
            kcad: false,
            comments_unsaved: false,
            saved_threads: None,
            comment_role: kition_kit::comments::Role::Edit,
            comment_name: None,
            dynamic_entry: dynamic_input::DynamicEntry::default(),
            edit_request: None,
            edit_serial: 0,
        }
    }

    /// Opens a `.kcad` file: its content as the drawing's KDM state (same docId, same object ids) and
    /// the drawing that KDM state holds; each person's current properties take their defaults.
    fn open_native(name: &str, bytes: &[u8]) -> Result<Self, String> {
        let opened = kdm_model::file::open_file(bytes).map_err(engine_error)?;
        let mut session = Session::empty();
        session.open_with_kdm_state(&[], &opened.content).map_err(engine_error)?;
        let state = session.state_mut().map_err(engine_error)?;
        state.path = Some(name.to_owned());
        state.title = std::path::Path::new(name).file_stem().map_or_else(|| "Drawing".to_owned(), |stem| stem.to_string_lossy().into_owned());
        state.saved = state.doc.clone();
        let mut document = Self::from_session(session);
        document.native = Some(opened.base);
        Ok(document)
    }

    /// The drawing as a `.kcad` file, whatever file it was opened from (File › Save as Kition
    /// Drawing with a DXF open): its KDM state is made first when it has none yet.
    pub fn kcad_bytes(&mut self) -> Result<Vec<u8>, String> {
        self.session.version().map_err(engine_error)?;
        self.bytes_as("drawing.kcad")
    }

    /// The drawing as the bytes of a file named `target`, a `.kcad` (its KDM state's content) or a
    /// DXF; the drawing and its own file are unchanged.
    fn bytes_as(&self, target: &str) -> Result<Vec<u8>, String> {
        let state = self.session.state().map_err(engine_error)?;
        match extension(target).as_str() {
            "kcad" => {
                let kdm = state.kdm().ok_or("the drawing has no KDM state to save as .kcad yet")?;
                kdm_model::file::save_file(kdm.kdm_state(), self.native.as_ref()).map_err(engine_error)
            }
            "dxf" => kition_cad_io::write(&state.doc, target).map_err(engine_error),
            other => Err(format!("the kit cannot save .{other}; save the drawing as .kcad or .dxf")),
        }
    }

    /// The display list of the space being edited, rebuilt when the drawing changes.
    fn list(&self) -> Result<std::cell::Ref<'_, Built>, String> {
        let state = self.session.state().map_err(engine_error)?;
        let (revision, space) = (state.revision, state.edit_space());
        // The status bar's Lineweight and Transparency: the objects' lineweights and transparency
        // are drawn while they are on.
        let shown = (self.session.settings.lwdisplay, self.session.settings.transparency_display);
        // The space too: a call context changes it without a new revision.
        let fonts = kition_cad_fonts::package::epoch();
        let is_current = |built: &Built| built.revision == revision && built.space == space && built.shown == shown && built.fonts == fonts;
        let stale = !self.built.borrow().as_ref().is_some_and(is_current);
        if stale {
            let options =
                kition_cad_render::Options { tolerance: self.tolerance(), lineweights: shown.0, transparency: shown.1, ..Default::default() };
            let list = kition_cad_render::build(&state.doc, &space, &options);
            *self.built.borrow_mut() = Some(Built { revision, space, shown, fonts, list });
        }
        std::cell::Ref::filter_map(self.built.borrow(), Option::as_ref).map_err(|_| "no display list".to_owned())
    }

    /// Curve flattening tolerance in drawing units, about a quarter of a document pixel; from the
    /// stored extents, since it is needed to build the display list.
    fn tolerance(&self) -> f64 {
        let Ok(state) = self.session.state() else { return 0.01 };
        let extents =
            union(state.doc.extents(&state.edit_space()), self.session.zoom_limits().unwrap_or(Bounds2::new(Vec2::ZERO, Vec2::new(420.0, 297.0))));
        let side = extents.width().max(extents.height()).max(1e-9);
        0.25 * side / DOC_SIDE
    }

    /// The drawing's limits and extents with a margin, in drawing units.
    fn world_bounds(&self) -> Bounds2 {
        let limits = self.session.zoom_limits().unwrap_or(Bounds2::new(Vec2::ZERO, Vec2::new(420.0, 297.0)));
        let extents = self.list().map(|built| built.list.bounds).unwrap_or(limits);
        let all = union(limits, extents);
        let (mx, my) = (all.width().max(1.0) * MARGIN, all.height().max(1.0) * MARGIN);
        Bounds2::new(Vec2::new(all.min.x - mx, all.min.y - my), Vec2::new(all.max.x + mx, all.max.y + my))
    }

    fn placement(&self) -> Placement {
        let bounds = self.world_bounds();
        let k = (DOC_SIDE / bounds.width().max(bounds.height()).max(1e-9)).log2().floor().exp2();
        Placement::of(bounds, k)
    }

    /// `width × height` straight-alpha pixels of the area at document pixel (`x`, `y`) at `scale`
    /// screen pixels per document pixel: the vector display list rasterised at that scale.
    fn draw(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let place = self.placement();
        let built = self.list()?;
        let center = place.to_world(x + f64::from(width) / (2.0 * scale), y + f64::from(height) / (2.0 * scale));
        let view = cad_raster::View { center, scale: place.k * scale, width, height };
        // Hairlines are two pixels wide at 1:1, so they stay visible in the exact reductions Kition
        // shows below 1:1, and thin to one screen pixel as the view zooms in.
        let hairline = (HAIRLINE / scale).max(1.0) as f32;
        // Lineweights (when shown) in screen pixels as hairlines are: 0.25 mm is a hairline at 1:1,
        // a millimetre four of them.
        let px_per_mm = if self.session.settings.lwdisplay { hairline * LINEWEIGHT_PX_PER_MM } else { 0.0 };
        let options = RasterOptions { background: self.background(), hairline, px_per_mm, ..RasterOptions::default() };
        let pixmap = cad_raster::render(&built.list, &view, &options).ok_or("the drawing could not be drawn")?;
        // The background is opaque, so premultiplied and straight alpha are the same.
        Ok(pixmap.take())
    }

    /// What the drawing is drawn on: the editor's canvas colour, or white paper.
    fn background(&self) -> Rgb {
        self.backdrop.unwrap_or(PAPER)
    }

    /// Draws the drawing on `color` (`#rrggbb`, the editor's canvas colour) from now on, colour 7
    /// black or white against it, and leaves the grid to the editor ([`CadDocument::draw_grid`]).
    pub fn set_backdrop(&mut self, color: &str) -> Result<(), String> {
        let hex = color.trim().trim_start_matches('#');
        let channel = |at: usize| hex.get(at..at + 2).and_then(|part| u8::from_str_radix(part, 16).ok());
        match (hex.len(), channel(0), channel(2), channel(4)) {
            (6, Some(r), Some(g), Some(b)) => {
                self.backdrop = Some(Rgb(r, g, b));
                Ok(())
            }
            _ => Err(format!("{color} is not a #rrggbb colour")),
        }
    }

    /// Tells the engine how many drawing units a screen pixel covers, so pick boxes and snap
    /// apertures are the size they are on screen.
    fn sync_view(&mut self, zoom: f64) {
        if self.viewport_synced {
            return;
        }
        let zoom = if zoom.is_finite() && zoom > 0.0 { zoom } else { 1.0 };
        self.session.viewport_px = (VIEWPORT_PX, VIEWPORT_PX);
        let center = self.cursor.unwrap_or_else(|| self.world_bounds().center());
        let k = self.placement().k;
        if let Ok(state) = self.session.state_mut() {
            state.set_view_quiet(View { center, height: VIEWPORT_PX / (k * zoom) });
        }
    }

    /// Runs a typed command-line entry (`line`, `l`, a coordinate such as `10,20`, a keyword,
    /// or an empty line for Enter), as the command line does.
    ///
    /// The entry goes on the history beside the prompt it answers; the answer's `rejected` says
    /// the running command refused it and asks again (the reason is on the history).
    pub fn command_line(&mut self, text: &str) -> Result<Value, String> {
        self.echo_entry(text);
        // The entry is sent: what the dynamic input boxes held is used up.
        self.forget_dynamic_entry();
        if self.hot_grip.is_some() {
            self.grip_text(text)?;
            return Ok(json!({ "prompt": self.prompt(), "running": null, "rejected": false }));
        }
        let before = self.current_view();
        let refused = self.session.rejected_inputs;
        // What the text starts or runs passes the session's step gate (command_line_gate).
        self.session.cmdline(text).map_err(engine_error)?;
        self.record_view(before);
        Ok(json!({
            "prompt": self.session.prompt_text(),
            "running": self.session.running.as_ref().map(|running| running.id.clone()),
            "rejected": self.session.rejected_inputs != refused,
        }))
    }

    /// The display list's polylines for `object.query`, as paths in document pixels.
    fn paths(&self, list: &DisplayList, place: &Placement, color: [u8; 4], width: f32, dashed: bool) -> Vec<ToolOverlay> {
        let mut out = Vec::new();
        for prim in &list.prims {
            if !matches!(prim.kind, Kind::Polyline) {
                continue;
            }
            let (start, len) = (prim.start as usize, prim.len as usize);
            let Some(points) = list.verts.get(start..start.saturating_add(len)) else { continue };
            let mut d = String::new();
            for (index, point) in points.iter().enumerate() {
                let (x, y) = place.to_doc(*point);
                d.push_str(&format!("{}{x:.2},{y:.2}", if index == 0 { "M" } else { " L" }));
            }
            if !d.is_empty() {
                out.push(ToolOverlay::Path { d, color, width, dashed });
            }
        }
        out
    }

    fn overlays(&self) -> Vec<ToolOverlay> {
        let mut out = Vec::new();
        let place = self.placement();
        let Ok(state) = self.session.state() else { return out };
        // The selection, highlighted, with its grips.
        let selection = self.session.selection();
        if !selection.is_empty() {
            let entities: Vec<&kition_cad_doc::Entity> =
                selection.iter().filter_map(|handle| state.doc.entity(*handle)).map(|entity| &**entity).collect();
            let list = kition_cad_render::build_entities(
                &state.doc,
                entities,
                &kition_cad_render::Options { tolerance: self.tolerance(), ..Default::default() },
            );
            out.extend(self.paths(&list, &place, SELECTED, 2.0, true));
            // Grips: hot ones red, the one under the pointer warm ([`grip_edit`]).
            if self.session.running.is_none() {
                for handle in &selection {
                    for (index, grip) in self.session.grips_of(*handle).unwrap_or_default().into_iter().enumerate() {
                        let (x, y) = place.to_doc(grip);
                        out.push(ToolOverlay::Anchor { x, y, color: self.grip_color(*handle, index), filled: true, size: 7.0 });
                    }
                }
            }
        }
        // The object under the pick box (the rollover highlight), thinner than the selection; with
        // the rest of its group, which a pick takes with it.
        if let Some(hovered) = self.hovered().filter(|handle| !selection.contains(handle)) {
            let picked = self.session.with_groups(vec![hovered]);
            let entities: Vec<&kition_cad_doc::Entity> =
                picked.iter().filter_map(|handle| state.doc.entity(*handle)).map(|entity| &**entity).collect();
            let list = kition_cad_render::build_entities(
                &state.doc,
                entities,
                &kition_cad_render::Options { tolerance: self.tolerance(), ..Default::default() },
            );
            out.extend(self.paths(&list, &place, SELECTED, 1.0, true));
        }
        // What the running command would draw at the cursor, and its guide (MOVE's line from the
        // base point to the cursor) in a colour of its own: it is not drawn.
        if let Some(cursor) = self.aim.or(self.cursor) {
            let mut preview = self.session.preview(cursor);
            let guide = self.preview_guide(&preview, cursor).then(|| preview.pop()).flatten();
            let options = kition_cad_render::Options { tolerance: self.tolerance(), ..Default::default() };
            if !preview.is_empty() {
                let list = kition_cad_render::build_entities(&state.doc, preview.iter(), &options);
                out.extend(self.paths(&list, &place, ACCENT, 1.5, false));
            }
            if let Some(guide) = guide {
                let list = kition_cad_render::build_entities(&state.doc, std::iter::once(&guide), &options);
                out.extend(self.paths(&list, &place, GUIDE, 1.5, false));
            }
        }
        // The selection window being dragged: a see-through blue window left to right with a solid
        // edge, a green crossing right to left with a dashed one.
        if let (Some(window), Some(cursor)) = (self.session.pending_window.as_ref(), self.cursor) {
            let (ax, ay) = place.to_doc(window.corner);
            let (bx, by) = place.to_doc(cursor);
            let crossing = cursor.x < window.corner.x;
            let (color, fill) = if crossing { (CROSSING, CROSSING_FILL) } else { (WINDOW, WINDOW_FILL) };
            out.push(ToolOverlay::Highlight { quad: [[ax, ay], [bx, ay], [bx, by], [ax, by]], color: fill });
            let d = format!("M{ax:.2},{ay:.2} L{bx:.2},{ay:.2} L{bx:.2},{by:.2} L{ax:.2},{by:.2} Z");
            out.push(ToolOverlay::Path { d, color, width: 1.0, dashed: crossing });
        }
        // The object snap the next click will use.
        if let Some((point, name)) = self.snapped {
            let (x, y) = place.to_doc(point);
            out.push(ToolOverlay::Anchor { x, y, color: SNAP, filled: false, size: 11.0 });
            out.push(ToolOverlay::Label { x: x + 8.0, y: y - 8.0, text: name.to_owned(), color: SNAP });
        }
        out.extend(self.tracking_overlays());
        out.extend(self.grip_overlays());
        out.extend(self.cursor_overlays());
        out
    }

    /// Whether the preview's last object is only a guide: a line from the prompt's base point to
    /// the cursor after the objects the command moves, turns or scales (MOVE, COPY, ROTATE, SCALE,
    /// MIRROR, STRETCH), where the result is those objects. A line alone (LINE's rubber band) is
    /// what the command draws.
    fn preview_guide(&self, preview: &[kition_cad_doc::Entity], cursor: Vec2) -> bool {
        let [_, .., last] = preview else { return false };
        let kition_cad_doc::EntityKind::Line(line) = &last.kind else { return false };
        let base = self.session.current_prompt().and_then(|prompt| prompt.base);
        line.b.xy().near(cursor, 1e-9) && base.is_none_or(|base| line.a.xy().near(base, 1e-9))
    }

    fn respond(&self) -> ToolResponse {
        let running = self.session.running.is_some() || self.hot_grip.is_some();
        let prompt = self.prompt();
        let mut requests = Vec::new();
        let tool = self.tool();
        if *self.reported.borrow() != tool {
            requests.push(ToolRequest::SwitchTool { id: tool.clone() });
            *self.reported.borrow_mut() = tool;
        }
        if !prompt.is_empty() {
            requests.push(ToolRequest::Status { text: prompt });
        }
        ToolResponse {
            requests,
            overlays: self.overlays(),
            // What the cursor is now ([`CadDocument::cursor_state`]), which the editor draws.
            cursor: self.cursor_state().to_owned(),
            // Editing keys come here while a command runs, a window is open, or objects are
            // selected (Escape clears the selection, Delete erases it).
            busy: running || self.session.pending_window.is_some() || !self.session.selection().is_empty(),
            wants_text: false,
        }
    }

    /// Whether the running command's prompt takes free text and no point or number (TEXT's
    /// "Enter text", a name): the prompts where the command line keeps a typed space, as
    /// [`Session::cmdline`] does.
    fn free_text_prompt(&self) -> bool {
        self.hot_grip.is_none() && self.session.current_prompt().is_some_and(|p| p.accept.text && !p.accept.point && !p.accept.number)
    }

    fn feed(&mut self, input: Input) -> Result<(), String> {
        let before = self.current_view();
        self.session.input(input).map_err(engine_error)?;
        self.record_view(before);
        Ok(())
    }
}

impl KitDocument for CadDocument {
    fn batch_settler(&self) -> Option<kition_kit::BatchSettler> {
        let existing = self.batch_entities.clone();
        Some(Box::new(move |tx| {
            let root = kition_kit::kdm::ObjectId::from_string("drawing");
            let header = tx.map_entries(&root, "header").map_err(|e| e.to_string())?;
            if let Some((key, _)) = header.iter().find(|(key, _)| matches!(key.as_str(), "EXTMIN" | "EXTMAX" | "HANDSEED")) {
                return Err(format!("read-only: header.{key} is generated by the DXF writer"));
            }
            let known = existing.lock().map_err(|_| "entity inventory unavailable")?;
            for object in tx.objects_of_type("Entity") {
                if !known.contains(&object) && !tx.get(&object, "id").map_err(|e| e.to_string())?.is_null() {
                    return Err("read-only: Entity.id is allocated by the kit, including at creation".into());
                }
            }
            Ok(())
        }))
    }

    /// Opens a drawing: a `.kcad` file as the document it holds (its docId and object ids), a DXF
    /// as a new document with minted object ids (a DXF carries no Kition identity, document-data
    /// D17: a document id an older build wrote into it is not read).
    fn open(name: &str, bytes: &[u8]) -> Result<Self, String> {
        if kdm_model::file::is_file(bytes) {
            return Self::open_native(name, bytes);
        }
        let foreign = Some(bytes.to_vec());
        let doc_id = new_doc_id();
        let kition_cad_io::FileRead { mut drawing, unread, not_kept } = kition_cad_io::read_file(bytes, name).map_err(engine_error)?;
        let mut occurrences = std::collections::BTreeMap::new();
        let mut unproven = Vec::new();
        for (ty, record) in drawing.record_names() {
            let nth = occurrences.entry((ty.clone(), record.clone())).or_insert(0usize);
            if drawing.record_id(&ty, &record, *nth).is_none() {
                unproven.push((ty, record, *nth));
            }
            *nth = nth.saturating_add(1);
        }
        // A layer the objects name is created under its name: the drawing's shared state keeps no
        // object on a layer nobody defines, and would put these on layer 0.
        let file = drawing.clone();
        let repaired = if kdm_model::create_missing_layers(&mut drawing) { check::repaired_on_open(&file, &drawing) } else { Vec::new() };
        drawing.ensure_record_ids();
        let unproven_record_ids =
            unproven.into_iter().filter_map(|(ty, record, nth)| drawing.record_id(&ty, &record, nth).map(|id| format!("{ty}:{id}"))).collect();
        for space in std::iter::once(&mut drawing.model)
            .chain(drawing.layouts.iter_mut().map(|l| &mut l.entities))
            .chain(drawing.blocks.values_mut().map(|b| &mut std::sync::Arc::make_mut(b).entities))
        {
            let tables: Vec<_> = space
                .iter()
                .filter_map(|e| if let kition_cad_doc::EntityKind::Table(t) = &e.kind { Some((e.handle, t.clone())) } else { None })
                .collect();
            for (h, mut t) in tables {
                t.identify_cells().map_err(str::to_owned)?;
                space.modify(h, |e| e.kind = kition_cad_doc::EntityKind::Table(t));
            }
        }
        let mut session = Session::empty();
        let title = std::path::Path::new(name).file_stem().map_or_else(|| "Drawing".to_owned(), |stem| stem.to_string_lossy().into_owned());
        session.open_drawing(drawing, &title, Some(name.to_owned()));
        let state = session.state_mut().map_err(engine_error)?;
        state.set_identity(Some(doc_id));
        (state.repaired, state.unread, state.not_kept) = (repaired, unread, not_kept);
        let mut document = Self::from_session(session);
        document.unproven_record_ids = unproven_record_ids;
        document.foreign = foreign.zip(document.session.doc().ok().cloned());
        Ok(document)
    }

    /// A new metric drawing (A3 limits). The size is the host's page hint; drawings are measured
    /// in their own units.
    /// A new drawing. One made for a `.kcad` file has its KDM state (its document id) from the
    /// start, so the file it saves names the same document every time.
    fn create(name: &str, _width: u32, _height: u32) -> Result<Self, String> {
        let mut session = Session::empty();
        session.new_drawing(true);
        if let Ok(state) = session.state_mut() {
            state.saved = state.doc.clone();
            state.set_identity(Some(new_doc_id()));
        }
        let kcad = native_name(name);
        if kcad {
            session.version().map_err(engine_error)?;
        }
        let mut document = Self::from_session(session);
        document.kcad = kcad;
        Ok(document)
    }

    /// A `.kcad` embeds the drawing's KDM state: a copy of it under a new internal id with no
    /// history (`KitTemplates 1.0` TI1), by the container functions `file.identity` uses. A `.dxf`
    /// holds no Kition data (document data D2) and comes back as it is.
    fn fork_file(bytes: &[u8], format: &str) -> Result<Vec<u8>, String> {
        if format != "kcad" {
            return Ok(bytes.to_vec());
        }
        kition_kit::session::fork_embedded(
            bytes,
            <kdm_model::CadModel as kdm_model::kition_kit::session::KitModel>::schema(),
            kdm_model::file::embedded_kdm_state,
            kdm_model::file::replace_kdm_state,
        )
    }

    /// A drawing made from a template (`KitTemplates 1.0` TI4, TI5): the comment threads a `.kcad`
    /// template holds are left out unless `params.comments` keeps them. A `.dxf` keeps its
    /// comments in the comments part, which the SDK handles, so it stays byte for byte; neither
    /// format is a template format or keeps times, a revision or properties.
    fn instantiate_format(
        bytes: &[u8],
        format: &str,
        params: &kition_kit::template::InstantiateFormatParams,
    ) -> Result<kition_kit::template::InstantiatedFormat, kition_kit::template::TemplateError> {
        if format != "kcad" {
            return Ok(kition_kit::template::InstantiatedFormat::unchanged(bytes, format));
        }
        kition_kit::session::instantiate_embedded(
            bytes,
            format,
            params,
            <kdm_model::CadModel as kdm_model::kition_kit::session::KitModel>::schema(),
            kdm_model::file::embedded_kdm_state,
            kdm_model::file::replace_kdm_state,
        )
    }

    fn width(&self) -> u32 {
        self.placement().width.round().max(1.0) as u32
    }

    fn height(&self) -> u32 {
        self.placement().height.round().max(1.0) as u32
    }

    fn revision(&self) -> u64 {
        self.session.state().map_or(0, |state| state.revision)
    }

    fn dirty(&self) -> bool {
        self.comments_unsaved || self.session.state().is_ok_and(kition_cad_engine::DocState::is_dirty)
    }

    /// Vectors: drawn at the zoom above 1:1, so lines stay sharp; below, at 1:1 and reduced
    /// exactly.
    fn render(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let (width, height) = (width.clamp(1, MAX_RENDER_SIDE), height.clamp(1, MAX_RENDER_SIDE));
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        if scale >= 1.0 {
            let mut pixels = self.draw(x, y, scale, width, height)?;
            self.draw_grid(&mut pixels, x, y, scale, scale, width, height);
            return Ok(pixels);
        }
        let x0 = x.floor() as i32;
        let y0 = y.floor() as i32;
        let span_x = ((f64::from(width) / scale).ceil() as i32).max(1);
        let span_y = ((f64::from(height) / scale).ceil() as i32).max(1);
        self.render_area(x0, y0, x0.saturating_add(span_x), y0.saturating_add(span_y), width, height)
    }

    fn render_area(&self, x0: i32, y0: i32, x1: i32, y1: i32, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let w = u32::try_from(x1.saturating_sub(x0).max(1)).unwrap_or(1).min(MAX_RENDER_SIDE);
        let h = u32::try_from(y1.saturating_sub(y0).max(1)).unwrap_or(1).min(MAX_RENDER_SIDE);
        // The reduction is the box mean of the 1:1 pixels (the kit contract), grid included; the
        // editor, which gives its canvas colour, draws the grid itself at the size shown.
        let mut full = self.draw(f64::from(x0), f64::from(y0), 1.0, w, h)?;
        self.draw_grid(&mut full, f64::from(x0), f64::from(y0), 1.0, 1.0, w, h);
        Ok(raster::render_area(Frame { rgba: &full, width: w, height: h }, 0, 0, w as i32, h as i32, width, height))
    }

    /// Runs `command`. An agent's command (in the headless kit, or `executeAs` with an agent origin
    /// in the person's editor), and a host's step through the tools, runs in the agent's face: an
    /// offered command in its one form, any other refused naming the agent's way, and the ones passed through (undo, redo, the reads the
    /// tools make) leave the space shown, MSPACE, the views and the selection as they were, also
    /// when they fail ([`context`]). A drawing command ([`acts::takes_place`]) given `layer` or
    /// `layout` draws there and leaves the current layer and the space shown as they were, for
    /// anyone. A person's commands run as they always did.
    fn execute(&mut self, command: &str, params: Value) -> Result<Value, String> {
        if kition_kit::comments::NAVIGATION.contains(&command) && !self.is_agent() {
            let listed = self.comment_command("comment.list", &json!({}))?;
            return kition_kit::comments::navigate(command, &params, &listed).map_err(|error| error.to_string());
        }
        // Comments are beside the drawing: no place, no editor state, no undo step.
        if comments::is_comment(command) {
            if let Some(schema) = self.parameter_schemas().get(command) {
                kition_kit::schema::refuse_unknown(command, schema, &params)?;
            }
            return self.comment_command(command, &params);
        }
        // The agent's face: an offered command runs as one engine call in its one form, for anyone
        // the headless kit serves, and in the person's editor for an agent (`executeAs` with an
        // agent origin) and for a host's step through the tools; a command the catalogue does not
        // offer is refused to an agent (an allow-list) and runs as the editor's for the host.
        let listed = self.listed(command);
        if (agent_face::agent_face() || listed || self.is_agent()) && !kition_cad_engine::agent::catalog::PASSTHROUGH.contains(&command) {
            if let Some(kept) = kition_cad_engine::agent::catalog::find(command) {
                kition_kit::schema::refuse_unknown(command, &kept.schema, &params)?;
                let call = kition_cad_engine::agent::wrap(command, params);
                return self.bracketed(|doc| doc.run_command(kition_cad_engine::agent::CALL, call));
            }
            if self.is_agent() {
                return Err(agent_face::closed(command));
            }
        }
        let params = place::resolve(&self.session, command, params)?;
        let params = params::resolve(self.session.doc().map_err(engine_error)?, command, params)?;
        if self.session.host_files_only && command == "block.insert" && params.get("file").is_some() {
            return Err("command disabled: the host opens files; insert takes an existing block name".into());
        }
        if !OPEN_PARAMETERS.contains(&command)
            && let Some(schema) = self.parameter_schemas().get(command)
        {
            refuse_call(command, schema, &params)?;
        }
        if !listed && !self.is_agent() {
            return self.run_placed(command, params);
        }
        if context::moves_the_editor(command) {
            self.refuse_saved_navigation(command)?;
            let previous = self.session.pick_tolerance.replace(self.agent_tolerance());
            let result = self.run_command(command, params);
            self.session.pick_tolerance = previous;
            return result;
        }
        self.bracketed(|doc| doc.run_placed(command, params))
    }

    /// The editor's state besides the drawing (the space shown, MSPACE, the views, the
    /// selection), kept by the document and answered as `{snapshot, layout, selection}`
    /// ([`context`]).
    fn editor_state(&self) -> Value {
        self.take_editor_state()
    }

    /// Puts back what [`KitDocument::editor_state`] answered; no edit. A layout or entity the run
    /// deleted is dropped.
    fn restore_editor_state(&mut self, saved: &Value) -> Result<(), String> {
        self.put_back(saved)
    }

    fn fork_for_premises(&self) -> Result<Self, String> {
        let mut session = Session::empty();
        if let Some(kdm_state) = self.session.kdm() {
            session.open_snapshot(&kdm_state.snapshot().map_err(engine_error)?).map_err(engine_error)?;
            // The current properties are this person's own, not in the KDM state.
            session.carry_current(self.session.doc().map_err(engine_error)?).map_err(engine_error)?;
        } else {
            session.open_drawing(self.session.doc().map_err(engine_error)?.clone(), "premise", None);
        }
        session.host_files_only = self.session.host_files_only;
        session.last_used = self.session.last_used.clone();
        session.last_dim = self.session.last_dim;
        session.settings = self.session.settings.clone();
        session.clipboard = self.session.clipboard.clone();
        session.clipboard_base = self.session.clipboard_base;
        session.clipboard_source = self.session.clipboard_source.clone();
        session.last_point = self.session.last_point;
        session.last_command = self.session.last_command.clone();
        if let Some(state) = self.session.editor_state() {
            session.restore_editor_state(&state).map_err(engine_error)?;
        }
        if let (Ok(state), Ok(forked)) = (self.session.state(), session.state_mut()) {
            (forked.unread, forked.not_kept) = (state.unread.clone(), state.not_kept.clone());
        }
        let mut document = Self::from_session(session);
        document.unproven_record_ids = self.unproven_record_ids.clone();
        Ok(document)
    }

    fn unproven_identities(&self, objects: &[Value]) -> Result<Vec<Value>, String> {
        Ok(objects.iter().filter(|id| agent_face::untyped(id).as_str().is_some_and(|id| self.unproven_record_ids.contains(id))).cloned().collect())
    }

    fn carry_kdm_state_objects(&mut self, previous: &Self) -> Result<(), String> {
        self.unproven_record_ids.extend(previous.unproven_record_ids.iter().cloned());
        Ok(())
    }

    fn reconcile_reread(&mut self, fresh: &Self) -> Result<bool, String> {
        let bytes = self.as_opened().map_or_else(|| self.bytes_as("drawing.dxf"), |bytes| Ok(bytes.to_vec()))?;
        let baseline = kdm_model::decode("drawing.dxf", &bytes).map_err(engine_error)?;
        // A `.kcad` holds its comments; a DXF's are in the comments part, which the host reads.
        let threads = fresh.native.as_ref().and(fresh.session.kdm());
        self.session.reconcile_reread(&baseline, fresh.session.doc().map_err(engine_error)?, threads).map_err(engine_error)?;
        self.unproven_record_ids = fresh.unproven_record_ids.clone();
        self.native.clone_from(&fresh.native);
        // Another drawing in the file's place: this one goes on under its own id, with what that file holds besides.
        if let (Some(native), Some(id)) = (&mut self.native, self.session.doc_id()) {
            native.doc_id = id;
        }
        let file = fresh.session.state().map_err(engine_error)?;
        let state = self.session.state_mut().map_err(engine_error)?;
        (state.repaired, state.repairs_accepted) = (file.repaired.clone(), false);
        (state.unread, state.not_kept) = (file.unread.clone(), file.not_kept.clone());
        // The file as it is now, so a save for a comment alone gives back these bytes.
        self.foreign = fresh.foreign.as_ref().map(|(bytes, _)| bytes.clone()).zip(self.session.doc().ok().cloned());
        Ok(true)
    }

    /// Sets the space a call acts in (`part`: `{"layout": "<name>"}`, `Model` for model space) and
    /// the entities it acts on there (`on`: handles), as [`context`] describes; refuses what the
    /// drawing lacks and `time`. No edit.
    fn set_context(&mut self, context: &kition_kit::CallContext) -> Result<(), String> {
        self.set_call_context(context)
    }

    /// What is in the drawing: its entities (model space and layouts) and layers, `empty` with no
    /// entity.
    fn summary(&self) -> String {
        let Ok(state) = self.session.state() else { return "empty".to_owned() };
        let doc = &state.doc;
        let count = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
        // A layout's viewport shows model space: it is no content of its own.
        let drawn =
            doc.layouts.iter().flat_map(|layout| layout.entities.iter()).filter(|e| !matches!(e.kind, kition_cad_doc::EntityKind::Viewport(_)));
        match doc.model.len() + drawn.count() {
            0 => "empty".to_owned(),
            entities => format!("{}, {}", count(entities, "entity", "entities"), count(doc.layers.len(), "layer", "layers")),
        }
    }

    /// The drawing: every space and layer with its id, the current layer, and the editor's state
    /// ([`EDITOR_STATE`]).
    fn inspect(&self) -> Result<Value, String> {
        self.inspected()
    }

    fn commands(&self) -> Vec<KitCommand> {
        let mut commands = self.editor_commands();
        // The headless kit serves agents: its kept commands are listed in the agent's form. The
        // editor page lists the person's, and an agent's through `agent_commands`.
        if agent_face::agent_face() {
            agent_face::commands(&mut commands);
        }
        commands
    }

    /// The drawing as an agent reads it through the person's editor (`ai/inspect`): the agent's
    /// face, as the headless kit serves it, whatever this process serves the person.
    fn agent_inspect(&self) -> Result<Value, String> {
        self.agent_inspected()
    }

    /// The commands an agent is offered through the person's editor (`ai/commands`): the kept
    /// ones in their one form, as the headless kit lists them.
    fn agent_commands(&self) -> Vec<KitCommand> {
        let mut commands = self.editor_commands();
        agent_face::commands(&mut commands);
        commands.retain(|command| !kition_kit::comments::NAVIGATION.contains(&command.id.as_str()));
        commands
    }

    /// What is wrong with the drawing (KHP A21): see [`check`].
    fn check(&self) -> Vec<kition_kit::diagnostics::Diagnostic> {
        if agent_face::agent_face() {
            return self.agent_check();
        }
        self.session.state().map(check::check_state).unwrap_or_default()
    }

    /// What is wrong with the drawing as an agent reads it (`document/check` through the person's
    /// editor, and the headless kit's check): each diagnostic names its object by its tool id.
    fn agent_check(&self) -> Vec<kition_kit::diagnostics::Diagnostic> {
        let found = self.session.state().map(check::check_state).unwrap_or_default();
        let Ok(d) = self.session.doc() else { return found };
        found.into_iter().map(|diagnostic| agent_face::diagnostic(d, diagnostic)).collect()
    }

    /// What the guard of an agent's write asks the page (`ai/premise`) is answered in the agent's
    /// face, by the ids the headless kit answers (`entity:<handle>`, `textStyle:Standard`).
    fn as_agent<T>(&self, read: impl FnOnce(&Self) -> T) -> T {
        agent_face::as_agent(|| read(self))
    }

    fn under(&self, command: &str, params: &Value) -> Result<Option<kition_kit::Under>, String> {
        if comments::is_comment(command) {
            let under = self.comment_under(command, params);
            // The guard names an entity `entity:<handle>`: the anchors' premises by the same id.
            return Ok(match (agent_face::agent_face(), self.session.doc()) {
                (true, Ok(d)) => under.map(|u| agent_face::typed(d, u)),
                _ => under,
            });
        }
        if agent_face::agent_face() && kition_cad_engine::agent::catalog::is_kept(command) {
            return self.agent_under(command, params);
        }
        let d = self.session.doc().map_err(engine_error)?;
        let under = place::under(&self.session, command, params, &self.editor_commands())?;
        Ok(if agent_face::agent_face() { under.map(|u| agent_face::typed(d, u)) } else { under })
    }

    fn covered(&self, command: &str, params: &Value, objects: &[kition_kit::CoveredAsk]) -> Result<Option<kition_kit::CoveredAt>, String> {
        if !agent_face::agent_face() {
            return place::covered(&self.session, command, params, objects);
        }
        let d = self.session.doc().map_err(engine_error)?;
        let (command, params) = match kition_cad_engine::agent::engine_form(d, command, params) {
            Ok(step) if kition_cad_engine::agent::catalog::is_kept(command) => (step.command.to_owned(), step.params),
            Ok(_) | Err(_) if kition_cad_engine::agent::catalog::is_kept(command) => return Ok(None),
            _ => (command.to_owned(), params.clone()),
        };
        let asked: Vec<kition_kit::CoveredAsk> = objects
            .iter()
            .map(|ask| {
                let mut ask = ask.clone();
                agent_face::untyped_id(&mut ask.id);
                ask
            })
            .collect();
        let at = place::covered(&self.session, &command, &params, &asked)?;
        Ok(at.map(|at| {
            let mut at = agent_face::typed_covered(d, at);
            // Gone objects are typed as they were asked.
            for (c, ask) in at.covered.iter_mut().zip(objects) {
                let mut plain = ask.id.clone();
                agent_face::untyped_id(&mut plain);
                if c.id == plain {
                    c.id = ask.id.clone();
                }
            }
            at
        }))
    }

    fn content_at(&self, ask: &kition_kit::ContentAsk, _blobs: &dyn kition_kit::HistoricalBlobs) -> Result<Option<bool>, String> {
        if ask.premise.field != "kind.attribs" {
            return Ok(None);
        }
        let id = agent_face::untyped(&ask.premise.id);
        let Some(h) = id.as_str().and_then(kition_cad_doc::Handle::parse_hex) else { return Ok(None) };
        let Some(kition_cad_doc::EntityKind::Insert(insert)) = self.session.doc().map_err(engine_error)?.entity(h).map(|e| &e.kind) else {
            return Ok(None);
        };
        let current = serde_json::to_value(&insert.attribs).map_err(engine_error)?;
        Ok(read_fields::attribute_projection(&ask.before, &ask.premise.region)
            .zip(read_fields::attribute_projection(&current, &ask.premise.region))
            .map(|(before, current)| before != current))
    }

    fn derived(&self, ids: &[Value], names: &[String]) -> Result<Vec<kition_kit::DerivedValues>, String> {
        let d = self.session.doc().map_err(engine_error)?;
        let agent = agent_face::agent_face();
        let mut out = if agent {
            let plain: Vec<Value> = ids.iter().map(agent_face::untyped).collect();
            let mut rows = place::derived(d, &plain, names)?;
            for item in &mut rows {
                agent_face::typed_id(d, &mut item.id);
            }
            rows
        } else {
            place::derived(d, ids, names)?
        };
        // Entities outside the drawing's native view retain their model ids. Their
        // view-dependent facts are null, including after a raw batch edit.
        if let Some(kdm) = self.session.kdm() {
            let state = kdm.kdm_state();
            let declared = &state.schema().type_def("Entity").map_err(engine_error)?.derived;
            for object in state.objects_of_type("Entity") {
                if kdm.model().ids().entities.local(&object).is_some() {
                    continue;
                }
                let mut id = json!(state.tool_ids().show(&object));
                if !agent {
                    agent_face::untyped_id(&mut id);
                }
                if ids.is_empty() || ids.contains(&id) {
                    let values =
                        declared.keys().filter(|name| names.is_empty() || names.contains(name)).map(|name| (name.clone(), Value::Null)).collect();
                    out.push(kition_kit::DerivedValues { id, values });
                }
            }
        }
        Ok(out)
    }

    fn carried(&self, ids: &[Value], changes: &[Value]) -> Result<Vec<kition_kit::Carried>, String> {
        let d = self.session.doc().map_err(engine_error)?;
        if !agent_face::agent_face() {
            return Ok(place::carried(d, ids, changes));
        }
        let plain: Vec<Value> = ids.iter().map(agent_face::untyped).collect();
        let changes: Vec<Value> = changes
            .iter()
            .map(|c| {
                let mut c = c.clone();
                if let Some(id) = c.get_mut("id") {
                    agent_face::untyped_id(id);
                }
                c
            })
            .collect();
        let mut out = place::carried(d, &plain, &changes);
        for item in &mut out {
            agent_face::typed_id(d, &mut item.id);
        }
        Ok(out)
    }

    fn disabled_commands(&self) -> Vec<String> {
        let mut disabled: Vec<String> = kition_cad_engine::cmd::command_specs()
            .iter()
            .filter(|spec| (spec.enabled)(&self.session).is_err())
            .map(|spec| spec.id.to_owned())
            .collect();
        let scope = self.session.undo_scope();
        if !self.session.can_undo_in(scope) {
            disabled.push("edit.undo".into());
        }
        if !self.session.can_redo_in(scope) {
            disabled.push("edit.redo".into());
        }
        disabled
    }

    /// The drawing as a `.kcad` file (its KDM state's content) or as DXF. Over the file it was
    /// opened from it is refused while the drawing lacks some of what that file holds
    /// ([`kition_cad_engine::DocState::keeps_file`]).
    fn save(&self, name: Option<&str>) -> Result<Vec<u8>, String> {
        let target = name.unwrap_or("drawing.dxf");
        if let Some(bytes) = self.as_opened().filter(|_| extension(target) == "dxf") {
            return Ok(bytes.to_vec());
        }
        let state = self.session.state().map_err(engine_error)?;
        state.keeps_file(name.or(state.path.as_deref()).unwrap_or(target))?;
        self.bytes_as(target)
    }

    fn font_families(&self) -> Vec<kition_kit::fonts::FontUse> {
        self.fonts_named()
    }

    fn add_fonts(files: Vec<kition_kit::fonts::FontFile>) -> usize {
        fonts::add_fonts(files)
    }

    fn set_font_families(families: &[kition_kit::fonts::FontFamilyEntry]) {
        fonts::set_font_families(families);
    }

    fn package_resources(&self) -> Vec<String> {
        kition_kit::resources::paths(kition_kit::resources::FONTS, self.package_fonts_needed())
    }

    fn add_package_resource(path: &str, bytes: Vec<u8>) -> bool {
        kition_kit::resources::file_of(kition_kit::resources::FONTS, path).is_some_and(|file| kition_cad_fonts::package::add(file, bytes) > 0)
    }

    /// The drawing as PDF, SVG or PNG ([`EXPORTS`]), as `file.export` answers it with `options`.
    fn export(&self, format: &str, options: &Value) -> Result<Vec<u8>, String> {
        self.export_bytes(format, options)
    }

    fn exports() -> Vec<&'static str> {
        EXPORTS.to_vec()
    }

    /// `file.text` (KitText 1.0): the drawing's words, a part for model space and each
    /// layout (see [`document_text`]). It changes nothing.
    fn text(&self, limit: usize) -> Result<kition_kit::text::DocumentText, String> {
        Ok(document_text::document_text(self.session.doc().map_err(engine_error)?, limit))
    }

    /// A host that owns every file (kition-headless) serves the drawing: no command reaches a
    /// file by path (KHP A29, engine contract E22).
    fn hosted(&mut self, hosting: &kition_kit::host::Hosting) {
        self.session.host_files_only |= hosting.files_only;
        // Hosted agents must observe repairs before taking a basis, rather than discover
        // unrelated repairs in their next write. Standalone opens retain audit diagnostics.
        if hosting.files_only {
            if let Ok(state) = self.session.state_mut() {
                let file = state.doc.clone();
                let doc = std::sync::Arc::make_mut(&mut state.doc);
                if kdm_model::repair_drawing(doc) {
                    let repaired = check::repaired_on_open(&file, doc);
                    state.repaired.extend(repaired);
                }
                doc.ensure_record_ids();
                state.saved = state.doc.clone();
                // What a foreign file holds once repaired is what it was opened as.
                if let Some((_, opened)) = self.foreign.as_mut() {
                    *opened = (*state.doc).clone();
                }
            }
            self.session.sync_kdm();
        }
    }

    fn mark_saved(&mut self) {
        // Anything written is the drawing as it is here, the repairs of its open included; the
        // bytes it was opened from still hold the damage.
        if self.dirty()
            && self.as_opened().is_none()
            && let Ok(state) = self.session.state_mut()
        {
            if state.repairs_to_save() {
                self.foreign = None;
            }
            state.repaired.clear();
            state.repairs_accepted = false;
            state.not_kept.clear();
        }
        self.comments_unsaved = false;
        self.saved_threads = Some(self.session.threads());
        if self.dirty() {
            // The host just persisted our complete identity metadata. A clean reread
            // is marked saved too, but cannot vouch for an unproven outside rewrite.
            self.unproven_record_ids.clear();
            // The file now holds what the kit wrote, its own records included.
            if self.session.state().is_ok_and(|state| self.foreign.as_ref().is_none_or(|(_, opened)| !state.doc.same_content(opened))) {
                self.foreign = None;
            }
        }
        if let Ok(state) = self.session.state_mut() {
            state.saved = state.doc.clone();
        }
    }
}

/// Every typed id `params` names (`entity:…`, `layer:…`, …; not `layout:model`), each held for
/// existence alone.
fn named_objects_exist(params: &Value) -> kition_kit::Under {
    const PREFIXES: &[&str] = &["entity:", "layer:", "linetype:", "textStyle:", "dimStyle:", "block:", "layout:", "group:"];
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::String(t) if t != kition_cad_engine::agent::ids::MODEL && PREFIXES.iter().any(|p| t.starts_with(p)) => out.push(t.clone()),
            Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
            Value::Object(o) => o.values().for_each(|item| walk(item, out)),
            _ => {}
        }
    }
    let mut ids = Vec::new();
    walk(params, &mut ids);
    ids.sort();
    ids.dedup();
    let premises = ids.into_iter().filter_map(|id| serde_json::from_value(json!({ "id": id, "fields": [] })).ok()).collect();
    kition_kit::Under { premises, ..Default::default() }
}

impl CadDocument {
    /// What an offered command rests on (the agent's face): the premises of the engine command it
    /// comes down to ([`kition_cad_engine::agent::engine_form`]), with what the call adds, every id
    /// typed as the schema names it ([`agent_face::typed`]).
    fn agent_under(&self, command: &str, params: &Value) -> Result<Option<kition_kit::Under>, String> {
        let d = self.session.doc().map_err(engine_error)?;
        let step = match kition_cad_engine::agent::engine_form(d, command, params) {
            Ok(step) => step,
            // The call names something the drawing no longer has (another writer deleted it since
            // the agent read it), or is wrong: it rests on every object it names existing, so the
            // guard refuses it as `deleted` when another writer removed one, and else the run
            // refuses it with the reason.
            Err(_) => return Ok(Some(named_objects_exist(params))),
        };
        let mut engine = step.params.clone();
        let mut extra: Vec<kition_kit::Premise> = Vec::new();
        let premise = |id: String, fields: Option<Vec<String>>| -> Result<kition_kit::Premise, String> {
            serde_json::from_value(json!({ "id": id, "fields": fields })).map_err(|e| e.to_string())
        };
        if let Some(o) = engine.as_object_mut() {
            if let Some(name) = o.remove("$textStyle").and_then(|v| v.as_str().map(str::to_owned)) {
                extra.push(premise(kition_cad_engine::agent::ids::record(d, kition_cad_engine::agent::ids::Record::TextStyle, &name), Some(vec![]))?);
                for id in params["ids"].as_array().into_iter().flatten() {
                    extra.push(premise(id.as_str().unwrap_or_default().to_owned(), Some(vec!["kind.style".into()]))?);
                }
            }
            if let Some(from) = o.remove("$from").and_then(|v| v.as_str().map(str::to_owned)) {
                extra.push(premise(kition_cad_engine::agent::ids::record(d, kition_cad_engine::agent::ids::Record::DimStyle, &from), None)?);
            }
            o.remove("$rename");
        }
        if command == "file.properties" {
            let set = params.get("set").and_then(Value::as_object).map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
            if set.is_empty() {
                return Ok(Some(kition_kit::Under::default()));
            }
            let vars: Vec<String> = set
                .iter()
                .map(|k| match k.as_str() {
                    "linetypeScale" => "header.LTSCALE".to_owned(),
                    "dimensionScale" => "header.DIMSCALE".to_owned(),
                    "pointMode" => "header.PDMODE".to_owned(),
                    _ => "header.PDSIZE".to_owned(),
                })
                .collect();
            return Ok(Some(kition_kit::Under { premises: vec![premise("drawing".into(), Some(vars))?], ..Default::default() }));
        }
        if let (Some(space), Some(layer)) = (&step.space, &step.layer) {
            engine["layer"] = json!(layer);
            engine["layout"] = json!(context::space_name(space));
        }
        let under = place::under(&self.session, step.command, &engine, &self.editor_commands())?;
        let mut under = under.unwrap_or_default();
        if (step.command == "textStyle.open" || step.command == "dimensionStyle.open")
            && let Some(to) = params.get("name").filter(|_| params.get("id").is_some())
        {
            {
                let rename = if step.command == "textStyle.open" { "textStyle.rename" } else { "dimensionStyle.rename" };
                if let Some(more) = place::under(&self.session, rename, &json!({ "from": engine["name"], "to": to }), &self.editor_commands())? {
                    under.premises.extend(more.premises);
                    under.objects.extend(more.objects);
                }
            }
        }
        under.premises.extend(extra);
        Ok(Some(agent_face::typed(d, under)))
    }

    /// The drawing as an agent reads it: every space, layer, linetype, style, block and group with
    /// its id, as the offered commands take them; nothing of the person's editor.
    fn agent_inspected(&self) -> Result<Value, String> {
        use kition_cad_engine::agent::ids::{self, Record};
        let state = self.session.state().map_err(engine_error)?;
        let d = &state.doc;
        let mut per_layer: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for entity in d.model.iter().chain(d.layouts.iter().flat_map(|l| l.entities.iter())) {
            *per_layer.entry(entity.common.layer.to_ascii_lowercase()).or_default() += 1;
        }
        let mut layouts: Vec<&kition_cad_doc::Layout> = d.layouts.iter().collect();
        layouts.sort_by_key(|l| l.tab_order);
        let spaces: Vec<Value> = std::iter::once(json!({ "id": ids::MODEL, "name": "Model", "entities": d.model.len() }))
            .chain(layouts.iter().map(|l| {
                let viewports: Vec<String> =
                    l.entities.iter().filter(|e| matches!(e.kind, kition_cad_doc::EntityKind::Viewport(_))).map(|e| ids::entity(e.handle)).collect();
                json!({ "id": ids::record(d, Record::Layout, &l.name), "name": l.name, "entities": l.entities.len(), "viewports": viewports, "page": agent_page(&l.page) })
            }))
            .collect();
        let layers: Vec<Value> = d
            .layers
            .iter()
            .map(|l| {
                json!({
                    "id": ids::record(d, Record::Layer, &l.name),
                    "name": l.name,
                    "on": l.on,
                    "frozen": l.frozen,
                    "locked": l.locked,
                    "color": serde_json::to_value(l.color).unwrap_or(Value::Null),
                    "linetype": ids::linetype_json(d, &l.linetype),
                    "lineweight": ids::lineweight_json(l.lineweight),
                    "opacity": kition_cad_doc::opacity_of(l.transparency),
                    "plot": l.plot,
                    "description": l.description,
                    "entities": per_layer.get(&l.name.to_ascii_lowercase()).copied().unwrap_or(0),
                })
            })
            .collect();
        let named =
            |kind: Record, names: Vec<String>| -> Vec<Value> { names.iter().map(|n| json!({ "id": ids::record(d, kind, n), "name": n })).collect() };
        let blocks: Vec<Value> = d
            .blocks
            .iter()
            .filter(|(name, _)| !name.starts_with('*'))
            .map(|(name, block)| json!({ "id": ids::record(d, Record::Block, name), "name": name, "entities": block.entities.len() }))
            .collect();
        let groups: Vec<Value> = d
            .groups
            .iter()
            .map(|g| json!({ "id": ids::record(d, Record::Group, &g.name), "name": g.name, "members": g.members.iter().map(|h| ids::entity(*h)).collect::<Vec<_>>() }))
            .collect();
        let mut out = json!({
            "title": state.title,
            "layouts": spaces,
            "layers": layers,
            "linetypes": named(Record::Linetype, d.linetypes.iter().map(|r| r.name.clone()).collect()),
            "textStyles": d.text_styles.iter().map(|t| json!({
                "id": ids::record(d, Record::TextStyle, &t.name),
                "name": t.name,
                "fontFamily": t.font,
                "height": t.height,
                "widthFactor": t.width_factor,
                "oblique": t.oblique.to_degrees(),
            })).collect::<Vec<_>>(),
            "dimStyles": d.dim_styles.iter().map(|t| json!({
                "id": ids::record(d, Record::DimStyle, &t.name),
                "name": t.name,
                "textHeight": t.text_height,
                "arrowSize": t.arrow_size,
                "decimals": t.decimals,
                "scale": t.scale,
                "textStyle": ids::record(d, Record::TextStyle, &t.text_style),
            })).collect::<Vec<_>>(),
            "blocks": blocks,
            "groups": groups,
            "entities": "object.query lists the entities of a space with their members",
        });
        let links = links::report(d);
        if !links.is_empty() {
            out["links"] = Value::Array(links);
        }
        Ok(out)
    }

    /// The commands as the person's editor lists them (the engine's catalogue and the binding's own).
    fn editor_commands(&self) -> Vec<KitCommand> {
        let mut commands: Vec<kition_kit::KitCommand> = {
            let mut commands: Vec<KitCommand> = kition_cad_engine::cmd::command_specs()
                .iter()
                .map(|spec| {
                    KitCommand {
                        id: spec.id.to_owned(),
                        title: spec.label.trim_end_matches('…').to_owned(),
                        menu: (!spec.menu.is_empty()).then(|| spec.menu.iter().map(|part| (*part).to_owned()).collect()),
                        shortcut: spec.shortcut.map(str::to_owned),
                        params: Some(spec.params.to_owned()),
                        mutates: changes_document(spec),
                        enabled: (spec.enabled)(&self.session).is_ok(),
                        ..Default::default()
                    }
                    .with_kit_schema()
                })
                .collect();
            let scope = self.session.undo_scope();
            for (id, title, shortcut, enabled) in [
                ("edit.undo", "Undo", "Cmd+Z", self.session.can_undo_in(scope)),
                ("edit.redo", "Redo", "Cmd+Shift+Z", self.session.can_redo_in(scope)),
            ] {
                commands.push(
                    KitCommand {
                        id: id.into(),
                        title: title.into(),
                        menu: Some(vec!["Edit".into()]),
                        shortcut: Some(shortcut.into()),
                        mutates: true,
                        enabled,
                        // The undo scope (KitModel M12a); without it, that of who runs the command.
                        params: Some(r#"{scope?: "person"|"agent"}"#.into()),
                        ..Default::default()
                    }
                    .with_kit_schema(),
                );
            }
            commands.push(
                KitCommand {
                    id: "command.runLine".into(),
                    title: "Command line".into(),
                    params: Some("{text: string}".into()),
                    mutates: true,
                    enabled: true,
                    ..Default::default()
                }
                .with_kit_schema(),
            );
            commands.push(
                KitCommand {
                    id: "file.export".into(),
                    title: "Export...".into(),
                    menu: Some(vec!["File".into(), "Export...".into()]),
                    shortcut: Some("Cmd+Shift+E".into()),
                    params: Some(
                        r#"{format: "pdf"|"svg"|"png", path?: string, layout?: string, scale?: number, paper?: string, landscape?: boolean, fit?: boolean, plotScale?: number, lineweights?: boolean, plotStyleTable?: string}"#
                            .into(),
                    ),
                    mutates: false,
                    enabled: true,
                    // `format` is required (KitCommon CM-F2); every other parameter is optional.
                    notation_required: true,
                    ..Default::default()
                }
                .with_kit_schema(),
            );
            commands.push(
                KitCommand {
                    id: "view.zoomToActual".into(),
                    title: "Actual Size".into(),
                    menu: Some(vec!["View".into(), "Zoom".into(), "Actual Size".into()]),
                    params: Some("{}".into()),
                    mutates: false,
                    enabled: true,
                    ..Default::default()
                }
                .with_kit_schema(),
            );
            commands.push(
                KitCommand {
                    id: "view.zoom".into(),
                    title: "Zoom to Ratio".into(),
                    params: Some("{zoom: number}".into()),
                    mutates: false,
                    enabled: true,
                    ..Default::default()
                }
                .with_kit_schema(),
            );
            commands.extend(comments::commands());
            commands.extend(kition_kit::comments::navigation_commands());
            commands.push(render::command());
            commands.push(command_line::command());
            commands.push(dynamic_input::command());
            commands.push(grip_edit::command());
            commands.push(properties::command());
            commands.push(selection::command());
            commands.push(
                KitCommand {
                    id: "viewport.sync".into(),
                    title: "Synchronize viewport".into(),
                    params: Some("{x: number, y: number, zoom: number, width: number, height: number}".into()),
                    mutates: false,
                    enabled: true,
                    ..Default::default()
                }
                .with_kit_schema(),
            );
            commands
        };
        agent_text::apply(&mut commands);
        kition_kit::files::declare(&mut commands, files::FILES);
        if self.session.host_files_only {
            for c in commands.iter_mut().filter(|c| c.id == "block.insert") {
                if let Some(schema) = c.schema.as_mut().and_then(Value::as_object_mut) {
                    schema.remove("file");
                }
            }
        }
        // `file.export` writes to `path` only where the drawing reaches files by path: a host that
        // owns every file, and the browser, take the bytes it answers instead.
        if self.session.host_files_only || cfg!(target_arch = "wasm32") {
            for c in commands.iter_mut().filter(|c| c.id == "file.export") {
                if let Some(schema) = c.schema.as_mut().and_then(Value::as_object_mut) {
                    schema.remove("path");
                }
            }
        }
        for command in &mut commands {
            command.reads = acts::reads_any(&command.id);
            command.targets = acts::targets_any(&command.id);
            if acts::takes_place(&command.id)
                && let Some(Value::Object(schema)) = command.schema.as_mut()
            {
                schema.insert(
                    "layer".into(),
                    json!({ "type": "string", "description": "the layer the new objects go on, by name (default: the current layer); the drawing's current layer stays as it is" }),
                );
                schema.insert(
                    "layout".into(),
                    json!({ "type": "string", "description": "the space the new objects go in: \"Model\" or a layout's name (default: the space the call's part or the editor names); the space shown stays as it is" }),
                );
            }
        }
        params::declare(&mut commands);
        for command in &mut commands {
            place::declare(command);
            read_fields::declare(command);
        }
        commands
    }

    /// Runs `command` with the explicit `layer` and `layout` of a drawing command
    /// ([`acts::takes_place`], [`CadDocument::explicit`]), else as it is.
    fn run_placed(&mut self, command: &str, params: Value) -> Result<Value, String> {
        if acts::takes_place(command)
            && let Value::Object(mut fields) = params
        {
            let (layer, layout) = (fields.remove("layer"), fields.remove("layout"));
            let params = Value::Object(fields);
            if layer.is_none() && layout.is_none() {
                return self.run_command(command, params);
            }
            return self.explicit(layer.as_ref(), layout.as_ref(), |doc| doc.run_command(command, params));
        }
        self.run_command(command, params)
    }

    /// Runs `command` as the editor does.
    fn run_command(&mut self, command: &str, params: Value) -> Result<Value, String> {
        if command == "viewport.sync" {
            return self.sync_viewport(&params);
        }
        // What is typed in the dynamic input boxes: nothing the person holds (a hot grip) ends.
        if command == dynamic_input::SET_ENTRY {
            return self.set_dynamic_entry(&params);
        }
        // A read of the engine's catalogue: nothing the person holds (a hot grip) ends.
        if command == command_line::LIST {
            return Ok(command_line::list(&params));
        }
        // The grip menu's choice: a grip edit starts (and the person's history gets what it wrote).
        // A read for the Properties panel: nothing the person holds (a hot grip) ends.
        if command == properties::DESCRIBE {
            return self.describe_properties(&params);
        }
        if command == grip_edit::EDIT {
            return self.echoed(|doc| doc.grip_edit_command(&params));
        }
        let before = self.current_view();
        let document_uid = self.session.state().ok().map(|state| state.uid);
        let transparent = kition_cad_engine::cmd::find_command(command).is_some_and(|spec| spec.transparent);
        if command != "command.runLine" && !transparent {
            self.hot_grip = None;
            self.marked.clear();
            self.forget_aim();
        }
        let result = match command {
            // The history as the engine keeps it; a running command ends first, as UNDO ends it.
            "edit.undo" => {
                if self.session.running.is_some() {
                    self.session.cancel();
                }
                let scope = kition_kit::session::history_scope(&params, &self.session.origin()).map_err(|e| e.to_string())?;
                self.session.undo_in(scope).map(|label| json!({ "undone": label })).map_err(engine_error)
            }
            "edit.redo" => {
                if self.session.running.is_some() {
                    self.session.cancel();
                }
                let scope = kition_kit::session::history_scope(&params, &self.session.origin()).map_err(|e| e.to_string())?;
                self.session.redo_in(scope).map(|label| json!({ "redone": label })).map_err(engine_error)
            }
            // The person's entry: what it and the commands it runs write goes on the history.
            "command.runLine" => self.echoed(|doc| doc.command_line(params.get("text").and_then(Value::as_str).unwrap_or_default())),
            "file.export" => self.export_command(&params),
            "view.zoomToActual" => self.zoom_to(command, 1.0),
            "view.zoom" => match params.get("zoom").and_then(Value::as_f64) {
                Some(zoom) => self.zoom_to(command, zoom),
                None => Err(format!(
                    "view.zoom needs `zoom`, a ratio from {MIN_ZOOM} to {MAX_ZOOM} (1 is 100%), not {}",
                    params.get("zoom").unwrap_or(&Value::Null)
                )),
            },
            selection::SIMILAR => self.select_similar(),
            render::RENDER => self.render_view(&params),
            _ => self.session.execute(command, &params).map_err(engine_error),
        };
        // A successful close ends this kit document. The public SDK must not
        // save, inspect or restore editor state after this terminal result.
        if result.is_ok() && document_uid.is_some_and(|uid| !self.session.docs.iter().any(|state| state.uid == uid)) {
            return Ok(json!({"closed":true}));
        }
        if matches!(command, "edit.undo" | "edit.redo" | "command.runLine") {
            self.threads_stepped();
        }
        if command != "command.runLine" && result.is_ok() {
            self.record_view(before);
            // A drafting mode or the view changed: the pointer resolves anew where it is.
            if self.hot_grip.is_some() || self.session.running.is_some() {
                self.resolve_cursor();
            }
        }
        result
    }

    /// The drawing as [`KitDocument::inspect`] answers it: every space (`layouts`, Model first,
    /// then the layouts in tab order, each with its entity count and the part that names it),
    /// every layer, block and named view with its object-model id, the current layer, the files it
    /// links when it links any (`links`, [`links::report`]), and the editor's state
    /// ([`EDITOR_STATE`]).
    fn inspected(&self) -> Result<Value, String> {
        if agent_face::agent_face() {
            return self.agent_inspected();
        }
        let state = self.session.state().map_err(engine_error)?;
        let doc = &state.doc;
        let mut per_layer: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for entity in doc.model.iter().chain(doc.layouts.iter().flat_map(|l| l.entities.iter())) {
            *per_layer.entry(entity.common.layer.to_ascii_lowercase()).or_default() += 1;
        }
        let layers: Vec<Value> = doc
            .layers
            .iter()
            .map(|layer| {
                json!({
                    "id": format!("layer:{}", doc.record_id("layer", &layer.name, 0).unwrap_or(&layer.name)),
                    "name": layer.name,
                    "on": layer.on,
                    "frozen": layer.frozen,
                    "locked": layer.locked,
                    "entities": per_layer.get(&layer.name.to_ascii_lowercase()).copied().unwrap_or(0),
                })
            })
            .collect();
        let mut layouts: Vec<&kition_cad_doc::Layout> = doc.layouts.iter().collect();
        layouts.sort_by_key(|l| l.tab_order);
        let spaces: Vec<Value> = std::iter::once(json!({ "name": "Model", "part": { "layout": "Model" }, "entities": doc.model.len() }))
            .chain(layouts.iter().map(|l| {
                let viewports = l.entities.iter().filter(|e| matches!(e.kind, kition_cad_doc::EntityKind::Viewport(_))).count();
                json!({
                    "name": l.name,
                    "id": format!("layout:{}", doc.record_id("layout", &l.name, 0).unwrap_or(&l.name)),
                    "part": { "layout": l.name },
                    "entities": l.entities.len(),
                    "viewports": viewports,
                })
            }))
            .collect();
        let blocks: Vec<Value> = doc
            .blocks
            .iter()
            .filter(|(name, _)| !name.starts_with('*'))
            .map(|(name, block)| json!({ "id": format!("block:{}", doc.record_id("block", name, 0).unwrap_or(name)), "name": name, "entities": block.entities.len() }))
            .collect();
        let views: Vec<Value> = doc
            .views
            .iter()
            .map(|v| json!({ "id": format!("view:{}", doc.record_id("view", &v.name, 0).unwrap_or(&v.name)), "name": v.name, "center": [v.center.x, v.center.y], "width": v.width, "height": v.height }))
            .collect();
        let place = self.placement();
        let settings = &self.session.settings;
        let view = state.view();
        // The files the drawing links and whether the host lends them (KHP A42), when it links any.
        let links = links::report(doc);
        let mut inspected = json!({
            "title": state.title,
            "entities": doc.model.len(),
            "layouts": spaces,
            "layers": layers,
            "blocks": blocks,
            "views": views,
            "currentLayer": doc.header.str("CLAYER", "0"),
            // The editor's (EDITOR_STATE).
            "space": context::space_name(&state.space),
            "viewport": state.mspace.map(|h| h.hex()),
            "view": { "center": [view.center.x, view.center.y], "height": view.height },
            // The status bar's drafting modes; OSMODE's 16384 bit turns running object snaps off.
            "drafting": {
                "ortho": settings.orthomode,
                "polar": settings.polarmode,
                "osnap": settings.osmode != 0 && settings.osmode & 16384 == 0,
                "otrack": settings.otrack,
                "grid": settings.gridmode,
                "snap": settings.snapmode,
                "lwdisplay": settings.lwdisplay,
                // TRANSPARENCYDISPLAY: objects drawn with their transparency.
                "transparency": settings.transparency_display,
                // The grid the editor draws: GRIDUNIT (SNAPUNIT where it is 0) and GRIDMAJOR.
                "gridUnit": [
                    if settings.gridunit.x == 0.0 { settings.snapunit.x } else { settings.gridunit.x },
                    if settings.gridunit.y == 0.0 { settings.snapunit.y } else { settings.gridunit.y },
                ],
                "gridMajor": settings.gridmajor.max(1),
                // CURSORSIZE: the crosshair's arms, as a percentage of the canvas height.
                "cursorSize": settings.cursorsize,
                // DYNMODE: the value boxes beside the cursor (F12).
                "dynamicInput": settings.dynmode,
                // The status bar's menus: the running object snap modes (OSMODE's bits without
                // 16384, F3's off) and polar tracking's increment angle (POLARANG, in degrees).
                "osmode": settings.osmode & 0x3fff,
                "polarAngle": settings.polarang.to_degrees(),
                // The command line: the prompt taken apart and the history (command_line.rs).
                "commandLine": self.command_line_state(),
                // The last double-click's in-place edit ([`in_place`]).
                "edit": self.edit_request,
            },
            "selection": self.session.selection().len(),
            "selectedObjects": self.selected_objects(),
            "viewRequest": self.view_request,
            "prompt": self.prompt(),
            "running": self.session.running.as_ref().map(|running| running.id.clone()),
            // The canvas's drawing units per document pixel, and the document pixel of the
            // drawing's origin (where the editor's grid lines meet).
            "units": { "perPixel": 1.0 / place.k, "origin": [place.to_doc(Vec2::ZERO).0, place.to_doc(Vec2::ZERO).1] },
            // The person's (engine rule E14a).
            "canUndo": self.session.can_undo_in(kition_cad_engine::UndoScope::Person),
            "canRedo": self.session.can_redo_in(kition_cad_engine::UndoScope::Person),
        });
        if !links.is_empty() {
            inspected["links"] = Value::Array(links);
        }
        // How the drawing and its file differ, when they do: what it lacks of the file, which is not
        // saved over then, and, once there is a change to save, what of the file the save goes without.
        let differs = !state.unread.is_empty() || !state.not_kept.is_empty();
        let rewrites = differs && self.dirty() && self.as_opened().is_none();
        if rewrites && !state.unread.is_empty() {
            inspected["saveRefused"] = json!(true);
        }
        for (key, losses, told) in [("unread", &state.unread, true), ("notKept", &state.not_kept, rewrites)] {
            if told && !losses.is_empty() {
                inspected[key] = losses.iter().map(|l| json!({ "kind": l.kind, "name": l.name, "count": l.count, "text": l.text })).collect();
            }
        }
        Ok(inspected)
    }
}

kition_kit::export_kit_document!(CadDocument as "CadDocument");
kition_kit::export_kit_tools!(CadDocument as "CadDocument");
kition_kit::export_comment_members!(__kition_kit_export::WebDocument as "CadDocument");

/// The collaboration members (engine contract 2, [`collab`]) on the exported class. Shapes mirror
/// `kition-sdk`'s `session::web` (`export_kit_session!` does not apply here; see `collab`).
#[cfg(target_arch = "wasm32")]
pub mod web {
    use kition_kit::wasm_bindgen::prelude::*;
    use serde_json::json;

    use crate::__kition_kit_export::WebDocument;

    fn error(message: String) -> JsError {
        JsError::new(&message)
    }

    /// An origin in the KDM's commit form, the JSON array `[kind, principal, label]`.
    fn origin_of(origin: &str) -> Result<kition_cad_engine::Origin, JsError> {
        kition_cad_engine::Origin::decode(origin).ok_or_else(|| error(format!("origin is not [kind, principal, label]: {origin}")))
    }

    #[wasm_bindgen(js_class = "CadDocument", wasm_bindgen = kition_kit::wasm_bindgen)]
    impl WebDocument {
        /// The drawing as a `.kcad` file (File › Save as Kition Drawing).
        #[wasm_bindgen(js_name = kcadBytes)]
        pub fn kcad_bytes(&mut self) -> Result<Vec<u8>, JsError> {
            self.0.kcad_bytes().map_err(error)
        }

        #[wasm_bindgen(js_name = collaborationScene)]
        pub fn collaboration_scene(&mut self) -> Result<String, JsError> {
            self.0.collaboration_scene().map(|v| v.to_string()).map_err(error)
        }

        #[wasm_bindgen(js_name = collaborationPlan)]
        pub fn collaboration_plan(&mut self, command: &str, params: &str, agent: &str) -> Result<String, JsError> {
            self.0.collaboration_plan(command, serde_json::from_str(params)?, &serde_json::from_str(agent)?).map(|v| v.to_string()).map_err(error)
        }

        #[wasm_bindgen(js_name = collaborationPick)]
        pub fn collaboration_pick(&self, x: f64, y: f64, zoom: f64) -> String {
            self.0.collaboration_pick(x, y, zoom).to_string()
        }

        pub fn version(&mut self) -> Result<Vec<u8>, JsError> {
            self.0.version().map_err(error)
        }

        #[wasm_bindgen(js_name = exportChanges)]
        pub fn export_changes(&mut self, since: &[u8]) -> Result<Vec<u8>, JsError> {
            self.0.export_changes(since).map_err(error)
        }

        #[wasm_bindgen(js_name = importChanges)]
        pub fn import_changes(&mut self, bytes: &[u8]) -> Result<String, JsError> {
            self.0.import_changes(bytes).map(|damage| serde_json::to_string(&damage).unwrap_or_else(|_| "null".to_owned())).map_err(error)
        }

        pub fn snapshot(&mut self) -> Result<Vec<u8>, JsError> {
            self.0.snapshot().map_err(error)
        }

        pub fn undo(&mut self) -> Result<String, JsError> {
            self.0.undo().map(|(done, damage)| json!({ "done": done, "damage": damage }).to_string()).map_err(error)
        }

        pub fn redo(&mut self) -> Result<String, JsError> {
            self.0.redo().map(|(done, damage)| json!({ "done": done, "damage": damage }).to_string()).map_err(error)
        }

        #[wasm_bindgen(js_name = canUndo)]
        pub fn can_undo(&self) -> bool {
            self.0.can_undo()
        }

        #[wasm_bindgen(js_name = canRedo)]
        pub fn can_redo(&self) -> bool {
            self.0.can_redo()
        }

        /// `origin` is the KDM's commit form, the JSON array `[kind, principal, label]`; `published`
        /// says the parameters are in the form the kit's tools list (a host's step from the tools).
        #[wasm_bindgen(js_name = executeAs)]
        pub fn execute_as(&mut self, command: &str, params: &str, origin: &str, published: Option<bool>) -> Result<String, JsError> {
            let params = kition_kit::parse_params(params).map_err(error)?;
            let origin =
                kition_cad_engine::Origin::decode(origin).ok_or_else(|| error(format!("origin is not [kind, principal, label]: {origin}")))?;
            kition_kit::dispatch::in_page(origin.kind, published.unwrap_or(false), || self.0.execute_as(command, params, &origin))
                .map(|value| value.to_string())
                .map_err(error)
        }

        /// Draws the drawing on the editor's canvas colour (`#rrggbb`) from now on, and leaves the
        /// grid to the editor (`kit.json` `extras`; kit-editor's `useEngineBackdrop` calls it).
        #[wasm_bindgen(js_name = setBackdrop)]
        pub fn set_backdrop(&mut self, color: &str) -> Result<(), JsError> {
            self.0.set_backdrop(color).map_err(error)
        }

        /// Every blob the KDM state references (a drawing references none), for a peer's `addBlobs`.
        pub fn blobs(&mut self) -> Result<Vec<u8>, JsError> {
            self.0.blobs().map_err(error)
        }

        /// Takes a peer's blobs (from their `blobs()`).
        #[wasm_bindgen(js_name = addBlobs)]
        pub fn add_blobs(&mut self, bytes: &[u8]) -> Result<(), JsError> {
            self.0.add_blobs(bytes).map_err(error)
        }

        /// The blobs newly needed since `since`, encoded like `blobs()`.
        #[wasm_bindgen(js_name = blobsSince)]
        pub fn blobs_since(&mut self, since: &[u8]) -> Result<Vec<u8>, JsError> {
            self.0.blobs_since(since).map_err(error)
        }

        #[wasm_bindgen(js_name = kdmResets)]
        pub fn kdm_resets(&self) -> u32 {
            self.0.kdm_resets()
        }

        /// A draft's changes taken in as one undo step, recorded with `origin` (`[kind, principal,
        /// label]`): `{"damage", "summary", "scope"}`. A refusal fails with the KDM's message.
        #[wasm_bindgen(js_name = mergeChanges)]
        pub fn merge_changes(&mut self, changes: &[u8], origin: &str) -> Result<String, JsError> {
            let origin = origin_of(origin)?;
            self.0.merge_changes(changes, &origin).map(|answer| answer.to_string()).map_err(error)
        }

        /// What merging a draft's changes would change now, as `StateDiff` JSON; changes nothing.
        #[wasm_bindgen(js_name = compareChanges)]
        pub fn compare_changes(&self, changes: &[u8]) -> Result<String, JsError> {
            self.0.compare_changes(changes).map(|answer| answer.to_string()).map_err(error)
        }

        /// Writes the state a snapshot holds over the drawing as one change of `origin`; answers
        /// the damage JSON.
        #[wasm_bindgen(js_name = restoreState)]
        pub fn restore_state(&mut self, snapshot: &[u8], origin: &str) -> Result<String, JsError> {
            let origin = origin_of(origin)?;
            self.0.restore_state(snapshot, &origin).map(|damage| serde_json::to_string(&damage).unwrap_or_else(|_| "null".to_owned())).map_err(error)
        }

        /// An agent's reply (JSON text) with its object ids named as the tool interface names them.
        #[wasm_bindgen(js_name = modelReply)]
        pub fn model_reply(&self, value: &str) -> Result<String, JsError> {
            self.0.model_reply(value).map_err(error)
        }

        /// What changed since the version `since` (a receipt): `{"changes": StateDiff}`, or
        /// `{"changes": null, "unavailable"}` when the KDM state's log does not hold it.
        #[wasm_bindgen(js_name = changesSince)]
        pub fn changes_since(&self, since: &[u8]) -> String {
            self.0.changes_since(since).to_string()
        }

        /// `model/describe` (KitObjectModel 1.0) as JSON text; a failure's message is the error's
        /// JSON (`{"code", "index", "message"}`).
        #[wasm_bindgen(js_name = modelDescribe)]
        pub fn model_describe(&mut self) -> Result<String, JsError> {
            self.0.model_describe().map(|answer| answer.to_string()).map_err(error)
        }

        /// `model/batch`: the request and the answer as JSON text, one undo step; a failure's
        /// message is the error's JSON.
        #[wasm_bindgen(js_name = modelBatch)]
        pub fn model_batch(&mut self, request: &str) -> Result<String, JsError> {
            self.0.model_batch(request).map(|answer| answer.to_string()).map_err(error)
        }

        /// Opens a file with the KDM state a host stored for it (the Kit UI protocol's `kdm_state`
        /// capability); a KDM state that does not open is ignored and the file opens plainly.
        /// `file_unchanged` is the frame's `fileUnchanged`: the file is the one the KDM state was
        /// stored with, so the KDM state's comments stay; otherwise a `.kcad` file's comments win.
        #[wasm_bindgen(js_name = openWithKdmState)]
        pub fn open_with_kdm_state(
            name: &str,
            bytes: &[u8],
            snapshot: &[u8],
            blobs: &[u8],
            file_unchanged: Option<bool>,
        ) -> Result<WebDocument, JsError> {
            crate::CadDocument::open_with_kdm_state_keeping(name, bytes, snapshot, blobs, file_unchanged == Some(true)).map(Self).map_err(error)
        }

        /// Whether the drawing has made its KDM state yet (it makes one on the first shared edit).
        #[wasm_bindgen(getter, js_name = hasKdmState)]
        pub fn has_kdm_state(&self) -> bool {
            self.0.has_kdm_state()
        }

        /// The KDM state's own document id, for the Kit UI protocol's `kdm_state/info` message.
        /// `undefined` before the drawing has made a KDM state.
        #[wasm_bindgen(getter, js_name = docId)]
        pub fn doc_id(&self) -> Option<String> {
            self.0.doc_id()
        }
    }
}

#[cfg(test)]
mod tests;
