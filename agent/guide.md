# CAD kit

The CAD kit opens, edits and checks 2D drawings in DXF (`.dxf`). An agent draws lines, polylines,
circles, arcs, ellipses, splines, text, dimensions, hatches and tables, makes blocks and places
references of them, works with layers, linetypes, text and dimension styles, layouts and viewports,
finds and measures entities, checks the drawing and exports it to PDF, SVG or PNG.

A new drawing is a `.dxf` (`cad_create` with a `.dxf` path). Make a `.kcad`, the kit's own file, only
when the person asks for it; it is also the format of Kition One.

<!-- agent-start -->
## Start here

One rule: everything has one id and one way to write each value. An entity is `entity:<handle>`,
a layer `layer:…`, a linetype `linetype:…`, a text style `textStyle:…`, a dimension style
`dimStyle:…`, a block `block:…`, a layout `layout:…` and model space `layout:model`. A command
names what it acts on in its own `ids` (or `id`), never by a name, a number, a point or a
selection. A point is `{"x": 10, "y": 20}` (`z` left out: 0), the form every read gives; a
displacement `delta` the same, `{"x": 10, "y": 0}`. Angles are degrees counter-clockwise, colours `{"index": 1}`,
`{"rgb": "#FF8000"}`, `{"byLayer": true}` or `{"byBlock": true}`.

1. `cad_create {"path"}` for a new drawing, or `cad_inspect {"path"}` for one that exists: its
   `layouts`, `layers`, `linetypes`, `textStyles`, `dimStyles`, `blocks` with their ids.
   `object.query` lists a space's entities with their members.
2. `cad_commands {"path", "query"}` for a command's parameters; then `cad_run` with steps. Each
   create takes its `layout`, `layer` and look (left out: model space, layer 0, by layer) and
   answers `{id}`; a step's `as` names it and a later step of the same run writes `"$name"`
   (a later run writes the id it answered). A run that succeeds is saved; one that fails
   changes nothing.
3. `cad_check {"path"}`, then `cad_inspect {"path", "preview": true}` to look;
   `cad_export {"path", "to": "Plan.pdf"}` writes a new PDF, SVG or PNG.

```json
cad_create {"path": "Plan.dxf"}
cad_run {"path": "Plan.dxf", "steps": [
  {"command": "layer.add", "as": "walls", "params": {"name": "Walls", "color": {"index": 1}}},
  {"command": "polyline.add", "as": "room", "params": {"vertices": [{"x": 0, "y": 0}, {"x": 4000, "y": 0}, {"x": 4000, "y": 3000}, {"x": 0, "y": 3000}], "closed": true, "layer": "$walls"}},
  {"command": "circle.add", "params": {"center": {"x": 2000, "y": 1500}, "radius": 300}},
  {"command": "dimension.add", "params": {"type": "linear", "p1": {"x": 0, "y": 0}, "p2": {"x": 4000, "y": 0}, "at": {"x": 2000, "y": -500}}},
  {"command": "hatch.add", "params": {"boundary": ["$room"], "pattern": "ANSI31", "patternScale": 50}}
]}
cad_check {"path": "Plan.dxf"}
→ {"diagnostics": []}
```

To change entities, read them with `object.query` and write the members you change:
`object.set {"ids", "layer", "color", "start", "radius", …}`; to move or copy them,
`object.move {"ids", "delta"}`, `edit.duplicate {"ids", "delta"}`.

### When something is wrong

| You see | Do |
|---|---|
| `is the editor's, not an agent's command` (or `is a command of the person's editor`) | use the command the message names |
| `` a … is named by its id `` | write the typed id as `cad_inspect` or `object.query` reads it |
| `a point {x, y}` | write a point as `{"x": 10, "y": 20}`, never `[10, 20]` or `"10,20"` |
| `has no parameter` / `is not a member` | write only the parameters the message lists |
| `conflict` | others changed the drawing: read again and write from what you read |
<!-- /agent-start -->

## Tools

