# The cad file format

What Kition CAD stores. The sections outside the generated part are written by hand; see
kition-base's `docs/platform/kit-format-page.md` for what each holds, and
`docs/platform/data-architecture.md` for the layers they build on.

## The file and its entries

Kition CAD edits two kinds of file (`kit.json` `formats`):

- **`.dxf`** (media type `image/vnd.dxf`, format `cad`), the exchange format, opened and saved in
  place. A new drawing is a DXF (the first of `kit.json`'s `creates`): metric, its limits an A3
  sheet (420 × 297 millimetres). The DXF is the document; the kit writes an R2000 (AC1015) DXF
  with no Kition identity in it (document-data D17; an XRECORD `KITION_CAD_DOCUMENT` an older
  build wrote is not read, and a save drops it), so a DXF opened without the KDM state the host
  stored for it is a new document. Its comments live in the document's comments part
  (`comments.json`), their home. `KitModel` M25 to M27 do not apply to it.
- **`.kcad`** (media type `application/vnd.kition.cad+zip`, format `kcad`), the kit's Kition
  document file (`KitModel` M25 to M27), written by kition-base's `kition-container` with the
  format name `kition.cad`: the stored `mimetype`, `meta.json` and `content.json`, the drawing's
  KDM state as KDM content (its state, its object ids and its document id, no history). The kit adds
  no entry of its own and the file holds no asset bytes: an image and an external reference are
  links to other files. An entry the kit does not know is kept and written back. A drawing is
  saved as a `.kcad` only when asked (File › Save as Kition Drawing…, the second `creates` entry)
  and on Kition One. Its two error codes are `not-a-drawing` (not this format) and
  `newer-version` (too new); `damaged` is the same in every kit; a `content.json` with a
  `version`, which is a host's snapshot, is `damaged` too.

What this page describes is the drawing's **KDM state** (`kit.cad`, `crates/kdm/kdm-model`): the
`content.json` of a `.kcad`, and the form in which the kit keeps a DXF's drawing in step between
people, drafts and checkpoints. Its root, the one `Drawing` object (id `drawing`), holds the header
variables, the named tables (layers, linetypes, styles, views, coordinate systems, layer states,
groups, plot style tables), each record an object in a map keyed by its folded name, the blocks and
layouts with their entities, model space's entities (`model`), the constraints and the parametric
settings. Each person's current properties (the current layer, colour, linetype, lineweight and
dimension settings) are not in the KDM state, so a `.kcad` opens with the defaults.

## The kit's own value types

