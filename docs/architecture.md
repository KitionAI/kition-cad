# Kition CAD architecture

How Kition CAD is built today. This describes the code on `main`, not plans; plans live in
[roadmap.md](roadmap.md).

## Workspace

Twelve library crates, the headless kit executable (`kition-cad`) and `xtask`; the layers are the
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
| L2 | `fonts` | Our single-stroke drafting font, TrueType/OpenType/`.ttc` outlines through `skrifa`, TEXT and MTEXT layout and formatting codes, per-character fallback and FONTALT |
| L2 | `render` | Display lists (polylines, triangles, points tagged with entity handles): linetypes, hatches, gradients, text, block expansion, dimension geometry, paper-space clipping; CPU rasteriser (`tiny-skia`) for PNG, plot preview and tests |
| L2 | `constraints` | Own parametric solver: damped Gauss–Newton / Levenberg–Marquardt (`lm.rs`), 12 geometric and the dimensional constraints, expressions and parameters, AutoConstrain inference |
| L3 | `io` | DXF ⇄ document mapping (`dxf_read.rs`, `dxf_write.rs`, Kition CAD xdata in `dxf_ext.rs`), PDF plotting, SVG and PNG export |
| L0 (standalone) | `dwg` | DWG through a DXF bridge: the `acadrust` crate (MPL-2.0, unmodified) converts DWG ⇄ DXF bytes; nothing else sees its types. Native only |
| L4 | `kdm-model` | Kition's KDM bridge (Apache-2.0): the drawing as a `kit.cad` replica (entities as objects with minted ids, draw order per store, named tables in maps keyed by name, table cell texts as `TableCell` objects, issued record identities as a growing map; what each person draws with stays out of it: the current layer and styles, the dimension settings but `DIMSCALE`, the command defaults, drawing aids, LAYERP and LAYUNISO snapshots and the current UCS), the diff writer, the reader, the repair after a merge, an undo or a redo, `CadSession`; below `engine`, which writes every command through it |
| L4 | `engine` | `Session`, the command registry (`cmd/*`), command-line parser and prompt machines, object snaps and polar/ortho (`snap.rs`), selection (`select.rs`), grips (`grips.rs`), associativity (`assoc.rs`), system variables, units, undo, R-tree spatial index (`spatial.rs`), the command bridge to the drawing's replica (`kdm_bridge.rs`) |
| L5 | `kition-cad-kit` | Kition's in-page editor engine (Apache-2.0): the drawing as a `KitDocument`, the command prompts as `KitTools` |
| app | `kition-cad` | The headless kit executable for Kition's agent, on kition-sdk's `kition-headless` |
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

The kit draws its own editor: `web/` is a React app on `@kition/sdk/editor` (kition-sdk's shared
kit UI library) with the Home ribbon, the drawing canvas with the engine's tools, the layers
palette, the command line and the drafting modes. A host (Kition, or `web/dev.html` for
development) shows it in an iframe and talks to it over the Kit UI protocol (`kition-kit-ui/1`,
kition-sdk's `docs/platform/reference/ui-protocol.md`). It is styled only with the host's theme
tokens and the kit editor's components; ribbon labels and command titles are English, translated
by `PHRASES` in `web/src/strings.ts` (`en-US` and `zh-CN`). Files go only through the host.

`bindings/wasm` compiles the engine to WebAssembly, and the editor runs it in a Web Worker. Tools
run in the engine (`KitTools`): pointer, key and text events in; requests, overlays and a cursor
out. A drawing tool is the command of the same name, and clicks answer its prompts. Editor chrome
is never drawn into the rendered pixels.

The contract and the Kition platform rules are kition-sdk's (`docs/platform/kits/engine.md`,
`docs/platform/reference/ui-protocol.md`), and the agent protocol is KHP's
([kitharness](https://github.com/kitharness/kitharness)); they change there, not here.
`kition-cad-kit` keeps passing `kition_kit::testing::check_contract`, and `kit.json` passes
kition-sdk's `tools/check-manifest.mjs`.

## Rendering

`render::build` turns a space into a display list once per change; the editor's engine
(`bindings/wasm`) keeps it per revision and rasterises each area the editor asks for with the CPU
rasteriser (`render::raster`, `tiny-skia`). Tessellation tolerance follows the view. The R-tree
(`spatial.rs`) is patched per changed store chunk after an edit, so picking stays near 0.001 ms
at 200k entities. PNG, PDF, SVG and plot preview reuse the same display list through the CPU rasteriser or vector writers.

## Files

DXF is the native path: `dxf` parses tags, `io::dxf_read` maps them to the document, and
`io::dxf_write` writes an R2000 (AC1015) DXF. DWG is converted to DXF in memory by `acadrust` and
read through the same path; saving DWG writes our DXF and converts it back. Kition CAD-only data
(constraints, associativity details, table flags) travels in xdata under our own application
name. Detail and gaps: [file-format-parity.md](parity/file-format-parity.md).

## Agent control

Kition's agent drives the engine through `bindings/headless`, a headless executable built on
kition-sdk's `kition-headless`, over the same `KitTools` contract as the in-page editor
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