| Tool | Does |
|---|---|
| `cad_inspect` | The drawing's records with their ids and members, as their commands take them: `layouts` (`layout:model` first, then each layout with its viewports and its `page`, as `plot.pageSetup` takes it), `layers` (as `layer.set`), `linetypes`, `textStyles` (as `textStyle.set`), `dimStyles` (as `dimensionStyle.set`), `blocks`, `groups`; with `preview: true`, a picture |
| `cad_commands` | The commands an agent runs, each with its parameters |
| `cad_run` | Runs a list of command steps as one call; `object.query` and `object.measure` read |
| `cad_query` | Objects as the file stores them (see "Stored names" below); read with `cad_inspect`, `object.query` and `file.properties`, whose names are the ones the commands take |
| `cad_check` | What is wrong with the drawing, as diagnostics |
| `cad_create` | Makes a new `.dxf` drawing |
| `cad_export` | `{"path", "to"}`: writes the drawing to a new PDF, SVG or PNG file at `to` (`"to": "Plan.pdf"`; its extension is the format) |
| `cad_draft_ready`, `cad_draft_reopen` | Asks the person to review your draft, or takes it back to edit |

Every tool takes `path`, the drawing's path in the workspace. With `draft: true` your edits go to
your draft of the drawing and leave the file as it is; only the person merges or discards a draft.

## The values

| Value | Form |
|---|---|
| Ids | `entity:<handle>` for every entity, a viewport too (`entity:1A2`); `layer:…`, `linetype:…`, `textStyle:…`, `dimStyle:…`, `block:…`, `group:…`, `layout:…`; model space `layout:model`. A rename keeps the id |
| Point | `{"x": 10, "y": 20}` in drawing units, `z` left out (0) or 0; a 3D polyline's vertices `{"x", "y", "z"}`. Every read gives a point as the drawing keeps it, `{x, y, z}` (`{x, y}` where it keeps a planar one); write it back as read |
| Displacement, direction | `{"x": 10, "y": 0}`, as `delta`, an ellipse's `major` and a ray's `direction`; a reference's `scale` `{"x": 2, "y": 2}` |
| Angle | degrees, counter-clockwise from +x |
| Colour | `{"index": 1 to 255}`, `{"rgb": "#RRGGBB"}`, `{"byLayer": true}`, `{"byBlock": true}`; a layer's colour is an index or an rgb |
| Linetype | a `linetype:…` id, `{"byLayer": true}` or `{"byBlock": true}`; a layer's linetype is an id |
| Lineweight | `{"byLayer": true}`, `{"byBlock": true}`, `{"default": true}` or `{"width": 25}` (hundredths of a millimetre, 0 to 211) |
| Opacity | `{"byLayer": true}`, `{"byBlock": true}` or `{"amount": 0.5}` (0.1 to 1, 1 opaque); a layer's opacity is a number |
| Margins | `{left, top, right, bottom}` in millimetres |

## The commands