The values that are not shared types, with an example of each. Every member is lower camel case
(`KitModel` M28); a member that is not set is left out, and nothing is `null`. Names the drawing
gives (layers, linetypes, styles, blocks, `ByLayer` as a linetype's name) and header variable names
(`LTSCALE`) keep their spelling.

An entity's **geometry** (`Entity.kind`) is told apart by `kind`. A variant shown above with no
further members has the members of a definition: `text` those of `Text`, `mText` of `MText`,
`attDef` of `Attrib`, `insert` of `Insert`, `dimension` of `Dimension` and `hatch` of `Hatch`. A
text's, paragraph's, dimension's and attribute definition's label is the entity's `text` field,
not a member of its geometry:

```json
{ "kind": "line", "a": { "x": 0, "y": 0, "z": 0 }, "b": { "x": 100, "y": 50, "z": 0 } }
{ "kind": "lwPolyline", "closed": false, "constWidth": 0, "elevation": 0, "plinegen": false,
  "vertices": [{ "p": { "x": 0, "y": 0 }, "bulge": 0.5, "startWidth": 1, "endWidth": 2 }, { "p": { "x": 10, "y": 0 }, "bulge": 0, "startWidth": 2, "endWidth": 0 }] }
{ "kind": "dimension", "dimensionType": { "kind": "linear", "rotation": 90 },
  "defpt": { "x": 10, "y": 20, "z": 0 }, "textMid": { "x": 10, "y": 10, "z": 0 }, "p13": { "x": 0, "y": 0, "z": 0 },
  "p14": { "x": 0, "y": 20, "z": 0 }, "p15": { "x": 0, "y": 0, "z": 0 }, "p16": { "x": 0, "y": 0, "z": 0 },
  "style": "ISO-25", "measurement": 0, "textRotation": 0, "userTextPosition": false,
  "overrides": { "decimals": 1, "textColor": { "index": 1 } },
  "assoc": [{ "point": "p13", "id": "<entity id>", "snap": { "kind": "onCircle", "angle": 0.5 } }] }
```

A **colour** is the shared `kdm.Color`, one member naming its base; a **lineweight** and an
**opacity** are objects told apart by `kind`. All three are objects in every case, the logical
values too, so one member never holds a word in one drawing and a number in another:

```json
{ "byLayer": true }   { "byBlock": true }   { "index": 7 }   { "rgb": "#FF8000" }
{ "kind": "byLayer" }   { "kind": "byBlock" }
{ "kind": "default" }   { "kind": "width", "width": 25 }
{ "kind": "amount", "amount": 0.5 }
```

A **header variable** (`Drawing.header`) keeps its kind, since a whole number written for a real
variable would read back as an integer one. A number JSON cannot hold is its text: an integer
beyond ±2^53 in decimal, a real that is not finite as `NaN`, `inf` or `-inf`:

```json
"LTSCALE":  { "kind": "real", "value": 2.5 }
"INSUNITS": { "kind": "integer", "value": 4 }
"INSBASE":  { "kind": "point", "value": { "x": 1, "y": 2, "z": 0 } }
"CLAYER":   { "kind": "string", "value": "0" }
```

An **entity named in a value** (a dimension's associations, a group's members, a constraint's
references, the parametric settings' exceptions) is its object id; a handle that named no entity
when it was written, a file's dangling reference, is `#` and the handle (`"#2A"`). A **table**'s
grid is keyed by row and then column index, each cell's text in its `TableCell` object
(`Drawing.tableCells`, keyed `<table entity's id>:<cell id>`):

```json
"cells": { "0": { "0": { "id": 1, "merged": { "rowSpan": 1, "columnSpan": 2 } }, "1": { "id": 2 } } }
```

A **constraint** (`Constraint`) has a type told apart by `kind` and references to entity parts:

```json
"kind": { "kind": "distance", "axis": "horizontal" }
"refs": [{ "id": "<entity id>", "sub": { "kind": "whole" } }, { "id": "<entity id>", "sub": { "kind": "vertex", "index": 1 } }]
```

A **comment thread**'s anchor is the shared `kdm.CommentAnchor` in two forms: on entities (`ids`,
`page` the space they are in, `model` or the layout's object id, and an optional `point` relative
to the first entity's lower-left extents corner, so the pin follows the entity), or a point in a
space (`page` and `point`, in that space's drawing units); `label` is optional, and a thread on
entities may carry `quote`, the words of the first entity's text it is about (at most 2,000
characters):

```json
{ "ids": ["<entity id>"], "page": "model", "point": { "x": 1, "y": 2 }, "label": "Wall" }
{ "page": "model", "point": { "x": 5, "y": 5 } }
```

`Entity.constraintState` is a witness, written so that a change to a constraint or a parameter
reaches the entities it holds: the connected constraints with their entities as handle numbers,
and the parameters their expressions use (`{"expr": "40"}`, `{"constraint": 2, "expr": "100"}`,
`{"missing": true}`). An editor or an agent reads constraints from `Drawing.constraints`.

## Units

The `KitModel` M29 forms where they apply: a ratio is a fraction, 1 being 100%, and a colour as
text is `#rrggbb`. Otherwise a drawing keeps its domain's units, not points and clockwise degrees:

| Value | Unit |
| --- | --- |
| Coordinates, lengths, radii, widths, text heights, offsets, elevations, thicknesses | drawing units: the drawing's own unit (`INSUNITS`, `LUNITS` say which), never converted |
| Angles (rotations, obliquing angles, arc and ellipse ends, a linear dimension's `rotation`, a hatch's and a gradient's `angle`, a linetype element's `rotation`, an `onCircle` snap's `angle`) | degrees, counter-clockwise from the x axis (x+ toward y+), y up |
| A hatch pattern line's `angle` (`patternLines`), the constraint settings' `angleTolerance`, angles in constraint and parameter expressions | degrees, counter-clockwise, as pattern files and the parametric commands give them |
| A lineweight's `width`, a plot style's `lineweight` | hundredths of a millimetre, the DXF code (group 370) |
| A page setup's `width`, `height` and `margins` | millimetres |
| An opacity's `amount`, a layer's `opacity`, the constraint bars' `barOpacity` (1 opaque, 0.1 the most transparent), an image's `brightness`, `contrast` and `fade`, a plot style's `screening` | fractions; the drawing and its DXF hold whole percents (of transparency, for an opacity), so a fraction reads back rounded to one |
| An image's `size` and `clip` | pixels |
| Counts (a dimension style's `decimals`) | the count as DXF and the system variables give it |
| Sets of flags that DXF holds as bits: an image's `display`, a 3D face's `hiddenEdges`, a dimension style's `zeroSuppression`, `tolZeroSuppression` and `altZeroSuppression` | arrays of words (`shown`, `shownWhenNotAligned`, `clipped`, `transparent`; `first`, `second`, `third`, `fourth`; `zeroFeet`, `zeroInches`, `leadingZeros`, `trailingZeros`), in any order; the `DIM*` system variables and the DXF file give their bits |
| A hatch's island `style`, an image's `resolutionUnits`, a block's `units` | words (`normal`, `outer`, `ignore`; `none`, `centimeters`, `inches`; `unitless`, `inches`, `millimeters`, ... as `INSUNITS` lists them); the DXF file gives their codes |
| A dimension style's formats and placements (`textAbove`, `textJust`, `linearUnit`, `altUnit`, `angularUnit`, `fractionFormat`) | words (`above`, `nearFirstExtensionLine`, `architectural`, `degreesMinutesSeconds`, `diagonal`, ...); the `DIM*` system variables and the DXF file give their codes |

## Kept members

Members the kit keeps for the DXF and writes back unchanged, but for what the table says of them:

| Where | What |
| --- | --- |
| `Entity.kind` of kind `unknown` | an entity the kit does not model: its DXF type (`dxfType`) and its groups (`tags`) as read |
| a dimension's `block` | the anonymous block holding the dimension as the file drew it; regenerated, and the member dropped, when the dimension changes |
| `Drawing.header` | the drawing properties, as the file gave them: `TITLE`, `SUBJECT`, `AUTHOR`, `KEYWORDS`, `COMMENTS`, `LASTSAVEDBY`, `REVISIONNUMBER`, `HYPERLINKBASE` and the custom ones by their number (`CUSTOMPROPERTYTAG1` a name, `CUSTOMPROPERTY1` its value; a file takes `CUSTOMPROPERTY01` for number 1 too, and holds one value of a number); and the times it was made, last saved and edited for (`TDCREATE`, `TDUCREATE`, `TDUPDATE`, `TDUUPDATE`, `TDINDWG`). A save sets none of them, writes a line break in a property as a space, and leaves out a time that is 0 or less, as one that is not set is |
| a linetype element's `shape` and its `style` | a shape from a shape file, by number, which the kit does not draw |

Every other member is read: a hatch's `patternLines`, the pattern a file defined for itself, draw
it. `Entity.constraintState` is regenerated after each change, and `Entity.description` is the
entity's type and layer.

## What can be linked to

A drawing understands no `view` members yet (`KitLinks` LR-S2): a link names the whole drawing.
The objects its tools name by tool id are entities (their handle), layers (`layer:<id>`),
linetypes, text, dimension, multileader and table styles (`linetype:`, `textstyle:`, `dimstyle:`,
`mleaderstyle:`, `tablestyle:`), named views (`view:`), coordinate systems (`ucs:`), layer states
(`layerstate:`), groups (`group:`), plot style tables (`plotstyletable:`), blocks (`block:`),
layouts (`layout:`), table cells (`cell:<table handle>-<cell id>`) and constraints
(`constraint:<id>`); a record's id is its name when it was made, kept through renames.

A drawing links to two kinds of file, both `kdm.Link`s with a path relative to the drawing and no
`view`: an image's `file`, a `media` link, and an external reference's drawing, a block's `xref`,
an `embed` link.

## Round trip

**`.dxf`.** Read into the model: every entity type the kit draws (line, point, circle, arc,
ellipse, polylines, spline, ray, construction line, text, paragraph text, attribute definitions,
block references with their attributes, dimensions, leaders, multileaders, hatches, solids, traces,
3D faces, viewports, raster images, wipeouts, tables), the symbol tables, blocks, layouts with their
page setups, groups, named views, coordinate systems, layer states and header variables. Kept and
written back: entities of other types (`unknown`), the drawing properties (title, subject, author,
keywords, comments and the custom ones, in their order), a dimension's drawn block until the
dimension changes, and an image's absolute path, which stays only in the DXF (the KDM state keeps a
path inside the workspace or none). Other header variables the kit does not use are read, and are
not in the DXF it writes. Kit data that DXF has no place for travels in the kit's own xdata
(dimension associations, table flags) and in XRECORDs of the named object dictionary (the record
ids, constraints and parameters, layer states, plot style tables, the exact color new objects take,
of which `$CECOLOR` has the nearest number). What a DXF holds that the kit does not read is listed
in [file-format-parity.md](parity/file-format-parity.md). Comments are not written to a DXF: they
live in the KDM state, so in a `.kcad`.

**`.kcad`.** The KDM state's content, kept whole: a `.kcad` opened and saved unchanged gives the
same bytes.

<!-- kition-format:begin (generated by kition-base tools/format-page.mjs from the schema; edit the schema, not this text) -->

## Object types

Generated from the kit's `model/schema.json` (`kit.cad`, schema version 1). The root type is `Drawing`. A field left out of an object is empty (KitModel M5); a value's kinds are KitModel's field kinds, and a described value has the shape given here (KitModel M31).

### `Drawing`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `blocks` | map | entries `*`; entries name `Block` objects | owns, Each block definition, keyed by its name in lower case (`walls`, then `walls#2` for a second name that folds to it). |
| `constraints` | list | `Constraint` |  |
| `dimStyles` | map | entries `*`; entries name `DimStyle` objects | owns, Each dimension style, keyed by its name in lower case (`walls`, then `walls#2` for a second name that folds to it). |
| `groups` | map | entries `*`; entries name `Group` objects | owns, Each group, keyed by its name in lower case (`walls`, then `walls#2` for a second name that folds to it); an unnamed group (`*A1`) by `*` and its object id. |
| `header` | map | entries `*` | The header variables, keyed by name without the `$` (`LTSCALE`, `INSUNITS`), each with its kind. A DXF's custom drawing properties are keyed by their number: `CUSTOMPROPERTYTAG1` is the name of the first and `CUSTOMPROPERTY1` its value. The current properties each person keeps for themselves (`CLAYER`, `CECOLOR`, ...) are not here. |
| `layerStates` | map | entries `*`; entries name `LayerState` objects | owns, Each layer state, keyed by its name in lower case (`walls`, then `walls#2` for a second name that folds to it). |
| `layers` | map | entries `*`; entries name `Layer` objects | owns, Each layer, keyed by its name in lower case (`walls`, then `walls#2` for a second name that folds to it). |
| `layouts` | map | entries `*`; entries name `Layout` objects | owns, Each layout, keyed by its name in lower case (`walls`, then `walls#2` for a second name that folds to it). |
| `linetypes` | map | entries `*`; entries name `Linetype` objects | owns, Each linetype, keyed by its name in lower case (`walls`, then `walls#2` for a second name that folds to it). |
| `mleaderStyles` | map | entries `*`; entries name `MLeaderStyle` objects | owns, Each multileader style, keyed by its name in lower case (`walls`, then `walls#2` for a second name that folds to it). |
| `model` | list | `Entity` |  |
| `parametric` | json | members `parameters`, `settings` | optional, User parameters and the constraint settings. |
| `plotStyleTables` | map | entries `*`; entries name `PlotStyleTable` objects | owns, Each plot style table, keyed by its name in lower case (`walls`, then `walls#2` for a second name that folds to it). |
| `recordIdsUsed` | map | entries `*` | Every record id the drawing has issued, as `<table>:<id>` (`layer:Walls`), so a deleted or renamed record's id is never given to another. |
| `tableCells` | map | entries `*`; entries name `TableCell` objects | owns, Each table cell's text object, keyed by the table entity's object id and the cell's id in the table (`<entity>:<cell>`). |
| `tableStyles` | map | entries `*`; entries name `TableStyle` objects | owns, Each table style, keyed by its name in lower case (`walls`, then `walls#2` for a second name that folds to it). |
| `textStyles` | map | entries `*`; entries name `TextStyle` objects | owns, Each text style, keyed by its name in lower case (`walls`, then `walls#2` for a second name that folds to it). |
| `ucss` | map | entries `*`; entries name `Ucs` objects | owns, Each named coordinate system, keyed by its name in lower case (`walls`, then `walls#2` for a second name that folds to it). |
| `views` | map | entries `*`; entries name `View` objects | owns, Each named view, keyed by its name in lower case (`walls`, then `walls#2` for a second name that folds to it). |

`Drawing.blocks` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `Block` object's id. |

`Drawing.dimStyles` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `DimStyle` object's id. |

`Drawing.groups` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `Group` object's id. |

`Drawing.header` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | [`HeaderValue`](#headervalue) |  | required |  |

`Drawing.layerStates` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `LayerState` object's id. |

`Drawing.layers` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `Layer` object's id. |

`Drawing.layouts` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `Layout` object's id. |

`Drawing.linetypes` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `Linetype` object's id. |

`Drawing.mleaderStyles` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `MLeaderStyle` object's id. |

`Drawing.parametric` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `parameters` | array of object: `name`, `expr`, `description` |  | required |  |
| `settings` | object: `infer`, `distanceTolerance`, `angleTolerance`, `autoTypes`, `barsVisible`, `barExceptions`, `dimsVisible`, `dimExceptions` and 1 more |  | required |  |

`Drawing.parametric.parameters[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `expr` | string |  | required | The expression; lengths in drawing units, angles in degrees. |
| `description` | string |  | required |  |

`Drawing.parametric.settings` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `infer` | boolean |  | required | Infers constraints while drawing. |
| `distanceTolerance` | number |  | required | Auto-constrain's distance tolerance, in drawing units. |
| `angleTolerance` | number | degrees | required | Auto-constrain's angle tolerance. |
| `autoTypes` | array of one of `coincident`, `collinear`, `concentric`, `fix`, `parallel`, `perpendicular`, `horizontal`, `vertical`, `tangent`, `smooth`, `symmetric`, `equal` and 6 more |  | required | The constraint types auto-constrain applies. |
| `barsVisible` | boolean |  | required | Constraint bars are shown for every object. |
| `barExceptions` | array of [`EntityRef`](#entityref) |  | required | Objects whose bars are hidden (when `barsVisible`) or shown (otherwise). |
| `dimsVisible` | boolean |  | required | Dynamic dimensional constraints are shown. |
| `dimExceptions` | array of [`EntityRef`](#entityref) |  | required |  |
| `barOpacity` | number (≥ 0.1, ≤ 1) | fraction | required | The constraint bars' opacity, 1 opaque; the drawing holds whole percents of transparency. |

`Drawing.plotStyleTables` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `PlotStyleTable` object's id. |

`Drawing.recordIdsUsed` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | `true` |  | required |  |

`Drawing.tableCells` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `TableCell` object's id. |

`Drawing.tableStyles` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `TableStyle` object's id. |

`Drawing.textStyles` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `TextStyle` object's id. |

`Drawing.ucss` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `Ucs` object's id. |

`Drawing.views` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `View` object's id. |

### `Block`

tool id `block:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `data` | json | [`BlockRecord`](#blockrecord) | The block's settings; its entities are `entities`. |
| `entities` | list | `Entity` |  |
| `id` | string |  | optional, read-only |
| `name` | string |  | optional, read-only |

### `Comment`

tool id `comment:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `author` | string |  |  |
| `body` | text | plain text |  |
| `created` | string |  | optional, When it was written, ISO 8601 UTC; left out when the time is not known. |
| `mentions` | json | [`kdm.CommentMentions`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentmentions) | optional |
| `name` | string |  | optional |

### `CommentThread`

tool id `thread:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `anchor` | json | [`kdm.CommentAnchor`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentanchor) |  |
| `comments` | list | `Comment` |  |
| `resolved` | boolean |  | optional |

### `Constraint`

tool id `constraint:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `expr` | string |  | optional |
| `id` | integer |  | optional, read-only |
| `kind` | json | [`ConstraintType`](#constrainttype) |  |
| `name` | string |  | optional |
| `refs` | json | array of object: `id`, `sub` | The entity parts the constraint holds together. |

`Constraint.refs[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | [`EntityRef`](#entityref) |  | required |  |
| `sub` | [`Sub`](#sub) |  | required |  |

### `DimStyle`

tool id `dimStyle:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `data` | json | [`DimStyleRecord`](#dimstylerecord) | The dimension style's settings. |
| `id` | string |  | optional, read-only |
| `name` | string |  | read-only |
| `order` | number |  |  |

### `Entity`

tool id `entity:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `common` | json | [`Common`](#common); members `ltscale` |  |
| `constraintState` | json | members `constraints`, `providers` | optional, read-only, What the constraint solver reads of this entity: the constraints connected to it and the parameters their expressions use; written so that a change to them reaches the entity. |
| `description` | string |  | optional, read-only |
| `id` | string |  | optional, read-only, The entity's id: its handle in the drawing, in hexadecimal (`2A`). |
| `kind` | json | object tagged by `kind`: `line`, `point`, `circle`, `arc`, `ellipse`, `lwPolyline`, `polyline3d`, `spline`, `ray`, `xLine`, `text`, `mText` and 14 more | The entity's geometry, told apart by `kind`; lengths in drawing units, angles in degrees, positive from x+ toward y+. |
| `removedText` | map | entries `*` | "Deleted character offsets in an inline label", The characters deleted from a label an older drawing keeps in `kind`, keyed by their place in it (`"3"`). |
| `text` | text | rich text (marks below) |  |

`Entity.common` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `ltscale` | number (≥ 0) |  | required |  |

`Entity.constraintState` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `constraints` | array of [`ConstraintRecord`](#constraintrecord) |  | required |  |
| `providers` | object of object: `constraint`, `expr`, `missing` |  | required | The parameters the expressions use, by name: a dimensional constraint's, a user parameter's, or missing. |

`Entity.constraintState.providers` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | object: `constraint`, `expr`, `missing` |  | required |  |

`Entity.kind` variants:

Told apart by `kind`:
- `line`: `a`: [`Point3`](#point3); `b`: [`Point3`](#point3)
- `point`: `p`: [`Point3`](#point3); `angle`: number
- `circle`: `center`: [`Point3`](#point3); `radius`: number
- `arc`: `center`: [`Point3`](#point3); `radius`: number; `start`: number; `end`: number
- `ellipse`: `center`: [`Point3`](#point3); `major`: [`Point3`](#point3); `ratio`: number; `start`: number; `end`: number
- `lwPolyline`: `vertices`: array of [`PolyVertex`](#polyvertex); `closed`: boolean; `constWidth`: number; `elevation`: number; `plinegen`: boolean
- `polyline3d`: `points`: array of [`Point3`](#point3); `closed`: boolean
- `spline`: `degree`: integer (≥ 0); `knots`: array of number; `control`: array of [`Point2`](#point2); `weights`: array of number; `fit`: array of [`Point2`](#point2); `closed`: boolean; `fitOpts`: object: `knots`, `startTangent`, `endTangent`, `tolerance`
- `ray`: `base`: [`Point3`](#point3); `dir`: [`Point3`](#point3)
- `xLine`: `base`: [`Point3`](#point3); `dir`: [`Point3`](#point3)
- `text`: [`Text`](#text)
- `mText`: [`MText`](#mtext)
- `attDef`: [`Attrib`](#attrib)
- `insert`: [`Insert`](#insert)
- `dimension`: [`Dimension`](#dimension)
- `leader`: `vertices`: array of [`Point3`](#point3); `arrow`: boolean; `spline`: boolean; `style`: string
- `mLeader`: `leaders`: array of array of [`Point3`](#point3); `landing`: [`Point3`](#point3); `dogleg`: number; `text`: [`MText`](#mtext) (optional); `style`: string; `arrowSize`: number; `spline`: boolean; `block`: [`Insert`](#insert) (optional)
- `hatch`: [`Hatch`](#hatch)
- `solid`: `corners`: object: `first`, `second`, `third`, `fourth`
- `trace`: `corners`: object: `first`, `second`, `third`, `fourth`
- `face3d`: `corners`: object: `first`, `second`, `third`, `fourth`; `hiddenEdges`: array of one of `first`, `second`, `third`, `fourth`
- `viewport`: `center`: [`Point3`](#point3); `width`: number; `height`: number; `viewCenter`: [`Point2`](#point2); `viewHeight`: number; `number`: integer (≥ 0); `locked`: boolean; `frozenLayers`: array of string; `layerColors`: array of object: `layer`, `color` (optional)
- `image`: `insert`: [`Point3`](#point3); `u`: [`Point3`](#point3); `v`: [`Point3`](#point3); `size`: [`Point2`](#point2); `file`: [`kdm.Link`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmlink) (optional); `name`: string (optional); `clip`: array of [`Point2`](#point2) (optional); `clipping`: boolean; `display`: array of one of `shown`, `shownWhenNotAligned`, `clipped`, `transparent`; `brightness`: number (≥ 0, ≤ 1); `contrast`: number (≥ 0, ≤ 1); `fade`: number (≥ 0, ≤ 1); `pixelSize`: [`Point2`](#point2); `resolutionUnits`: one of `none`, `centimeters`, `inches`
- `wipeout`: `boundary`: array of [`Point2`](#point2)
- `table`: `cellSeed`: integer (≥ 0); `insert`: [`Point3`](#point3); `columnWidths`: array of number; `rowHeights`: array of number; `cells`: object of object of [`GridCell`](#gridcell); `style`: string; `textHeight`: number; `title`: boolean; `header`: boolean
- `unknown`: `dxfType`: string; `tags`: array of object: `code`, `value`

`Entity.kind.fitOpts` members (variant `spline`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `knots` | one of `chord`, `sqrtChord`, `uniform` |  | required | How fit points are spaced in parameter space. |
| `startTangent` | [`Point2`](#point2) |  |  | A unit vector. |
| `endTangent` | [`Point2`](#point2) |  |  | A unit vector. |
| `tolerance` | number |  | required | The largest distance between the curve and a fit point; 0 passes through them. |

`Entity.kind.corners` members (variant `solid`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `first` | [`Point3`](#point3) |  | required |  |
| `second` | [`Point3`](#point3) |  | required |  |
| `third` | [`Point3`](#point3) |  | required |  |
| `fourth` | [`Point3`](#point3) |  | required |  |

`Entity.kind.corners` members (variant `trace`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `first` | [`Point3`](#point3) |  | required |  |
| `second` | [`Point3`](#point3) |  | required |  |
| `third` | [`Point3`](#point3) |  | required |  |
| `fourth` | [`Point3`](#point3) |  | required |  |

`Entity.kind.corners` members (variant `face3d`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `first` | [`Point3`](#point3) |  | required |  |
| `second` | [`Point3`](#point3) |  | required |  |
| `third` | [`Point3`](#point3) |  | required |  |
| `fourth` | [`Point3`](#point3) |  | required |  |

`Entity.kind.layerColors[]` members (variant `viewport`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `layer` | string |  | required |  |
| `color` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required |  |

`Entity.kind.cells` members (variant `table`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | object of [`GridCell`](#gridcell) |  | required |  |

`Entity.kind.tags[]` members (variant `unknown`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `code` | integer |  | required |  |
| `value` | string |  | required |  |

`Entity.removedText` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | `true` |  | required |  |

`Entity.text` marks:

| Mark | Grows | Value | Unit |
| --- | --- | --- | --- |
| `originalOffset` | none | integer (≥ 0) |  |

### `Group`

tool id `group:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `data` | map | entries `name`, `description`, `selectable`, `members` | The group, one entry per member so that each merges on its own. |
| `id` | string |  | optional, read-only |
| `name` | string |  | read-only |
| `order` | number |  |  |

`Group.data` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `description` | string |  | required |  |
| `selectable` | boolean |  | required |  |
| `members` | array of [`EntityRef`](#entityref) |  | required | The grouped entities. |

### `Layer`

tool id `layer:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `data` | json | [`LayerRecord`](#layerrecord) | The layer's settings. |
| `id` | string |  | optional, read-only |
| `name` | string |  | optional, read-only |
| `order` | number |  |  |

### `LayerState`

tool id `layerState:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `data` | json | [`LayerStateRecord`](#layerstaterecord) | The saved layer settings. |
| `id` | string |  | optional, read-only |
| `name` | string |  | read-only |
| `order` | number |  |  |

### `Layout`

tool id `layout:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `data` | json | [`LayoutRecord`](#layoutrecord) | The layout's settings; its entities are `entities`. |
| `entities` | list | `Entity` |  |
| `id` | string |  | optional, read-only |
| `name` | string |  | optional, read-only |
| `order` | number |  |  |

### `Linetype`

tool id `linetype:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `data` | json | [`LinetypeRecord`](#linetyperecord) | The linetype's settings. |
| `id` | string |  | optional, read-only |
| `name` | string |  | read-only |
| `order` | number |  |  |

### `MLeaderStyle`

tool id `multileaderStyle:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `data` | json | [`MLeaderStyleRecord`](#mleaderstylerecord) | The multileader style's settings. |
| `id` | string |  | optional, read-only |
| `name` | string |  | read-only |
| `order` | number |  |  |

### `PlotStyleTable`

tool id `plotStyleTable:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `data` | json | [`PlotStyleTableRecord`](#plotstyletablerecord) | The plot style table. |
| `id` | string |  | optional, read-only |
| `name` | string |  | read-only |
| `order` | number |  |  |

### `TableCell`

tool id `cell:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `id` | string |  | optional, read-only |
| `text` | text | plain text |  |

### `TableStyle`

tool id `tableStyle:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `data` | json | [`TableStyleRecord`](#tablestylerecord) | The table style's settings. |
| `id` | string |  | optional, read-only |
| `name` | string |  | read-only |
| `order` | number |  |  |

### `TextStyle`

tool id `textStyle:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `data` | json | [`TextStyleRecord`](#textstylerecord) | The text style's settings. |
| `id` | string |  | optional, read-only |
| `name` | string |  | read-only |
| `order` | number |  |  |

### `Ucs`

tool id `ucs:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `data` | json | [`UcsRecord`](#ucsrecord) | The coordinate system. |
| `id` | string |  | optional, read-only |
| `name` | string |  | read-only |
| `order` | number |  |  |

### `View`

tool id `view:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `data` | json | [`ViewRecord`](#viewrecord) | The named view. |
| `id` | string |  | optional, read-only |
| `name` | string |  | optional, read-only |
| `order` | number |  |  |

## Definitions

The value shapes the schema defines once and names by `type` (KitModel M31):

### `AssocSnap`

Where on an object an associative definition point sits, told apart by `kind`.

Value: object tagged by `kind`: `start`, `end`, `mid`, `center`, `onCircle`, `intersection`, `vertex`.

Told apart by `kind`:

- `start`: no further members
- `end`: no further members
- `mid`: no further members
- `center`: no further members
- `onCircle`: `angle`: number
- `intersection`: `other`: [`EntityRef`](#entityref)
- `vertex`: `index`: integer (≥ 0)

### `Attrib`

An attribute: its definition in a block, or its value on a block reference.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `tag` | string |  | required |  |
| `text` | [`Text`](#text) |  | required |  |
| `hidden` | boolean |  | required | The attribute is not drawn, unless the drawing shows every attribute. |
| `constant` | boolean |  | required |  |
| `prompt` | string |  | required |  |
| `props` | object: `layer`, `color`, `linetype`, `lineweight` |  |  | The attribute's own properties on a block reference; each one left out follows the attribute definition. |

`Attrib.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `layer` | string |  |  |  |
| `color` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |  |  |
| `linetype` | string |  |  |  |
| `lineweight` | [`Lineweight`](#lineweight) |  |  |  |

### `BlockRecord`

A block definition's settings.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `base` | [`Point3`](#point3) |  | required | The insertion base point. |
| `description` | string |  | required |  |
| `anonymous` | boolean |  | required |  |
| `xref` | [`kdm.Link`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmlink) |  |  | An external reference's drawing file, an `embed` link with a path relative to the drawing. |
| `explodable` | boolean |  | required |  |
| `units` | one of `unitless`, `inches`, `feet`, `miles`, `millimeters`, `centimeters`, `meters`, `kilometers`, `microinches`, `mils`, `yards`, `angstroms` and 13 more |  | required | The insertion units. |

### `Common`

The properties every entity has.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `layer` | string |  | required | The layer, by name. |
| `color` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required |  |
| `linetype` | string |  | required | The linetype, by name, or `ByLayer` or `ByBlock`. |
| `lineweight` | [`Lineweight`](#lineweight) |  | required |  |
| `ltscale` | number |  | required | The linetype scale. |
| `opacity` | [`Opacity`](#opacity) |  | required |  |
| `hidden` | boolean |  | required | The entity is not drawn (DXF group 60). |
| `thickness` | number |  | required | The extrusion thickness, in drawing units. |
| `extrusion` | [`Point3`](#point3) |  | required | The extrusion direction, a unit vector. |
| `plotStyle` | string |  | required | The named plot style: `ByLayer`, `ByBlock` or a style of the layout's named plot style table. |

### `ConstraintRecord`

A constraint as a witness of the solver's premises: its entities by handle number.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer |  | required |  |
| `kind` | [`ConstraintType`](#constrainttype) |  | required |  |
| `refs` | array of object: `id`, `sub` |  | required |  |
| `name` | string |  | required |  |
| `expr` | string |  | required |  |

`ConstraintRecord.refs[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer (≥ 0) |  | required | The entity's handle, as a number. |
| `sub` | [`Sub`](#sub) |  | required |  |

### `ConstraintType`

A constraint's type, told apart by `kind`.

Value: object tagged by `kind`: `coincident`, `collinear`, `concentric`, `fix`, `parallel`, `perpendicular`, `horizontal`, `vertical`, `tangent`, `smooth`, `symmetric`, `equal` and 4 more.

Told apart by `kind`:

- `coincident`: no further members
- `collinear`: no further members
- `concentric`: no further members
- `fix`: no further members
- `parallel`: no further members
- `perpendicular`: no further members
- `horizontal`: no further members
- `vertical`: no further members
- `tangent`: no further members
- `smooth`: no further members
- `symmetric`: no further members
- `equal`: no further members
- `distance`: `axis`: one of `aligned`, `horizontal`, `vertical`
- `angular`: no further members
- `radius`: no further members
- `diameter`: no further members

### `DimStyleRecord`

A dimension style's settings, each named after its DIM* system variable; lengths in drawing units. A member left out reads as its default. A dimension's `overrides` hold some of them (never `name`).

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | `"Standard"` |  |
| `scale` | number |  | `1` | DIMSCALE, the overall scale. |
| `arrowSize` | number |  | `0.18` | DIMASZ. |
| `extOffset` | number |  | `0.0625` | DIMEXO, the extension line's offset from its origin. |
| `extExtend` | number |  | `0.18` | DIMEXE, the extension beyond the dimension line. |
| `textHeight` | number |  | `0.18` | DIMTXT. |
| `textGap` | number |  | `0.09` | DIMGAP, the gap around the text. |
| `decimals` | integer |  | `4` | DIMDEC, decimal places. |
| `angularDecimals` | integer |  | `0` | DIMADEC. |
| `linearFactor` | number |  | `1` | DIMLFAC, the linear scale factor. |
| `textAbove` | one of `center`, `above`, `outside`, `jis`, `below` |  | `"center"` | DIMTAD, the text's place across the dimension line: centred on it, above it, on the side away from the definition points, JIS placement, or below it. |
| `textInsideHorizontal` | boolean |  | `true` | DIMTIH. |
| `textOutsideHorizontal` | boolean |  | `true` | DIMTOH. |
| `arrowBlock` | string |  | `""` | DIMBLK, the arrowhead's block; empty is closed filled. |
| `tickSize` | number |  | `0` | DIMTSZ; above 0, ticks replace the arrows. |
| `dimLineColor` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  | `{"byBlock":true}` | DIMCLRD. |
| `extLineColor` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  | `{"byBlock":true}` | DIMCLRE. |
| `textColor` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  | `{"byBlock":true}` | DIMCLRT. |
| `textStyle` | string |  | `"Standard"` | DIMTXSTY, by name. |
| `post` | string |  | `""` | DIMPOST, a prefix and suffix around `<>`. |
| `centerMark` | number |  | `0.09` | DIMCEN; negative draws centre lines. |
| `zeroSuppression` | array of one of `zeroFeet`, `zeroInches`, `leadingZeros`, `trailingZeros` |  | `["zeroFeet","zeroInches"]` | DIMZIN, the zeros measurements leave out: zero feet and zero inches of feet-and-inches values, the zero before a decimal point, trailing decimal zeros. |
| `linearUnit` | one of `scientific`, `decimal`, `engineering`, `architectural`, `fractional`, `system` |  | `"decimal"` | DIMLUNIT, the format of linear measurements; `system` follows the operating system's number settings. |
| `tolerance` | boolean |  | `false` | DIMTOL. |
| `tolPlus` | number |  | `0` | DIMTP. |
| `tolMinus` | number |  | `0` | DIMTM. |
| `baselineSpacing` | number |  | `0.38` | DIMDLI. |
| `annotative` | boolean |  | `false` |  |
| `arrowBlock1` | string |  | `""` | DIMBLK1; empty uses `arrowBlock`. |
| `arrowBlock2` | string |  | `""` | DIMBLK2; empty uses `arrowBlock`. |
| `dimLineExtend` | number |  | `0` | DIMDLE. |
| `textJust` | one of `center`, `nearFirstExtensionLine`, `nearSecondExtensionLine`, `overFirstExtensionLine`, `overSecondExtensionLine` |  | `"center"` | DIMJUST, the text's place along the dimension line. |
| `round` | number |  | `0` | DIMRND, the rounding increment; 0 none. |
| `decimalSeparator` | string |  | `"."` | DIMDSEP. |
| `fractionFormat` | one of `horizontal`, `diagonal`, `notStacked` |  | `"horizontal"` | DIMFRAC, how fractions stack. |
| `limits` | boolean |  | `false` | DIMLIM. |
| `tolDecimals` | integer |  | `4` | DIMTDEC. |
| `tolScale` | number |  | `1` | DIMTFAC, the tolerance text's height relative to the dimension text. |
| `tolZeroSuppression` | array of one of `zeroFeet`, `zeroInches`, `leadingZeros`, `trailingZeros` |  | `["zeroFeet","zeroInches"]` | DIMTZIN, the zeros tolerance values leave out, as `zeroSuppression`. |
| `alt` | boolean |  | `false` | DIMALT. |
| `altFactor` | number |  | `25.4` | DIMALTF. |
| `altDecimals` | integer |  | `2` | DIMALTD. |
| `altPost` | string |  | `""` | DIMAPOST. |
| `altRound` | number |  | `0` | DIMALTRND. |
| `altUnit` | one of `scientific`, `decimal`, `engineering`, `architecturalStacked`, `fractionalStacked`, `architectural`, `fractional`, `system` |  | `"decimal"` | DIMALTU, the format of alternate units. |
| `altZeroSuppression` | array of one of `zeroFeet`, `zeroInches`, `leadingZeros`, `trailingZeros` |  | `["zeroFeet","zeroInches"]` | DIMALTZ, the zeros alternate units leave out, as `zeroSuppression`. |
| `angularUnit` | one of `decimalDegrees`, `degreesMinutesSeconds`, `gradians`, `radians`, `surveyor` |  | `"decimalDegrees"` | DIMAUNIT, the format of angles. |
| `suppressExt1` | boolean |  | `false` | DIMSE1. |
| `suppressExt2` | boolean |  | `false` | DIMSE2. |

### `Dimension`

A dimension. Definition points follow DXF: `defpt` (group 10) on the dimension line, `p13` and `p14` the extension line origins, `p15` and `p16` arc and angle points, `textMid` (group 11) the text's middle; all in drawing units.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `dimensionType` | [`DimensionType`](#dimensiontype) |  | required |  |
| `defpt` | [`Point3`](#point3) |  | required |  |
| `textMid` | [`Point3`](#point3) |  | required |  |
| `p13` | [`Point3`](#point3) |  | required |  |
| `p14` | [`Point3`](#point3) |  | required |  |
| `p15` | [`Point3`](#point3) |  | required |  |
| `p16` | [`Point3`](#point3) |  | required |  |
| `text` | string |  |  | Left out: the text is the entity's `text` field (empty the measurement, `<>` in it the measurement's place). |
| `style` | string |  | required | The dimension style, by name. |
| `measurement` | number |  | required |  |
| `textRotation` | number | degrees | required | Positive from x+ toward y+. |
| `userTextPosition` | boolean |  | required | The text was moved: `textMid` places it. |
| `block` | string |  |  | The anonymous block holding the drawn dimension, as a file gave it; regenerated when the dimension changes. |
| `overrides` | [`DimStyleRecord`](#dimstylerecord) |  |  | The dimension's own style settings, over its style's. |
| `assoc` | array of object: `point`, `id`, `snap` |  |  | The definition points that follow objects. |

`Dimension.assoc[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `point` | one of `defpt`, `p13`, `p14`, `p15`, `p16` |  | required |  |
| `id` | [`EntityRef`](#entityref) |  | required |  |
| `snap` | [`AssocSnap`](#assocsnap) |  | required |  |

### `DimensionType`

A dimension's type (DXF group 70), told apart by `kind`.

Value: object tagged by `kind`: `linear`, `aligned`, `angular`, `angular3P`, `diameter`, `radius`, `ordinate`, `arcLength`.

Told apart by `kind`:

- `linear`: `rotation`: number
- `aligned`: no further members
- `angular`: no further members
- `angular3P`: no further members
- `diameter`: no further members
- `radius`: no further members
- `ordinate`: `xType`: boolean
- `arcLength`: no further members

### `EntityRef`

An entity, by its object id; a handle that named no entity when it was written (a file's dangling reference) is `#` and the handle in hexadecimal (`#2A`).

Value: string.

### `GridCell`

A table cell's place in the grid; its text is its `TableCell` object's.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer (≥ 0) |  | required | The cell's id in the table, which keys its `TableCell`. |
| `merged` | object: `rowSpan`, `columnSpan` |  |  | The rows and columns a merged cell spans. |

`GridCell.merged` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rowSpan` | integer (≥ 1) |  | required |  |
| `columnSpan` | integer (≥ 1) |  | required |  |

### `Hatch`

A hatch; lengths in drawing units, angles in degrees, positive from x+ toward y+.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `pattern` | string |  | required | The pattern's name (`SOLID`, `ANSI31`). |
| `solid` | boolean |  | required |  |
| `loops` | array of object: `vertices`, `outer` |  | required | The boundary loops, each a closed polyline. |
| `scale` | number |  | required |  |
| `angle` | number | degrees | required |  |
| `associative` | boolean |  | required |  |
| `style` | one of `normal`, `outer`, `ignore` |  | required | The island style: `normal` fills by odd parity, `outer` only the outermost area, `ignore` ignores inner loops. |
| `elevation` | number |  | required |  |
| `gradient` | object: `name`, `color1`, `color2`, `angle`, `centered` |  |  | A gradient fill. |
| `origin` | [`Point2`](#point2) |  | required | The pattern's origin. |
| `background` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |  |  |
| `patternLines` | array of object: `angle`, `origin`, `delta`, `dashes` |  |  | The pattern's line families as the file defined them, for a pattern the kit's library lacks, at unit scale and angle. |

`Hatch.loops[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `vertices` | array of [`PolyVertex`](#polyvertex) |  | required |  |
| `outer` | boolean |  | required |  |

`Hatch.gradient` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required | The gradient's name (`LINEAR`, `CYLINDER`). |
| `color1` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required |  |
| `color2` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required |  |
| `angle` | number | degrees | required |  |
| `centered` | boolean |  | required |  |

`Hatch.patternLines[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `angle` | number | degrees | required | Positive from x+ toward y+, as pattern files give it. |
| `origin` | [number, number] |  | required | `[x, y]`. |
| `delta` | object: `shift`, `spacing` |  | required | The step from one line of the family to the next. |
| `dashes` | array of number |  | required | Dashes (positive), gaps (negative) and dots (0). |

### `HeaderValue`

A header variable's value, told apart by `kind`. A number JSON cannot hold (beyond ±2^53, not finite) is its decimal text.

Value: object tagged by `kind`: `integer`, `real`, `string`, `point`.

Told apart by `kind`:

- `integer`: `value`: integer, or string
- `real`: `value`: number, or one of `NaN`, `inf`, `-inf`
- `string`: `value`: string
- `point`: `value`: object: `x`, `y`, `z`

`HeaderValue.value` members (variant `point`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `x` | number, or one of `NaN`, `inf`, `-inf` |  | required |  |
| `y` | number, or one of `NaN`, `inf`, `-inf` |  | required |  |
| `z` | number, or one of `NaN`, `inf`, `-inf` |  | required |  |

### `Insert`

A block reference; lengths in drawing units, angles in degrees, positive from x+ toward y+.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `block` | string |  | required | The block, by name. |
| `insert` | [`Point3`](#point3) |  | required |  |
| `scale` | [`Point3`](#point3) |  | required | The scale factors along x, y and z. |
| `rotation` | number | degrees | required |  |
| `attribs` | array of [`Attrib`](#attrib) |  | required |  |
| `columns` | integer (≥ 1) |  | required | Columns of a block array. |
| `rows` | integer (≥ 1) |  | required | Rows of a block array. |
| `columnSpacing` | number |  | required |  |
| `rowSpacing` | number |  | required |  |

### `LayerRecord`

A layer's settings.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `color` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required | An index or true colour, never `byLayer` or `byBlock`. |
| `linetype` | string |  | required | The linetype, by name. |
| `lineweight` | [`Lineweight`](#lineweight) |  | required |  |
| `on` | boolean |  | required |  |
| `frozen` | boolean |  | required |  |
| `locked` | boolean |  | required |  |
| `plot` | boolean |  | required |  |
| `opacity` | number (≥ 0.1, ≤ 1) | fraction | required | 1 opaque; the drawing holds whole percents of transparency, 0 to 90. |
| `description` | string |  | required |  |
| `plotStyle` | string |  | required | The named plot style. |
| `vpFreezeNew` | boolean |  | required | Frozen in viewports made from now on. |

### `LayerStateRecord`

Saved layer settings.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `layers` | array of [`LayerRecord`](#layerrecord) |  | required |  |

### `LayoutRecord`

A layout's settings.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `tabOrder` | integer (≥ 0) |  | required |  |
| `page` | object: `device`, `paper`, `width`, `height`, `margins`, `landscape`, `plotArea`, `scaleToFit` and 5 more |  | required | The page setup; paper sizes and margins in millimetres. |
| `view` | object: `center`, `height` |  |  | The saved paper view, in paper units. |

`LayoutRecord.page` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `device` | string |  | required |  |
| `paper` | string |  | required | The paper's name. |
| `width` | number | [`mm`](#domain-units) | required | The paper's width, portrait (before `landscape` turns it). |
| `height` | number | [`mm`](#domain-units) | required | The paper's height, portrait. |
| `margins` | object: `left`, `top`, `right`, `bottom` |  | required | The space from each edge of the paper. |
| `landscape` | boolean |  | required |  |
| `plotArea` | one of `layout`, `extents`, `display`, `window`, `limits` |  | required |  |
| `scaleToFit` | boolean |  | required |  |
| `scale` | number |  | required | The plot scale, a factor (`1:2` is 0.5). |
| `plotStyleTable` | string |  | required | By file name; empty is none. |
| `center` | boolean |  | required |  |
| `lineweights` | boolean |  | required | Prints lineweights. |
| `showPlotStyles` | boolean |  | required |  |

`LayoutRecord.view` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `center` | [`Point2`](#point2) |  | required |  |
| `height` | number |  | required |  |

### `LinetypeRecord`

A linetype; lengths in drawing units.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `description` | string |  | required |  |
| `pattern` | array of object: `length`, `text`, `shape`, `style`, `scale`, `rotation`, `offset`, `absolute` |  | required | The pattern's elements; empty is a continuous line. |

`LinetypeRecord.pattern[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `length` | number |  | required | A dash (positive), a gap (negative) or a dot (0). |
| `text` | string |  |  | Text drawn in the element. |
| `shape` | integer |  |  | A shape drawn in the element, by number. |
| `style` | string |  |  | The text style of `text`, or the shape file's. |
| `scale` | number |  | required |  |
| `rotation` | number | degrees | required | Positive from x+ toward y+. |
| `offset` | [`Point2`](#point2) |  | required |  |
| `absolute` | boolean |  | required | The rotation is absolute, not relative to the line's direction. |

### `Lineweight`

A lineweight, told apart by `kind`.

Value: object tagged by `kind`: `byLayer`, `byBlock`, `default`, `width`.

Told apart by `kind`:

- `byLayer`: no further members
- `byBlock`: no further members
- `default`: no further members
- `width`: `width`: integer (≥ 0, ≤ 211)

### `MLeaderStyleRecord`

A multileader style; lengths in drawing units.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `arrowSize` | number |  | required |  |
| `textHeight` | number |  | required |  |
| `landingGap` | number |  | required |  |
| `dogleg` | number |  | required |  |
| `textStyle` | string |  | required | By name. |

### `MText`

Paragraph text; lengths in drawing units, angles in degrees, positive from x+ toward y+.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `insert` | [`Point3`](#point3) |  | required |  |
| `height` | number |  | required |  |
| `width` | number |  | required | The reference rectangle's width; 0 does not wrap. |
| `attach` | one of `topLeft`, `top`, `topRight`, `left`, `center`, `right`, `bottomLeft`, `bottom`, `bottomRight` |  | required | The attachment point: where on the text's box `insert` is. |
| `rotation` | number | degrees | required |  |
| `style` | string |  | required | The text style, by name. |
| `contents` | string |  |  | The text with its inline format codes (`\P`, `{\fArial\|b1;…}`). A paragraph text entity leaves it out: its label is the entity's `text` field. |
| `lineSpacing` | number |  | required | The line spacing factor. |
| `lineSpacingExact` | boolean |  | required | Lines are `lineSpacing` apart whatever the character heights; false lets taller characters push lines apart. |

### `Opacity`

An opacity, told apart by `kind`.

Value: object tagged by `kind`: `byLayer`, `byBlock`, `amount`.

Told apart by `kind`:

- `byLayer`: no further members
- `byBlock`: no further members
- `amount`: `amount`: number (≥ 0.1, ≤ 1)

### `PlotStyle`

One plot style; a member left out keeps the object's property.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `description` | string |  |  |  |
| `color` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |  | The printed colour, a true colour (`{"rgb": "#RRGGBB"}`). |
| `grayscale` | boolean |  |  | Prints the colour as the grey of its luminance. |
| `screening` | number (≥ 0, ≤ 1) | fraction | `1` | Ink intensity, 0 white to 1 full colour; the drawing holds whole percents. |
| `linetype` | string |  |  |  |
| `lineweight` | integer (≥ 0, ≤ 211) |  |  | In hundredths of a millimetre. |
| `end` | one of `object`, `butt`, `square`, `round`, `diamond` |  | `"object"` | The line end style. |
| `join` | one of `object`, `miter`, `bevel`, `round`, `diamond` |  | `"object"` | The line join style. |
| `fill` | one of `object`, `solid`, `checkerboard`, `crosshatch`, `diamonds`, `horizontalBars`, `slantLeft`, `slantRight`, `squareDots`, `verticalBars` |  | `"object"` | The fill style of filled areas. |

### `PlotStyleTableRecord`

A plot style table kept with the drawing; it shadows a built-in table of the same name.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required | The file name (`monochrome.ctb`). |
| `description` | string |  | required |  |
| `kind` | one of `colorDependent`, `named` |  | required | Colour-dependent: style `i - 1` applies to index colour `i`; named: styles are picked by name. |
| `styles` | array of [`PlotStyle`](#plotstyle) |  | required |  |

### `Point2`

A point or a vector in the plane, in drawing units.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `x` | number |  | required |  |
| `y` | number |  | required |  |

### `Point3`

A point or a vector, in drawing units.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `x` | number |  | required |  |
| `y` | number |  | required |  |
| `z` | number |  | required |  |

### `PolyVertex`

A polyline or hatch boundary vertex; lengths in drawing units.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `p` | [`Point2`](#point2) |  | required |  |
| `bulge` | number |  | required | The bulge of the segment to the next vertex: the tangent of a quarter of its arc's angle, positive when the arc turns from x+ toward y+; 0 is a straight segment. |
| `startWidth` | number |  | required |  |
| `endWidth` | number |  | required |  |

### `Sub`

The part of an entity a constraint names, told apart by `kind`.

Value: object tagged by `kind`: `whole`, `start`, `end`, `mid`, `center`, `vertex`, `segment`.

Told apart by `kind`:

- `whole`: no further members
- `start`: no further members
- `end`: no further members
- `mid`: no further members
- `center`: no further members
- `vertex`: `index`: integer (≥ 0)
- `segment`: `index`: integer (≥ 0)

### `TableStyleRecord`

A table style; lengths in drawing units.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `textHeight` | number |  | required |  |
| `margin` | number |  | required |  |
| `title` | boolean |  | required |  |
| `header` | boolean |  | required |  |

### `Text`

A single line of text; lengths in drawing units, angles in degrees, positive from x+ toward y+.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `insert` | [`Point3`](#point3) |  | required | The start point (DXF group 10). |
| `alignPt` | [`Point3`](#point3) |  |  | The alignment point (DXF group 11) of justified text. |
| `height` | number |  | required |  |
| `value` | string |  |  | The text. A text or attribute definition entity leaves it out: its label is the entity's `text` field. |
| `rotation` | number | degrees | required |  |
| `widthFactor` | number |  | required |  |
| `oblique` | number | degrees | required | The obliquing angle. |
| `style` | string |  | required | The text style, by name. |
| `align` | one of `left`, `center`, `right`, `aligned`, `middle`, `fit` |  | required | The horizontal justification; `middle` centres the text on its middle both ways, `aligned` and `fit` fit it between its two points. |
| `verticalAlign` | one of `baseline`, `bottom`, `center`, `top` |  | required |  |

### `TextStyleRecord`

A text style.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `fontFamily` | string |  | required | The font file or family name. |
| `bigFont` | string |  | required |  |
| `height` | number |  | required | The fixed text height, in drawing units; 0 is not fixed. |
| `widthFactor` | number |  | required |  |
| `oblique` | number | degrees | required | The obliquing angle. |
| `backwards` | boolean |  | required |  |
| `upsideDown` | boolean |  | required |  |
| `vertical` | boolean |  | required |  |
| `annotative` | boolean |  | required |  |

### `UcsRecord`

A named coordinate system.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `origin` | [`Point3`](#point3) |  | required |  |
| `xAxis` | [`Point3`](#point3) |  | required |  |
| `yAxis` | [`Point3`](#point3) |  | required |  |

### `ViewRecord`

A named view; lengths in drawing units.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `center` | [`Point2`](#point2) |  | required |  |
| `height` | number |  | required |  |
| `width` | number |  | required |  |
| `layerState` | string |  |  | The layer state the view restores, by name. |

## Domain units

The units of the kit's domain the schema declares (`units`), beside KitModel M29's; a `unit` names one of them:

| Unit | What it is |
| --- | --- |
| `mm` | millimetres: the paper's size and margins in a page setup, a physical length that does not follow the drawing's units |

## Shared types

The shared types this format stores, defined in kition-base:

- [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor)
- [`kdm.CommentAnchor`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentanchor)
- [`kdm.CommentMentions`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentmentions)
- [`kdm.Link`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmlink)

## Not yet described

The schema describes every value.

<!-- kition-format:end -->

## A minimal file

The `content.json` of a drawing holding only layer 0 and one line, in millimetres, as the kit
stores it; the kit mints new object ids and a new document id for every drawing (a test checks that
this is what it stores, its minted ids aside). A new drawing holds more: the standard linetypes,
text, dimension, multileader and table styles, the `Defpoints` layer, two layouts and some thirty
header variables, each in the form shown here.

```json
{
  "docId": "01a24b1e-446f-70ab-a8e5-7d8f78570dad",
  "kdm": 1,
  "kit": "kit.cad",
  "objects": {
    "drawing": {
      "$type": "Drawing",
      "header": { "INSUNITS": { "kind": "integer", "value": 4 } },
      "layers": { "0": "01a24b1e-4471-71fb-8f8a-2e6dfe2642a1" },
      "model": ["01a24b1e-4471-71fb-8f8a-2decbd8aea38"],
      "parametric": {
        "parameters": [],
        "settings": {
          "infer": false,
          "distanceTolerance": 0.05,
          "angleTolerance": 1,
          "autoTypes": ["coincident", "collinear", "parallel", "perpendicular", "horizontal", "vertical", "tangent", "concentric", "equal"],
          "barsVisible": true,
          "barExceptions": [],
          "dimsVisible": true,
          "dimExceptions": [],
          "barOpacity": 0.5
        }
      },
      "recordIdsUsed": { "layer:0": true }
    },
    "01a24b1e-4471-71fb-8f8a-2e6dfe2642a1": {
      "$type": "Layer",
      "id": "0",
      "name": "0",
      "order": 0,
      "data": {
        "name": "0",
        "color": { "index": 7 },
        "linetype": "Continuous",
        "lineweight": { "kind": "default" },
        "on": true,
        "frozen": false,
        "locked": false,
        "plot": true,
        "opacity": 1,
        "description": "",
        "plotStyle": "Normal",
        "vpFreezeNew": false
      }
    },
    "01a24b1e-4471-71fb-8f8a-2decbd8aea38": {
      "$type": "Entity",
      "id": "100",
      "description": "Line on layer 0",
      "common": {
        "layer": "0",
        "color": { "byLayer": true },
        "linetype": "ByLayer",
        "lineweight": { "kind": "byLayer" },
        "ltscale": 1,
        "opacity": { "kind": "byLayer" },
        "hidden": false,
        "thickness": 0,
        "extrusion": { "x": 0, "y": 0, "z": 1 },
        "plotStyle": "ByLayer"
      },
      "kind": { "kind": "line", "a": { "x": 0, "y": 0, "z": 0 }, "b": { "x": 100, "y": 50, "z": 0 } },
      "constraintState": { "constraints": [], "providers": {} }
    }
  },
  "schemaVersion": 1
}
```

- `docId`, `kdm`, `kit`, `schemaVersion`: the content's header.
- `drawing`, the root: one header variable, `INSUNITS` 4 (millimetres), with its kind; layer 0 in
  `layers`, keyed by its folded name and naming its `Layer` object; the line in `model`, model
  space's draw order; the parametric settings at their defaults (no user parameters, nothing
  excepted, the bars half transparent); and `recordIdsUsed`, the record ids issued so far. The
  empty tables, `blocks`, `layouts`, `constraints` and `tableCells` are left out.
- The `Layer`: its record id `0` (its name when it was made, kept through renames), its name, its
  place in the table (`order`) and its settings: colour 7, the `Continuous` linetype, the default
  lineweight, on, thawed, unlocked, plotted, opaque, the `Normal` plot style.
- The `Entity`: its id `100` (its DXF handle), a description of its type and layer, its common properties
  (all `ByLayer` but the layer itself, linetype scale 1, not hidden, no thickness, extruded along z),
  its geometry, a line from (0, 0, 0) to (100, 50, 0) in drawing units, and the constraint
  solver's witness, empty. A line has no label, so its `text` is empty and left out.
