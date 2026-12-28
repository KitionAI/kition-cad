# Kition CAD architecture

How Kition CAD is built today. This describes the code on `main`, not plans; plans live in
[roadmap.md](roadmap.md).

## Workspace

Thirteen library crates, the headless kit executable (`kition-cad`) and `xtask`; the layers are the
ones `cargo xtask layers` enforces (`tools/xtask/src/layers.rs`), and `cargo xtask stats` counts
the lines and tests of each crate: L0 `geom`, `color`, `dxf`, `dwg` → L1 `doc` → L2 `constraints`,
`fonts`, `render` → L3 `io` → L4 `kdm-model`, `engine` → L5 `kition-cad-kit`; the headless
executable `kition-cad` and `xtask` are exempt. The engine must keep building for WebAssembly
(`cargo xtask wasm`).

| Layer | Crate | What it does |
|---|---|---|
| L0 | `geom` | f64 2D/3D vectors, `Mat3`/`Mat4`, bounds, lines, arcs and bulges, circles, ellipses, (rational) B-splines with fit-point interpolation, line/arc intersections, tessellation, planar region tracing for HATCH/BOUNDARY (`region.rs`) |
| L0 (standalone) | `dxf` | Standalone DXF tag reader/writer: ASCII and binary, tag-count limits for hostile input |
| L0 | `color` | AutoCAD Color Index table, true colour, ByLayer/ByBlock |
| L1 | `doc` | The drawing database: header, symbol tables (layers, linetypes, text/dimension/table/multileader styles), blocks, model space, layouts, constraints; copy-on-write `EntityStore`; our own hatch pattern and linetype library (`library.rs`) |
| L2 | `fonts` | Our single-stroke drafting font, TrueType/OpenType/`.ttc` outlines through `skrifa`, TEXT and MTEXT layout and formatting codes, per-character fallback and FONTALT. The fonts are the kit's own (`package.rs`: files the kit brings, read once a drawing's text needs them) and those of the computer a host lends (`names.rs`: the family a style's font file is) |
| L2 | `render` | Display lists (polylines, triangles, points tagged with entity handles): linetypes, hatches, gradients, text, block expansion, dimension geometry, paper-space clipping; CPU rasteriser (`tiny-skia`) for PNG, plot preview and tests |
| L2 | `constraints` | Own parametric solver: damped Gauss–Newton / Levenberg–Marquardt (`lm.rs`), 12 geometric and the dimensional constraints, expressions and parameters, AutoConstrain inference |
| L3 | `io` | DXF ⇄ document mapping (`dxf_read.rs`, `dxf_write.rs`, Kition CAD xdata in `dxf_ext.rs`), PDF plotting, SVG and PNG export |
| L0 (standalone) | `kcad` | The `.kcad` file's format (media type, format name, error codes `not-a-drawing` and `newer-version`) for kition-base's `kition-container`, which reads and writes the entries as bytes (what `content.json` holds is `kdm-model`'s) |
| L0 (standalone) | `dwg` | DWG through a DXF bridge: the `acadrust` crate (MPL-2.0, unmodified) converts DWG ⇄ DXF bytes; nothing else sees its types. Native only |
| L4 | `kdm-model` | Kition's KDM bridge (Apache-2.0): the drawing as a `kit.cad` KDM state (entities as objects with minted ids, draw order per store, named tables in maps keyed by name, table cell texts as `TableCell` objects, issued record identities as a growing map; what each person draws with stays out of it: the current layer and styles, the dimension settings but `DIMSCALE`, the command defaults, drawing aids, LAYERP and LAYUNISO snapshots and the current UCS), the diff writer, the reader, the repair after a merge, an undo or a redo, `CadSession`; below `engine`, which writes every command through it |
| L4 | `engine` | `Session`, the command registry (`cmd/*`), command-line parser and prompt machines, object snaps and polar/ortho (`snap.rs`), selection (`select.rs`), grips (`grips.rs`), associativity (`assoc.rs`), system variables, units, undo, R-tree spatial index (`spatial.rs`), the command bridge to the drawing's KDM state (`kdm_bridge.rs`) |
| L5 | `kition-cad-kit` | Kition's in-page editor engine (Apache-2.0): the drawing as a `KitDocument`, the command prompts as `KitTools` |
| app | `kition-cad` | The headless kit executable for Kition's agent, on kition-base's `kition-headless` |
| tool | `xtask` | `ci`, `layers`, `assets`, `wasm`, `version`, `stats`, `eval` |

## Data model

- A `Drawing` is header variables, symbol tables, block definitions, model space and paper-space
  layouts. Entities carry a handle, layer, colour, linetype, lineweight, transparency and an
  `EntityKind`: Line, Point, Circle, Arc, Ellipse, LwPolyline, Polyline3d, Spline, Ray, XLine,
  Text, MText, AttDef, Insert (with attributes), Dimension (linear, aligned, angular, diameter,
  radius, ordinate, arc length), Leader, MLeader, Hatch (pattern, solid, gradient), Solid,
  Trace, Face3d, Viewport, Image, Wipeout, Table and Unknown (raw DXF tags).
- There are no 3D solids, surfaces, meshes, regions (ACIS), multilines, tolerance frames or
  underlays in the model yet ([gaps.md](gaps.md)).
- Entity collections are copy-on-write, so undo is a whole-drawing snapshot that costs little.
- Coordinates are f64 world units. 2D work happens in the WCS; there is no UCS yet.

## Commands

Every user-visible action is a `CommandSpec` (`crates/engine/engine/src/cmd/mod.rs`): an id that follows
the Kition command naming standard (`line.add`, `object.fillet`), the classic CAD name a person
types at the command line (`line`, `fillet`; `cmd/names.rs`), label, menu path, shortcut, aliases, a
JSON `run`, an `enabled` check and an optional interactive prompt machine. More than 300 engine commands are registered, many
with interactive prompts; [writing-format.md](writing-format.md) lists every one. The kit's editor (`web/`) and the headless
kit executable (`bindings/headless`) both reach the same commands through `KitTools`. JSON calls never
open dialogs: `engine.execute` runs the JSON form with defaults, and only a menu or toolbar
invocation starts the interactive prompt sequence.

## Editor

The kit draws its own editor: `web/` is a React app on `@kition/base/editor` (kition-base's shared
kit UI library) with the Home ribbon, the drawing canvas with the engine's tools, the layers
palette, the command line and the drafting modes. A host (Kition, or `web/dev.html` for
development) shows it in an iframe and talks to it over the Kit UI protocol (`kition-kit-ui/1`,
kition-base's `docs/platform/reference/ui-protocol.md`). It is styled only with the host's theme
tokens and the kit editor's components; ribbon labels and command titles are English, translated
by `PHRASES` in `web/src/strings.ts` (`en-US` and `zh-CN`). Files go only through the host.

`bindings/wasm` compiles the engine to WebAssembly, and the editor runs it in a Web Worker. Tools
run in the engine (`KitTools`): pointer, key and text events in; requests, overlays and a cursor
out. A drawing tool is the command of the same name, and clicks answer its prompts. Editor chrome
is never drawn into the rendered pixels.

The contract and the Kition platform rules are kition-base's (`docs/platform/kits/engine.md`,
`docs/platform/reference/ui-protocol.md`), and the agent protocol is KHP's
([kitharness](https://github.com/kitharness/kitharness)); they change there, not here.
`kition-cad-kit` keeps passing `kition_kit::testing::check_contract`, and `kit.json` passes
kition-base's `tools/check-manifest.mjs`.

## Co-editing

When the host offers live editing (kition-base `docs/platform/data-model.md`, live mode), the
engine takes the SDK's ordered port (`kdm_state/liveStart`, `liveExport`, `liveReceive`,
`liveAccept`, `touchedObjects`) through `CadSession::import_changes`, and the drawing model
repairs and reads the merged KDM state as for any import. Undo takes back only the person's own
steps. A drawing opened with the snapshot saved with it makes no change. The headless kit serves the
same port to a host that replays a session's changes (`model.liveStart`, `model.liveExport`,
`model.liveReceive`, `model.liveAccept`, listed in `kit.json` `headless.features`).

Leases (`web/src/liveLeases.ts`, engine side `bindings/wasm/src/live.rs`). A scope is
`{"type":"object","page":P,"id":I}` or `{"type":"page","page":P}`; `I` is a durable object id,
`P` the entity's space (`model`, a layout id or a block id) or a table field. Before the first
write of a command or tool step, the editor runs it on an isolated copy of the drawing
(`collaborationPlan`) and takes a lease on everything the step changes or deletes, so trim,
extend, fillet, array or a layer merge take every entity they touch; a refused lease leaves the
drawing, the gesture and the undo history as they were and names the holder. Every object the trial
run writes is leased (`web/src/leaseRules.ts`): the drawing's header and parametric settings as
objects on page `drawing`, and an object no scene row names by its id; only typed text, new
entities and what follows a leased object (a constraint, a table cell) take none. A step whose trial
run fails is refused and the person told, never written without its leases. A lease held since a
grip's press, a command's first step or the hatch dialog's opening is confirmed (the SDK's
`reconfirm`) before the step that writes; refused, the step writes nothing and the notice says
whether someone else holds it now or the other editors cannot be reached.

| What | Scope | Taken | Released |
| --- | --- | --- | --- |
| An entity moved, resized, restyled, edited by a command or a grip, or deleted | object, by the entity's id | at the press of a grip, the start of an editing command on the selection, or the step that changes it; while the hatch dialog edits it | at the end of the gesture or command, Escape, or when the dialog closes |
| Text typed into a label, paragraph text, dimension or attribute definition | none: characters merge | | |
| A block definition (redefined, renamed, deleted) | the block object and the block as a page | with the step | with the step |
| A group (ungroup, rename, members) | the group object, the group as a page, and each member | with the step | with the step |
| A layout | the layout object and the layout as a page | with the step | with the step |
| Draw order of a space (bring to front, send to back, moving an entity to another space) | the space as a page | with the step | with the step |
| Layers, linetypes, text, dimension and other styles | object, by the row's id (page: the table) | when the row changes | with the step |
| Adding, deleting or reordering layers or layouts | page `layers` or `layouts` | with the step | with the step |
| Header variables (units, limits, remembered command defaults) | object `header` on page `drawing` | with the step | with the step |
| Solving constraints | `constraints` | as before | as before |
| Adding entities | none | | |

A page lease conflicts with leases on its descendants: the entities of a space, layout or block,
and the members of a group. The editor asks for a page together with one object lease per
descendant, so a host that compares scopes exactly still keeps the two apart. The view, snaps,
drafting modes, the command line and the selection are personal and never leased.

Colours: `web/src/Collaboration.tsx` locates other people's selections, carets, text ranges and
held objects for the SDK's `CollaborationOverlay`; presence carries the selection, the caret in
an edited label and the view. The marks are page elements, never drawn into the rendered pixels,
so exports, thumbnails and prints are the same with and without collaborators. A remote change
does not end an active grip, and does not move focus, the caret, an IME composition
or the view; a label deleted by another closes its in-place editor with a notice and leaves the
selection.

## Comments

Comment threads are the shared `CommentThread` and `Comment` objects of the KDM state
(`kdm_model::comments`), beside the drawing: nothing in it points at a thread. A thread is on
entities of one space (by object id; `point` from the first entity's lower-left extents corner, so
it follows the entity, the upper-right corner without one) or at a point of model space or a
layout; a thread on a text made from words selected in it carries them as `quote` (it is on the
entity, never on a range of its text). `comment.list` answers where each shows now (`space`,
`at`) or `orphaned`. Comments are not part of undo: a comment write is one transaction of the
caller's principal with a `system` origin (`CadSession::write_comments`), never a step of anyone's
undo history, so Undo and Redo take back drawing changes only. A thread's commands hold `thread:<id>` with the comment permission (a new
thread takes no lease, never the drawing's leases). A comment keeps the people it mentions
(`mentions`, KitCommon CM-C13). Who may change or delete a comment is KitCommon CM-C12's one rule,
by the comment role the editor sets when the drawing opens (`setCommentRole`, kept by
`CadDocument` since the drawing's KDM state is made lazily): its author changes its text, one who
may edit deletes any comment, a commenter only their own. An agent has all seven
commands and the same rule, with the role of the person it works for (`kit.json` closes none of
them to it). A `.kcad` keeps the threads (they are in
its content; its comments part is a mirror); a DXF has none, and stays as it was: its comments part
(`comments.json`) is their home (`kit.json` `collaboration.comments.home`), and the editor brings
it into the drawing once it opened (`reconcileComments`; a drawing without a KDM state and a part
without threads makes none). A comment written alone is something to save in both formats: the save
of a DXF gives back the bytes it was opened from (`CadDocument::as_opened`), and the host writes the
part with it. The editor uses the frame's comments panel; the pins
(`web/src/CommentPins.tsx`) are page elements over the canvas, never in the drawing's pixels.

By hand (`web/tests/comments-by-hand.mjs`): New Comment comes from the panel, Cmd/Ctrl+Alt+M,
View › Comments, the drawing menu (also for a person who may only comment) and, with words of a
text selected where it is typed in place, the comment button beside the box (or Cmd/Ctrl+Alt+M
there). It goes, in this order: at the point the drawing menu opened at when nothing is selected;
on the text typed in place, carrying the words selected; on every selected entity; else the
drawing asks for a click (a crosshair and a hint; Escape cancels) and the thread goes to the point
clicked. Until a place is clicked (or entities are selected) the field says to click the drawing
and its Send is held: a thread never goes where the person did not point (`web/tests/comments.mjs`).
While the comment is written its entities are outlined, or its point marked. A press on a pin
shows its thread beside the pin, on its right, and
selects it in the panel; closing it lets the selection go. Selecting a thread in the panel switches
to its space and centres its pin, drawn stronger. A resolved thread has no pin unless it is
selected in the panel after it was resolved. After sending or Escape the keyboard is the drawing's
(`useKeyboardHome`).

## View state

The person's view (`web/src/viewState.ts`) is the space shown (`page`: `Model` or a layout's name)
and the canvas camera (`x`, `y`, `zoom`), kept by the host per person and device with
`readViewState`/`writeViewState` (`{ v: 1, page, camera }`), never in the file. It is read when the
drawing opens, after the canvas has its first view, and its camera restored when the kept space is
the one the drawing opens on (switching spaces is a change of the drawing, `layout.set`, so opening
never switches); it is written a second after the view rests, when the space changes, when the page
goes away and after each save.

## Rendering

`render::build` turns a space into a display list once per change; the editor's engine
(`bindings/wasm`) keeps it per revision and rasterises each area the editor asks for with the CPU
rasteriser (`render::raster`, `tiny-skia`). Tessellation tolerance follows the view. The R-tree
(`spatial.rs`) is patched per changed store chunk after an edit, so picking stays near 0.001 ms
at 200k entities. PNG, PDF, SVG and plot preview reuse the same display list through the CPU rasteriser or vector writers.

## Files

A new drawing is a DXF (`kit.json` `creates` lists `.dxf` first): a new drawing has its document id
from the start, so its first save already names the document (below). The `.kcad`, Kition CAD's own
file, is for an explicit choice (the second `creates` entry, File › Save as Kition Drawing…) and
for Kition One (`crates/formats/kcad`, `kdm-model`'s `file`): a
ZIP whose entries are a stored `mimetype` (`application/vnd.kition.cad+zip`), `meta.json` (the
format, the kit, the KDM and schema versions and the document id) and `content.json`, the drawing's
KDM state as KDM content: its state, with the object ids and the document id, and no history (rules
M16b, data model 7.4). Each person's current properties (`CURRENT_VARS`) are not in a KDM state, so a
`.kcad` opens with the defaults. Entries this build does not know are written back unchanged; a
`.kcad` whose `meta.json` names another document than its content, or that is cut or broken, is
refused. An unchanged drawing saves the same bytes. `file.identity` reads the document id a `.kcad`
carries and `file.fork` gives a copy a new one (`bindings/headless`, `FileIdentity::Embedded`); a
`.dxf` carries none and forks as the same bytes.

DXF is the exchange format, opened and saved in place: `dxf` parses tags, `io::dxf_read` maps them
to the document, and `io::dxf_write` writes an R2000 (AC1015) DXF. A DXF carries no Kition
identity (document-data D17): no save writes a document id into it, and the XRECORD
`KITION_CAD_DOCUMENT` an older build wrote is not read (a save drops it). Opened without the KDM
state the host stored for it, a DXF is a new document. Its object ids are not in the file: they are
minted on open. Its comments are not in the file either: their home is the document's comments part
(`comments.json`), which the host keeps with the KDM state (`kit.json`
`collaboration.comments.home` declares `.dxf`). Entities of types the kit doesn't model are
written back with the tags they were read with. With
a DXF open, File › Save as Kition Drawing… writes the drawing as a `.kcad` beside it (`kcadBytes`)
and asks the host to open that in the tab; the editor never asks to convert a DXF. DWG is converted to DXF in memory by `acadrust` and
read through the same path; saving DWG writes our DXF and converts it back. DWG is the native
build's only: Kition does not open it (`kit.json` `formats` has `.kcad` and `.dxf`, and the WebAssembly
engine has no DWG). A raster image (IMAGE) keeps its file's path, never its bytes: the KDM state and a
`.kcad` keep only a path relative to the drawing (`kdm_model::workspace_path`), which may begin with
`../`; an absolute path, often another computer's, stays only in the DXF it was read from, which a
save writes back. Whether the file is there is asked of the host, which counts from the drawing's
folder and refuses what leaves the workspace: that reads as a file that is not there. Kition CAD-only data
(constraints, associativity details, table flags) travels in xdata under our own application
name. Detail and gaps: [file-format-parity.md](parity/file-format-parity.md).

## Stored values

The JSON values of a drawing's KDM state and of a `.kcad`'s `content.json` follow kition-base's
`KitModel` M28 to M30 and KitLinks LR-S1; `inspect`, the drawing premises and the commands that
answer model values (`entity.list`'s `geometry`, `plot.styleManager`, `constraint.settings`) give
the same JSON. `crates/kdm/kdm-model/tests/stored_values.rs` scans a drawing holding every entity
kind for them.

- Member names and words are lower camelCase (`startWidth`, `"sqrtChord"`, `"center"`). Names the
  drawing gives keep their spelling: layer, linetype, style and block names (`"ByLayer"` is the
  name of a linetype or plot style), and header variable names (`LTSCALE`), which are map keys.
- A value of several shapes is an object with a `kind`: an entity's geometry
  (`{"kind":"line","a":…,"b":…}`; a dimension's own type is its `dimensionType`,
  `{"kind":"linear","rotation":0}`), a lineweight (`{"kind":"byLayer"}`, `byBlock`, `default`,
  `{"kind":"width","width":25}`), an opacity (`byLayer`, `byBlock`,
  `{"kind":"amount","amount":0.5}`), an association snap (`{"kind":"onCircle","angle":0.5}`), a
  constraint type (`{"kind":"distance","axis":"horizontal"}`) and a header variable
  (`{"kind":"real","value":2.5}`, `integer`, `string`, `point` with `{x, y, z}`). A lineweight and
  an opacity are objects in every case, the logical values too, so one member never holds a
  word in one drawing and a number in another.
- A colour is the shared `kdm.Color`: one member naming its base, `{"index":7}`,
  `{"rgb":"#FF8000"}`, `{"byLayer":true}` or `{"byBlock":true}`; commands take it and readouts
  answer it in the same form.
- A member that is not set is left out, never `null`; a text, dimension or attribute definition's
  label is the entity's `text` field, not a member of its geometry.
- A value of fixed parts other than a point is an object with named members (a viewport's layer colours `[{"layer","color"}]`, a
  layout's saved view `{"center","height"}`, a table cell's span `merged`
  `{"rowSpan","columnSpan"}`, a page's `margins` `{"left","top","right","bottom"}`, a hatch pattern
  line's `delta` `{"shift","spacing"}`, the corners of a solid, trace or 3D face
  `{"first","second","third","fourth"}`); a hatch pattern line's `origin` is a point `[x, y]`.

Units. A drawing keeps its domain's units, not points and clockwise degrees (M29):

| Value | Unit |
| --- | --- |
| Coordinates, lengths, radii, widths, text heights, offsets, elevations, thicknesses | drawing units: the drawing's own unit (`INSUNITS`, `LUNITS` say which), never converted |
| Angles (rotations, obliquing angles, arc and ellipse ends, a linear dimension's `rotation`, a hatch's `angle`, a gradient's `angle`, a linetype element's `rotation`, an `onCircle` snap's `angle`) | degrees, counter-clockwise from the x axis (x+ toward y+), y up; the engine works in radians and converts where it stores and reads |
| A hatch pattern line's `angle` (`patternLines`), the constraint settings' `angleTolerance`, angles in constraint expressions | degrees, counter-clockwise, as pattern files and the parametric commands state them |
| Lineweight (`width`, a plot style's `lineweight`) | hundredths of a millimetre, the DXF code (group 370) kept as the file writes it |
| A page setup's paper size and margins (`width`, `height`, `margins`) | millimetres |
| An opacity's `amount`, a layer's `opacity`, the constraint bars' `barOpacity` (1 opaque, 0.1 the most transparent), an image's `brightness`, `contrast` and `fade`, a plot style's `screening` | fractions, 1 being 100%; the drawing and its DXF hold whole percents (of transparency, for an opacity), so a fraction reads back rounded to one |
| Counts (the dimension style's `decimals`) | the count as DXF and the system variables give it |
| Sets of flags that DXF holds as bits: an image's `display`, a 3D face's `hiddenEdges`, the dimension style's `zeroSuppression`, `tolZeroSuppression` and `altZeroSuppression` | arrays of words (`shown`, `shownWhenNotAligned`, `clipped`, `transparent`; `first`, `second`, `third`, `fourth`; `zeroFeet`, `zeroInches`, `leadingZeros`, `trailingZeros`), in any order; the `DIM*` system variables and the DXF file give their bits |
| A hatch's island `style`, an image's `resolutionUnits`, a block's `units` | words (`normal`, `outer`, `ignore`; `none`, `centimeters`, `inches`; `unitless`, `inches`, `millimeters`, ... as `INSUNITS` lists them); the DXF file gives their codes |
| The dimension style's formats and placements (`textAbove`, `textJust`, `linearUnit`, `altUnit`, `angularUnit`, `fractionFormat`) | words (`above`, `nearFirstExtensionLine`, `architectural`, `degreesMinutesSeconds`, `diagonal`, ...); the `DIM*` system variables and the DXF file give their codes |
| A colour's `rgb` | `#RRGGBB` |

Commands take and readouts answer the stored forms: a lineweight as `{"kind": "byLayer"}` or
`{"kind": "width", "width": 25}`, an opacity as `{"kind": "amount", "amount": 0.5}`, a colour as
`{"index": 1}` or `{"rgb": "#FF8000"}`, a dimension style's settings by their field names. What a
person types at the command line (`0.25`, `ByLayer`, `DIMASZ`) is the prompts' business, not a
parameter.

Links. An image's file is its `file`, a `media` link, and an external reference's drawing a
block's `xref`, an `embed` link, both in KitLinks' stored form:
`{"kind":"media","target":{"path":"images/site.png"}}`, the path relative to the drawing as the
DXF names it (an image keeps only a relative path, above); a whole file is linked, so
there is no `view`. As a link target, a drawing understands no `view` members yet (LR-S2). The
kit reports these links in `inspect` (`links`, KHP A42: `block:<id>` and entity handles, kinds
`embed` and `media`); it does not yet list `links` in `kit.json` nor answer `linksOf()` or
`link.retarget` (KitLinks LK1, LK2), so a host's link index does not hold a drawing's links.

## Agent control

Kition's agent drives the engine through `bindings/headless`, a headless executable built on
kition-base's `kition-headless`, over the same `KitTools` contract as the in-page editor
(`bindings/wasm`). There is no separate control channel, MCP server or CLI in this
repository.

## Never crash

A crash loses someone's drawing, so not crashing comes before feature work.

- No panics in shipped code: no `unwrap()`, `expect()`, `panic!`, `unreachable!`, `todo!` or
  `unimplemented!`. Every library crate root, `kition-cad-kit` included, carries
  `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented,
  clippy::todo, clippy::unreachable)]`; the headless executable `kition-cad` does not. No `unsafe`:
  the workspace sets `unsafe_code = "forbid"`.
- Errors are `Result<T, E>` through the crate's error type and `?`. An unfinished feature returns
  an error or reports that it is not available yet; it never panics.
- Numbers from input are hostile (DXF and DWG files, command-line text, command parameters from
  agents): `get()` rather than `[i]`, checked arithmetic, no NaN casts, and input-sized
  allocations and loop counts are capped (DXF tag counts, DWG size limits, hatch segment and
  island limits).
- Recursion is bounded: nested and cyclic block references stop at `MAX_BLOCK_DEPTH`.
- The last-resort guard: `Session::execute` and every step of an interactive command (its
  factory, `begin`, input, `prompt` and `preview`; `crates/engine/engine/src/guard.rs`) run under
  `catch_unwind`; a panic that escapes restores the drawing and reports an error.
- Every crash fix lands with a regression test (for example `hostile_params_never_panic` and
  `hostile_dxf_does_not_panic`).