| To | Use |
|---|---|
| Draw | `line.add {start, end}`, `polyline.add {vertices, closed?, width?}`, `polyline.add3d {vertices}`, `circle.add {center, radius}`, `arc.add {center, radius, startAngle, endAngle}`, `ellipse.add {center, major, ratio, startAngle?, endAngle?}`, `spline.add {fit, closed?}`, `point.add {at}`, `ray.add` and `constructionLine.add {base, direction}`, `wipeout.add {vertices}` |
| Annotate | `text.add {at, text, height?, rotation?, align?, verticalAlign?, style?}`, `multilineText.add {at, text, …}`, `dimension.add {type, …}`, `leader.add {points, text?}`, `multileader.add {points, text?}`, `hatch.add {boundary, pattern?, patternScale?, patternAngle?}`, `table.add {at, rows, cols, …}` and `table.set {id, row, col, text}` (rows and columns from 0) |
| Change | `object.set {ids, …}` with the members the kind of each entity has (a line `start`, `end`; a text `at`, `text`, …; every kind the look and `hidden`; an attribute definition `invisible`, not drawn in references); a member its kind lacks is refused, naming what it takes; `attribute.edit {id, values}` |
| Move and copy | `object.move {ids, delta}`, `object.rotate {ids, base, angle}`, `object.scale {ids, base, factor}`, `object.mirror {ids, p1, p2, erase?}`, `edit.duplicate {ids, delta?}`, `object.array {ids, kind, …}`, `object.changeSpace {ids, layout}` |
| Modify | `object.offset {id, distance, side}`, `object.trim {id, pick, edges?, edgeMode?}` (`pick` on the part removed), `object.extend {id, pick, edges?, edgeMode?}` (`pick` near the end that grows), `object.fillet {id1, p1, id2, p2, radius, trim?}`, `object.chamfer {id1, p1, id2, p2, d1, d2?, trim?}` (`p1`, `p2` on the parts kept), `object.break {id, p1, p2?}`, `object.join {ids}`, `object.explode {ids}` |
| Delete, order, group | `edit.delete {ids}`, `arrange.bringToFront {ids}`, `arrange.sendToBack {ids}`, `arrange.group {ids, name?}`, `arrange.ungroup {ids}` |
| Records | `layer.add`, `layer.set {id, …}`, `layer.delete {id}`, `layer.merge {ids, into}`; `linetype.add {name}`; `textStyle.add/set/delete`, `dimensionStyle.add/set/delete`; `block.add {name, base, ids, keep?}`, `block.insert {block, at, scale?, rotation?, attribs?}`, `attribute.define {tag, at, invisible?, …}` |
| Sheets | `layout.add {name}`, `layout.rename {id, name}`, `layout.delete {id}`, `layout.duplicate {id, name?}`, `plot.pageSetup {layout, paper?, width?, height?, landscape?, margins?, scale?, scaleToFit?, plotStyleTable?, lineweights?}` (a paper or a width and height), `viewport.add {layout, p1, p2}`, `viewport.set {id, scale? or viewHeight?, viewCenter?, locked?, frozenLayers?}` |
| The drawing | `file.setUnits {lengthFormat?, lengthPrecision?, angleFormat?, anglePrecision?, insertUnits?}`, `file.setLimits {min, max}`, `file.properties {set?: {linetypeScale?, dimensionScale?, pointMode?, pointSize?}}`, `file.audit {fix?}`, `file.purge {kind?}` |
| Read | `object.query {layout?, kind?, layer?, window?, limit?, offset?}` (every member as `object.set` and `viewport.set` take it), `file.properties {}` (`settings`, `units`, `limits` as `set`, `file.setUnits` and `file.setLimits` take them), `object.measure {extents | distance | intersections}` (points as `{x, y}`) |
| Comments | `comment.add {anchor, body}` (an anchor `{"ids": ["entity:…"]}` on entities, or `{"page": "layout:model", "point": {"x": 20, "y": 30}}` in a space; `label` names the place), `comment.reply {id, body}` and `comment.resolve {id, resolved?}` on a thread (`thread:…`), `comment.edit {id, body}` on one of your comments (`comment:…`), `comment.list {resolved?, author?, space?}` (an anchor reads as it is written, with the space of its entities). `comment.add` answers `{id: "thread:…"}`, `comment.reply` `{id: "comment:…"}`; a comment is written as you, with your name |
| Undo | `edit.undo`, `edit.redo` (your own steps) |

`dimension.add` takes one set of members per `type`: `linear {p1, p2, at, rotation?}` (rotation 0
measures along x, 90 along y), `aligned {p1, p2, at}`, `angular {vertex, p1, p2, at}`,
`radius` and `diameter {id, at?}` (a circle's or arc's id), `arcLength {id, at}`, `ordinate
{feature, leader, axis}`; `text` shows fixed text instead of the measurement.

Constructions (a circle through three points, a tangent arc, a rectangle, a polygon) have no
command of their own for an agent: compute the geometry and use the create of the kind it makes
(`polyline.add {vertices, closed: true}` for a rectangle).

## Previews and coordinates

`cad_inspect {preview: true, target: …}` draws a space (`{"layout": "layout:…"}`; model space when
left out) fitted to its extents, a `window` (two corners `[{"x": 0, "y": 0}, {"x": 100, "y": 50}]`
in drawing units of that space, as `object.query`'s window), an entity framed with a margin
(`{"id": "entity:1A2"}`) or a named view (`{"view": "Front"}`).
The answer's `preview` gives `window` (its lower left and upper right corners, in the same form) and
`unitsPerPixel`: the pixel `px` from the left and `py` from the top is the point
`x = window[0].x + px * unitsPerPixel`, `y = window[1].y - py * unitsPerPixel`.
Measure what matters with `object.measure` rather than reading it off pixels.

## Stored names

Every read above names a member as the commands write it: read an object, write back what you read,
and it is unchanged. `cad_query` reads the drawing as the file stores it, with points in the same
form and, in the names you write, a dimension's points, an arc's and an ellipse's `startAngle` and
`endAngle`, a ray's `direction` and an attribute definition's `invisible`. What it still reads under
other names:

| The commands and the reads above | `cad_query` (stored) | Why it differs |
|---|---|---|
| the look `layer`, `color`, `linetype`, `lineweight`, `opacity`, `hidden`; a text's or dimension's `style` | in `common`; records by name, by layer `"ByLayer"` or `{"kind": "byLayer"}`; `style` by name | the file keeps a record's name where the commands take its id, and a stored name can be renamed for an agent but its value not converted |
| a line's `start`, `end`; a point's `at`; a text's, paragraph's, reference's or table's `at` | `kind.a`, `kind.b`; `kind.p`; `kind.insert` (a justified text `kind.alignPt`) | `kind.start` and `kind.end` are an arc's stored angles and `at` stands for a different stored member in each kind: these need names that hold for one kind only |
| a text's or paragraph's `text` | the object's `text`, as rich text (a paragraph's lines joined by `\P`) | the file keeps rich text, a value an agent name does not convert |
| a dimension's `textOverride` | the object's `text`, as rich text runs | the file keeps the fixed text as the object's rich text, a value an agent name does not convert |
| a hatch's `patternScale`, `patternAngle`; a polyline's `width`; an attribute definition's `height`, `rotation`, `widthFactor`, `oblique`, `align` | `kind.scale`, `kind.angle`; `kind.constWidth`; under `kind.text` | `kind.scale`, `kind.angle`, `kind.width`, `kind.height` and the others are stored members of other kinds, so these need names that hold for one kind only |
| a text's or an attribute definition's `verticalAlign` `middle` | `center` | the file keeps its own word for it |
| a polyline's `vertices` (points) and `bulges`; a 3D polyline's `vertices`; a leader's `points` | `kind.vertices[]` as `{p, bulge, startWidth, endWidth}`; `kind.points`; `kind.vertices` | an agent name stands for whole members, not for a member of each item of a list, and the 3D polyline and the leader each store the name the other reads |
| a page's margins `{left, top, right, bottom}` | `data.page.margins` `[left, bottom, right, top]` | the file keeps a list, and an agent name stands for members of objects only |
| `file.properties` settings `linetypeScale`, `dimensionScale`, `pointMode`, `pointSize` | `header.LTSCALE`, `DIMSCALE`, `PDMODE`, `PDSIZE` | the header is a map of variables, and an agent name names a field or a member of a JSON field only |

## Checks

`cad_check` lists what is wrong with the drawing. Each diagnostic has a stable `code`, a `severity`
(`error`, `warning` or `info`), a `message`, a `target` and, for some, a `fix`: a command step to
run as it is. Act on the code, not on the message. A `fix` is a suggestion: run it only when it is
what the person asked for. `file.audit {fix: true}` repairs every database finding at once.

| Code | Severity | What to do |
|---|---|---|
| `cad.missing-block`, `cad.missing-linetype`, `cad.missing-reference`, `cad.block-cycle`, `cad.duplicate-handle`, `cad.missing-layer`, `cad.missing-text-style`, `cad.missing-table-entry`, `cad.dangling-reference` | error | The drawing database is damaged: run the `fix` (`file.audit {fix: true}`) |
| `cad.invalid-geometry` | error | A zero-length line or a circle without radius: `fix` deletes it |
| `cad.missing-current` | warning | The current layer or style is gone: `file.audit {fix: true}` |
| `cad.degenerate-polyline`, `cad.degenerate-hatch` | warning | Draws nothing: delete it or draw it again with real points |
| `cad.unresolved-xref` | warning | The external reference has no file loaded; tell the person |
| `cad.far-outside` | warning | A stray entity far from the drawing; `fix` deletes it (check it is not wanted first) |
| `cad.hidden-layer` | info | Entities on an off or frozen layer; `fix` turns the layer on (only if the person wants them shown) |
| `cad.font-substituted` | info | A text style's font is not installed here |
| `cad.empty-text` | info | `fix` deletes the blank text |
| `cad.dimension-text-overridden` | info | The dimension shows fixed text; `fix` restores the measurement |
| `cad.truncated` | info | More of one code than listed: fix those and check again |
