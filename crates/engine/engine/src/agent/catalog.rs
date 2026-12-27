//! The commands an agent is offered (one way per thing): their descriptions and parameters as an
//! agent reads them. Every other command of the drawing is a person's (`kit.json`'s
//! `agent.editorOnly`), each family naming the command here it uses instead.

use serde_json::{Value, json};

use super::ids::{COLOR, LINETYPE, LINEWEIGHT, OPACITY};

/// One offered command.
pub struct Kept {
    pub id: &'static str,
    pub title: &'static str,
    pub description: String,
    /// The parameters, a map of name to schema node (`required: true` on the required ones).
    pub schema: Value,
    pub mutates: bool,
}

/// Commands an agent runs that the kit serves as they are, not through [`super::CALL`]: the
/// undo history (the tools pass their own scope) and the comments, which live beside the drawing.
pub const PASSTHROUGH: &[&str] = &[
    "edit.undo",
    "edit.redo",
    "comment.add",
    "comment.reply",
    "comment.edit",
    "comment.resolve",
    "comment.move",
    "comment.delete",
    "comment.list",
    "file.render",
    "file.export",
    "file.inspect",
];

const UNITS: &str = "Lengths are drawing units; angles are degrees, counter-clockwise from +x.";

fn req(mut node: Value) -> Value {
    node["required"] = json!(true);
    node
}

/// A point or vector `{x, y, z?}`, the form cad_query and object.query read (`z` left out: 0). The
/// kit itself refuses any other member or a missing `x` or `y`, naming the one form.
fn xyz(description: String, example: Value) -> Value {
    json!({
        "type": "object",
        "properties": {
            "x": { "type": "number" },
            "y": { "type": "number" },
            "z": { "type": "number", "description": "left out: 0" },
        },
        "description": description,
        "examples": [example],
    })
}

/// The schema of a point `{x, y}` (`z` left out or 0), described as `what`.
pub fn point(what: &str) -> Value {
    xyz(format!("{what}: {{x, y}} (z left out or 0)"), json!({ "x": 10, "y": 20 }))
}

fn vector(what: &str) -> Value {
    xyz(format!("{what}: {{x, y}} (z left out or 0)"), json!({ "x": 10, "y": 0 }))
}

fn points(what: &str) -> Value {
    json!({
        "type": "array",
        "items": point("a point"),
        "description": format!("{what}: [{{x, y}}, …]"),
        "examples": [[{ "x": 0, "y": 0 }, { "x": 10, "y": 0 }]],
    })
}

fn number(what: &str) -> Value {
    json!({ "type": "number", "description": what })
}

fn integer(what: &str) -> Value {
    json!({ "type": "integer", "description": what })
}

fn boolean(what: &str) -> Value {
    json!({ "type": "boolean", "description": what })
}

fn text(what: &str) -> Value {
    json!({ "type": "string", "description": what })
}

fn words(what: &str, list: &[&str]) -> Value {
    json!({ "type": "string", "enum": list, "description": format!("{what}: {}", list.join("|")) })
}

fn entity_ids(what: &str) -> Value {
    req(
        json!({ "type": "array", "items": { "type": "string", "description": "an `entity:…` id" }, "description": format!("{what}: `entity:…` ids, as object.query reads them") }),
    )
}

fn entity_id(what: &str) -> Value {
    req(json!({ "type": "string", "description": format!("{what}: an `entity:…` id, as object.query reads it") }))
}

fn record_id(what: &str, prefix: &str) -> Value {
    json!({ "type": "string", "description": format!("{what}: a `{prefix}…` id, as cad_inspect reads it") })
}

fn layout() -> Value {
    json!({ "type": "string", "description": "the space it goes in: \"layout:model\" (model space) or a layout's `layout:…` id (left out: model space)" })
}

/// A space a command must be given, `what` it is to the command.
fn space(what: &str) -> Value {
    req(json!({ "type": "string", "description": format!("{what}: \"layout:model\" (model space) or a layout's `layout:…` id") }))
}

/// The look every new entity takes in the call that makes it; left out, each is by layer (on
/// layer 0, in model space), never the person's current layer, colour or style.
fn common(schema: &mut Value) {
    schema["layout"] = layout();
    schema["layer"] = json!({ "type": "string", "description": "its layer, a `layer:…` id (left out: layer \"layer:0\")" });
    for (key, node) in common_look() {
        schema[key] = node;
    }
}

fn common_look() -> Vec<(&'static str, Value)> {
    vec![
        ("color", json!({ "type": "object", "x-khp-type": "kdm.Color", "description": format!("its colour, {COLOR} (left out: by layer)") })),
        ("linetype", json!({ "description": format!("its linetype, {LINETYPE} (left out: by layer)") })),
        (
            "lineweight",
            json!({ "type": "object", "x-khp-type": "cad.Lineweight", "description": format!("its lineweight, {LINEWEIGHT} (left out: by layer)") }),
        ),
        ("ltscale", number("its linetype scale (left out: 1)")),
        ("opacity", json!({ "type": "object", "x-khp-type": "cad.Opacity", "description": format!("its opacity, {OPACITY} (left out: by layer)") })),
    ]
}

const NEW: &str = "The layout, layer and look are given in the call (left out: model space, layer 0, by layer); the person's current layer, colour and styles play no part. Answers {id}.";

fn create(id: &'static str, title: &'static str, what: &str, params: Vec<(&str, Value)>) -> Kept {
    let mut schema = json!({});
    for (key, node) in params {
        schema[key] = node;
    }
    common(&mut schema);
    Kept { id, title, description: format!("{what} {NEW}"), schema, mutates: true }
}

fn command(id: &'static str, title: &'static str, description: impl Into<String>, params: Vec<(&str, Value)>, mutates: bool) -> Kept {
    let mut schema = json!({});
    for (key, node) in params {
        schema[key] = node;
    }
    Kept { id, title, description: description.into(), schema, mutates }
}

/// The parameters of `object.set` besides `ids`: the look, and the geometry members by the names
/// object.query reads them.
pub const SET_MEMBERS: &[&str] = &[
    "layer",
    "color",
    "linetype",
    "lineweight",
    "ltscale",
    "opacity",
    "hidden",
    "start",
    "end",
    "center",
    "radius",
    "startAngle",
    "endAngle",
    "at",
    "text",
    "height",
    "rotation",
    "widthFactor",
    "width",
    "closed",
    "pattern",
    "patternScale",
    "patternAngle",
    "style",
    "textOverride",
    "invisible",
];

pub const DIMENSION_TYPES: &[&str] = &["linear", "aligned", "angular", "radius", "diameter", "arcLength", "ordinate"];

pub const LENGTH_FORMATS: &[&str] = &["scientific", "decimal", "engineering", "architectural", "fractional"];
pub const ANGLE_FORMATS: &[&str] = &["decimalDegrees", "degreesMinutesSeconds", "gradians", "radians", "surveyor"];

/// Every command an agent is offered.
pub fn kept() -> Vec<Kept> {
    let ids_of = |what: &str| ("ids", entity_ids(what));
    vec![
        // ---- entities: one create per stored kind ----
        create(
            "line.add",
            "Line",
            "Draws one line from `start` to `end`.",
            vec![("start", req(point("one end"))), ("end", req(point("the other end")))],
        ),
        create(
            "polyline.add",
            "Polyline",
            "Draws a polyline through `vertices`; `closed: true` joins the last vertex to the first, `width` is its constant width.",
            vec![
                ("vertices", req(points("its vertices, at least two"))),
                ("closed", boolean("joins the last vertex to the first (left out: false)")),
                ("width", number("its constant width (left out: 0)")),
            ],
        ),
        create(
            "polyline.add3d",
            "3D polyline",
            "Draws a 3D polyline through `vertices`, each {x, y, z}.",
            vec![
                (
                    "vertices",
                    req(json!({
                        "type": "array",
                        "items": xyz("a point: {x, y, z}".into(), json!({ "x": 0, "y": 0, "z": 5 })),
                        "description": "its vertices: [{x, y, z}, …], at least two",
                    })),
                ),
                ("closed", boolean("joins the last vertex to the first (left out: false)")),
            ],
        ),
        create("circle.add", "Circle", "Draws a circle.", vec![("center", req(point("its centre"))), ("radius", req(number("its radius, above 0")))]),
        create(
            "arc.add",
            "Arc",
            "Draws an arc counter-clockwise from `startAngle` to `endAngle` (degrees from +x).",
            vec![
                ("center", req(point("its centre"))),
                ("radius", req(number("its radius, above 0"))),
                ("startAngle", req(number("where it starts, degrees"))),
                ("endAngle", req(number("where it ends, degrees"))),
            ],
        ),
        create(
            "ellipse.add",
            "Ellipse",
            "Draws an ellipse: `major` is the vector from the centre to the end of the major axis, `ratio` the minor axis over the major (0 to 1); `startAngle`/`endAngle` (degrees, left out: 0 and 360) make an elliptical arc.",
            vec![
                ("center", req(point("its centre"))),
                ("major", req(vector("the major axis from the centre"))),
                ("ratio", req(number("minor over major, above 0 and at most 1"))),
                ("startAngle", number("start parameter angle, degrees (left out: 0)")),
                ("endAngle", number("end parameter angle, degrees (left out: 360)")),
            ],
        ),
        create(
            "spline.add",
            "Spline",
            "Draws a spline through the `fit` points.",
            vec![("fit", req(points("the points it passes through, at least two"))), ("closed", boolean("a closed spline (left out: false)"))],
        ),
        create("point.add", "Point", "Draws a point object.", vec![("at", req(point("where it is")))]),
        create(
            "ray.add",
            "Ray",
            "Draws a ray from `base` along `direction`.",
            vec![("base", req(point("where it starts"))), ("direction", req(vector("its direction")))],
        ),
        create(
            "constructionLine.add",
            "Construction line",
            "Draws an infinite construction line through `base` along `direction`.",
            vec![("base", req(point("a point on it"))), ("direction", req(vector("its direction")))],
        ),
        create(
            "text.add",
            "Text",
            "Writes one line of text.",
            vec![
                ("at", req(point("its insertion point"))),
                ("text", req(text("the text"))),
                ("height", number("its height (left out: the text style's, or 2.5)")),
                ("rotation", number("degrees (left out: 0)")),
                ("align", words("its horizontal alignment (left out: left)", &["left", "center", "right"])),
                ("verticalAlign", words("its vertical alignment (left out: baseline)", &["baseline", "bottom", "middle", "top"])),
                ("style", record_id("its text style (left out: \"textStyle:Standard\")", "textStyle:")),
            ],
        ),
        create(
            "multilineText.add",
            "Multiline text",
            "Writes a paragraph of text; a new line in `text` (\\n) starts a new line.",
            vec![
                ("at", req(point("its insertion point"))),
                ("text", req(text("the text, plain; \\n for a new line"))),
                ("height", number("its height (left out: the text style's, or 2.5)")),
                ("width", number("the width it wraps at (left out: no wrapping)")),
                (
                    "attach",
                    words(
                        "which point of the box `at` is (left out: topLeft)",
                        &["topLeft", "top", "topRight", "left", "center", "right", "bottomLeft", "bottom", "bottomRight"],
                    ),
                ),
                ("rotation", number("degrees (left out: 0)")),
                ("style", record_id("its text style (left out: \"textStyle:Standard\")", "textStyle:")),
            ],
        ),
        create(
            "dimension.add",
            "Dimension",
            "Adds a dimension of `type`, one set of members per type: linear {p1, p2, at, rotation?} (rotation 0 measures along x, 90 along y; left out: 0); aligned {p1, p2, at}; angular {vertex, p1, p2, at}; radius and diameter {id (a circle or arc), at}; arcLength {id (an arc), at}; ordinate {feature, leader, axis: x|y}. `at` is where the dimension line or text goes; `text` replaces the measurement (left out: measured).",
            vec![
                ("type", req(words("the kind", DIMENSION_TYPES))),
                ("p1", point("linear, aligned, angular: the first point")),
                ("p2", point("linear, aligned, angular: the second point")),
                ("vertex", point("angular: the angle's vertex")),
                ("at", point("where the dimension line or text goes")),
                ("rotation", number("linear: the direction measured, degrees (left out: 0)")),
                ("id", json!({ "type": "string", "description": "radius, diameter, arcLength: the circle's or arc's `entity:…` id" })),
                ("feature", point("ordinate: the point measured")),
                ("leader", point("ordinate: where the leader ends")),
                ("axis", words("ordinate: the coordinate measured", &["x", "y"])),
                ("text", text("the text shown instead of the measurement, plain, with <> where the measurement goes (left out: measured)")),
                ("style", record_id("its dimension style (left out: \"dimStyle:Standard\")", "dimStyle:")),
            ],
        ),
        create(
            "leader.add",
            "Leader",
            "Draws a leader through `points`, its arrow at the first, with `text` at the last.",
            vec![("points", req(points("its points, the arrow first, at least two"))), ("text", text("its text (left out: none)"))],
        ),
        create(
            "multileader.add",
            "Multileader",
            "Draws a multileader through `points`, its arrow at the first and its text at the last.",
            vec![("points", req(points("its points, the arrow first, at least two"))), ("text", text("its text (left out: none)"))],
        ),
        create(
            "hatch.add",
            "Hatch",
            "Hatches inside the closed boundary entities `boundary` (closed polylines, circles, ellipses, splines); \"SOLID\" fills.",
            vec![
                ("boundary", entity_ids("the closed entities it fills")),
                ("pattern", text("the pattern's name, as \"ANSI31\" or \"SOLID\" (left out: \"ANSI31\")")),
                ("patternScale", number("the pattern's scale (left out: 1)")),
                ("patternAngle", number("the pattern's angle, degrees (left out: 0)")),
            ],
        ),
        create(
            "block.insert",
            "Block reference",
            "Places a reference of block `block` with its base point at `at`.",
            vec![
                ("block", req(record_id("the block", "block:"))),
                ("at", req(point("where its base point goes"))),
                ("scale", {
                    let mut node = xyz("scale factors: {x, y} (z left out, or equal to x; left out: {x: 1, y: 1})".into(), json!({ "x": 2, "y": 2 }));
                    node["properties"]["z"]["description"] = json!("left out: x");
                    node
                }),
                ("rotation", number("degrees (left out: 0)")),
                (
                    "attribs",
                    json!({ "type": "object", "description": "the attributes' values by tag: {\"TAG\": \"value\"} (left out: their defaults)" }),
                ),
            ],
        ),
        create(
            "attribute.define",
            "Attribute definition",
            "Adds an attribute definition (include it in block.add's `ids` to make it a block's attribute).",
            vec![
                ("tag", req(text("its tag"))),
                ("at", req(point("its insertion point"))),
                ("prompt", text("what is asked for it (left out: the tag)")),
                ("default", text("its default value (left out: empty)")),
                ("height", number("its text height (left out: 2.5)")),
                ("invisible", boolean("not drawn in its block's references, as object.query reads it (left out: false)")),
            ],
        ),
        create(
            "table.add",
            "Table",
            "Adds a table: `cells` are rows of texts; rows and columns count from 0 in table.set.",
            vec![
                ("at", req(point("its top-left corner"))),
                ("rows", req(integer("data rows, at least 1"))),
                ("cols", req(integer("columns, at least 1"))),
                ("rowHeight", number("each row's height (left out: from the text)")),
                ("colWidth", number("each column's width (left out: 63.5 metric, 2.5 imperial)")),
                ("textHeight", number("text height (left out: the table style's)")),
                ("cells", json!({ "type": "array", "description": "the data rows' texts: [[\"a\", \"b\"], …] (left out: empty)" })),
                ("title", text("a title row (left out: none)")),
                ("header", json!({ "type": "array", "description": "a header row's texts (left out: none)" })),
            ],
        ),
        create(
            "wipeout.add",
            "Wipeout",
            "Adds a wipeout masking the polygon `vertices`.",
            vec![("vertices", req(points("its outline, at least three")))],
        ),
        // ---- entities: change ----
        command(
            "object.set",
            "Set",
            format!(
                "Changes members of the entities `ids`, by the names object.query reads them; a member left out keeps its value. Look: layer, color, linetype, lineweight, ltscale, opacity, hidden. Geometry, where the kind has it: start, end (line); center, radius (circle, arc); startAngle, endAngle (arc, degrees); at, text, height, rotation, widthFactor (text, paragraph, attribute; at, rotation also a block reference or a point); width (paragraph wrap, polyline width); closed (polyline); pattern, patternScale, patternAngle (hatch); style (text: a `textStyle:` id; dimension: a `dimStyle:` id); textOverride (dimension, \"\" for measured); invisible (attribute: not drawn in references). A member the kind of an entity in `ids` does not have is refused, naming what that kind takes. {UNITS}"
            ),
            {
                let mut v = vec![ids_of("the entities")];
                v.push(("layer", record_id("the layer", "layer:")));
                v.extend(common_look());
                v.extend([
                    ("hidden", boolean("hidden")),
                    ("start", point("a line's start")),
                    ("end", point("a line's end")),
                    ("center", point("a circle's or arc's centre")),
                    ("radius", number("a circle's or arc's radius")),
                    ("startAngle", number("an arc's start, degrees")),
                    ("endAngle", number("an arc's end, degrees")),
                    ("at", point("the insertion point of a text, paragraph, attribute, block reference or point")),
                    ("text", text("a text's, paragraph's or attribute's text, plain; the part of a paragraph that stays keeps its formatting")),
                    ("height", number("text height")),
                    ("rotation", number("degrees")),
                    ("widthFactor", number("a text's width factor")),
                    ("width", number("a paragraph's wrap width or a polyline's constant width")),
                    ("closed", boolean("a polyline closed")),
                    ("pattern", text("a hatch's pattern name")),
                    ("patternScale", number("a hatch's pattern scale")),
                    ("patternAngle", number("a hatch's pattern angle, degrees")),
                    ("invisible", boolean("an attribute definition not drawn in its block's references")),
                    ("style", text("a text's `textStyle:` id or a dimension's `dimStyle:` id")),
                    ("textOverride", text("a dimension's text, plain, with <> where the measurement goes (\"\" for the measurement alone)")),
                ]);
                v
            },
            true,
        ),
        command(
            "table.set",
            "Set cell",
            "Sets the text of a table's cell; rows and columns count from 0.",
            vec![
                ("id", entity_id("the table")),
                ("row", req(integer("the row, from 0"))),
                ("col", req(integer("the column, from 0"))),
                ("text", req(text("the text"))),
            ],
            true,
        ),
        command(
            "table.insertRow",
            "Insert row",
            "Inserts a row before `row` (left out: at the end).",
            vec![
                ("id", entity_id("the table")),
                ("row", integer("insert before this row, from 0 (left out: at the end)")),
                ("height", number("its height (left out: as the others)")),
            ],
            true,
        ),
        command(
            "table.deleteRow",
            "Delete row",
            "Deletes row `row` (from 0).",
            vec![("id", entity_id("the table")), ("row", req(integer("the row, from 0")))],
            true,
        ),
        command(
            "table.insertColumn",
            "Insert column",
            "Inserts a column before `col` (left out: at the end).",
            vec![
                ("id", entity_id("the table")),
                ("col", integer("insert before this column, from 0 (left out: at the end)")),
                ("width", number("its width (left out: as the others)")),
            ],
            true,
        ),
        command(
            "table.deleteColumn",
            "Delete column",
            "Deletes column `col` (from 0).",
            vec![("id", entity_id("the table")), ("col", req(integer("the column, from 0")))],
            true,
        ),
        command(
            "table.merge",
            "Merge cells",
            "Merges `rows` × `cols` cells from (`row`, `col`).",
            vec![
                ("id", entity_id("the table")),
                ("row", req(integer("top row, from 0"))),
                ("col", req(integer("left column, from 0"))),
                ("rows", req(integer("how many rows"))),
                ("cols", req(integer("how many columns"))),
            ],
            true,
        ),
        command(
            "table.unmerge",
            "Unmerge cells",
            "Splits the merged cell at (`row`, `col`).",
            vec![("id", entity_id("the table")), ("row", req(integer("its row, from 0"))), ("col", req(integer("its column, from 0")))],
            true,
        ),
        command(
            "attribute.edit",
            "Edit attributes",
            "Sets attribute values of a block reference by tag.",
            vec![("id", entity_id("the block reference")), ("values", req(json!({ "type": "object", "description": "{\"TAG\": \"value\", …}" })))],
            true,
        ),
        // ---- entities: operations ----
        command(
            "object.move",
            "Move",
            "Moves the entities by `delta`.",
            vec![ids_of("the entities"), ("delta", req(vector("the displacement")))],
            true,
        ),
        command(
            "object.rotate",
            "Rotate",
            "Turns the entities about `base` by `angle` (degrees, counter-clockwise).",
            vec![ids_of("the entities"), ("base", req(point("the centre of the turn"))), ("angle", req(number("degrees, counter-clockwise")))],
            true,
        ),
        command(
            "object.scale",
            "Scale",
            "Scales the entities about `base` by `factor`.",
            vec![ids_of("the entities"), ("base", req(point("the fixed point"))), ("factor", req(number("above 0")))],
            true,
        ),
        command(
            "object.mirror",
            "Mirror",
            "Mirrors the entities across the line through `p1` and `p2`: answers the mirrored copies' {ids}; `erase: true` deletes the originals.",
            vec![
                ids_of("the entities"),
                ("p1", req(point("a point of the mirror line"))),
                ("p2", req(point("another point of it"))),
                ("erase", boolean("delete the originals (left out: false)")),
            ],
            true,
        ),
        command(
            "edit.duplicate",
            "Duplicate",
            "Copies the entities, moved by `delta` (left out: no displacement); answers the copies' {ids} in the order given.",
            vec![ids_of("the entities"), ("delta", vector("the copies' displacement (left out: none)"))],
            true,
        ),
        command(
            "object.offset",
            "Offset",
            "Makes a parallel copy of a line, arc, circle, ellipse or polyline at `distance` on the side of `side`; answers its {id}.",
            vec![("id", entity_id("the entity")), ("distance", req(number("above 0"))), ("side", req(point("a point on the side the copy goes")))],
            true,
        ),
        command(
            "object.break",
            "Break",
            "Removes the part of an entity between `p1` and `p2` (points on it); one point (`p2` left out) splits it there.",
            vec![
                ("id", entity_id("the entity")),
                ("p1", req(point("the first point on it"))),
                ("p2", point("the second point on it (left out: split at p1)")),
            ],
            true,
        ),
        command(
            "object.trim",
            "Trim",
            "Cuts the entity `id` back to its cutting edges, removing the part that holds `pick`; answers the pieces left {ids}. `edges` are the cutting edges (left out: every entity of its space); `edgeMode: \"extend\"` also cuts where an edge would meet it if extended (left out: \"none\").",
            vec![
                ("id", entity_id("the entity cut")),
                ("pick", req(point("a point on the part removed"))),
                (
                    "edges",
                    json!({ "type": "array", "items": { "type": "string" }, "description": "the cutting edges: `entity:…` ids (left out: every entity of its space)" }),
                ),
                ("edgeMode", words("whether an edge counts as extended (left out: none)", &["extend", "none"])),
            ],
            true,
        ),
        command(
            "object.extend",
            "Extend",
            "Lengthens the entity `id` at its end nearest `pick` to the nearest boundary edge. `edges` are the boundary edges (left out: every entity of its space); `edgeMode: \"extend\"` also reaches an edge's extension (left out: \"none\").",
            vec![
                ("id", entity_id("the entity lengthened")),
                ("pick", req(point("a point near the end that grows"))),
                (
                    "edges",
                    json!({ "type": "array", "items": { "type": "string" }, "description": "the boundary edges: `entity:…` ids (left out: every entity of its space)" }),
                ),
                ("edgeMode", words("whether an edge counts as extended (left out: none)", &["extend", "none"])),
            ],
            true,
        ),
        command(
            "object.fillet",
            "Fillet",
            "Rounds the corner of two lines, arcs or circles `id1` and `id2` with an arc of `radius` (0: a sharp corner); `p1` and `p2` are points on the parts kept. `trim: false` leaves the two as they are (left out: true, they are cut back to the arc). Answers the arc's {id} (null for radius 0).",
            vec![
                ("id1", entity_id("the first entity")),
                ("p1", req(point("a point on the part of the first kept"))),
                ("id2", entity_id("the second entity")),
                ("p2", req(point("a point on the part of the second kept"))),
                ("radius", req(number("the arc's radius, 0 or more"))),
                ("trim", boolean("cut the two back to the arc (left out: true)")),
            ],
            true,
        ),
        command(
            "object.chamfer",
            "Chamfer",
            "Bevels the corner of two lines `id1` and `id2` with a line `d1` from the corner along the first and `d2` along the second (left out: d1); `p1` and `p2` are points on the parts kept. `trim: false` leaves the two as they are (left out: true). Answers the bevel line's {id} (null when both distances are 0).",
            vec![
                ("id1", entity_id("the first line")),
                ("p1", req(point("a point on the part of the first kept"))),
                ("id2", entity_id("the second line")),
                ("p2", req(point("a point on the part of the second kept"))),
                ("d1", req(number("the distance from the corner along the first, 0 or more"))),
                ("d2", number("the distance along the second (left out: d1)")),
                ("trim", boolean("cut the two back to the bevel (left out: true)")),
            ],
            true,
        ),
        command(
            "object.join",
            "Join",
            "Joins touching lines, arcs and polylines into one; answers its {id}.",
            vec![ids_of("the entities, at least two")],
            true,
        ),
        command(
            "object.explode",
            "Explode",
            "Breaks block references, polylines, dimensions and the like into their parts; answers the parts' {ids}.",
            vec![ids_of("the entities")],
            true,
        ),
        command(
            "object.array",
            "Array",
            "Copies the entities in a pattern, one set of members per kind: rectangular {rows, cols, rowSpacing, colSpacing}; polar {center, count, angle? (degrees, left out: 360), rotate? (left out: true)}. Answers the copies' {ids}.",
            vec![
                ids_of("the entities"),
                ("kind", req(words("the pattern", &["rectangular", "polar"]))),
                ("rows", integer("rectangular: rows")),
                ("cols", integer("rectangular: columns")),
                ("rowSpacing", number("rectangular: distance between rows")),
                ("colSpacing", number("rectangular: distance between columns")),
                ("center", point("polar: the centre")),
                ("count", integer("polar: how many, the originals included")),
                ("angle", number("polar: the angle filled, degrees (left out: 360)")),
                ("rotate", boolean("polar: turn the copies (left out: true)")),
            ],
            true,
        ),
        command(
            "object.changeSpace",
            "Change space",
            "Moves the entities to another space, keeping their coordinates.",
            vec![ids_of("the entities"), ("layout", space("the space they go to"))],
            true,
        ),
        command("edit.delete", "Delete", "Deletes the entities.", vec![ids_of("the entities")], true),
        command("arrange.bringToFront", "Bring to front", "Draws the entities over the others.", vec![ids_of("the entities")], true),
        command("arrange.sendToBack", "Send to back", "Draws the entities under the others.", vec![ids_of("the entities")], true),
        command(
            "arrange.group",
            "Group",
            "Groups the entities; answers the group's {id} (`group:…`).",
            vec![ids_of("the entities"), ("name", text("its name (left out: an unnamed group)"))],
            true,
        ),
        command(
            "arrange.ungroup",
            "Ungroup",
            "Dissolves the groups `ids` (`group:…`), leaving their entities.",
            vec![("ids", req(json!({ "type": "array", "items": { "type": "string" }, "description": "`group:…` ids, as cad_inspect reads them" })))],
            true,
        ),
        // ---- layers ----
        command(
            "layer.add",
            "New layer",
            "Adds a layer; answers its {id}.",
            vec![
                ("name", req(text("its name"))),
                (
                    "color",
                    json!({ "type": "object", "x-khp-type": "kdm.Color", "description": "its colour, {\"index\": 1 to 255} or {\"rgb\": \"#RRGGBB\"} (left out: index 7)" }),
                ),
                ("linetype", record_id("its linetype (left out: \"linetype:Continuous\")", "linetype:")),
                (
                    "lineweight",
                    json!({ "type": "object", "description": "its lineweight, {\"default\": true} or {\"width\": 25} (left out: default)" }),
                ),
                ("on", boolean("shown (left out: true)")),
                ("frozen", boolean("frozen (left out: false)")),
                ("locked", boolean("locked (left out: false)")),
                ("plot", boolean("plotted (left out: true)")),
                ("description", text("its description")),
            ],
            true,
        ),
        command(
            "layer.set",
            "Set layer",
            "Changes a layer; `name` renames it (its id stays). A member left out keeps its value.",
            vec![
                ("id", req(record_id("the layer", "layer:"))),
                ("name", text("its new name")),
                ("color", json!({ "type": "object", "x-khp-type": "kdm.Color", "description": "{\"index\": 1 to 255} or {\"rgb\": \"#RRGGBB\"}" })),
                ("linetype", record_id("its linetype", "linetype:")),
                ("lineweight", json!({ "type": "object", "description": "{\"default\": true} or {\"width\": 25}" })),
                ("opacity", number("0.1 to 1, 1 opaque")),
                ("on", boolean("shown")),
                ("frozen", boolean("frozen")),
                ("locked", boolean("locked")),
                ("plot", boolean("plotted")),
                ("description", text("its description")),
            ],
            true,
        ),
        command(
            "layer.delete",
            "Delete layer",
            "Deletes an empty layer (not layer 0 or one in use).",
            vec![("id", req(record_id("the layer", "layer:")))],
            true,
        ),
        command(
            "layer.merge",
            "Merge layers",
            "Moves the entities of the layers `ids` onto `into`, then deletes those layers.",
            vec![
                ("ids", req(json!({ "type": "array", "items": { "type": "string" }, "description": "`layer:…` ids" }))),
                ("into", req(record_id("the layer they go to", "layer:"))),
            ],
            true,
        ),
        // ---- linetypes and styles ----
        command(
            "linetype.add",
            "Load linetype",
            "Loads a linetype from the kit's library by its name (as \"DASHED\", \"CENTER\", \"HIDDEN\"); answers its {id}.",
            vec![("name", req(text("the library linetype's name")))],
            true,
        ),
        command(
            "textStyle.add",
            "New text style",
            "Adds a text style; answers its {id}.",
            vec![
                ("name", req(text("its name"))),
                ("fontFamily", text("its font file or family (left out: txt)")),
                ("height", number("a fixed height, 0 for none (left out: 0)")),
                ("widthFactor", number("left out: 1")),
                ("oblique", number("degrees (left out: 0)")),
            ],
            true,
        ),
        command(
            "textStyle.set",
            "Set text style",
            "Changes a text style; `name` renames it (its id stays).",
            vec![
                ("id", req(record_id("the style", "textStyle:"))),
                ("name", text("its new name")),
                ("fontFamily", text("its font")),
                ("height", number("a fixed height, 0 for none")),
                ("widthFactor", number("width factor")),
                ("oblique", number("degrees")),
            ],
            true,
        ),
        command(
            "textStyle.delete",
            "Delete text style",
            "Deletes a text style that nothing uses (not Standard).",
            vec![("id", req(record_id("the style", "textStyle:")))],
            true,
        ),
        command(
            "dimensionStyle.add",
            "New dimension style",
            "Adds a dimension style, a copy of `from` (left out: Standard) with the members given; answers its {id}.",
            vec![
                ("name", req(text("its name"))),
                ("from", record_id("the style copied (left out: \"dimStyle:Standard\")", "dimStyle:")),
                ("textHeight", number("text height")),
                ("arrowSize", number("arrow size")),
                ("decimals", integer("decimal places of lengths")),
                ("scale", number("overall scale")),
                ("textStyle", record_id("its text style", "textStyle:")),
            ],
            true,
        ),
        command(
            "dimensionStyle.set",
            "Set dimension style",
            "Changes a dimension style; `name` renames it (its id stays).",
            vec![
                ("id", req(record_id("the style", "dimStyle:"))),
                ("name", text("its new name")),
                ("textHeight", number("text height")),
                ("arrowSize", number("arrow size")),
                ("decimals", integer("decimal places of lengths")),
                ("scale", number("overall scale")),
                ("textStyle", record_id("its text style", "textStyle:")),
            ],
            true,
        ),
        command(
            "dimensionStyle.delete",
            "Delete dimension style",
            "Deletes a dimension style that nothing uses (not Standard).",
            vec![("id", req(record_id("the style", "dimStyle:")))],
            true,
        ),
        // ---- blocks ----
        command(
            "block.add",
            "New block",
            "Makes a block of the entities `ids` with base point `base`; `keep`: delete (left out) removes them from the drawing, retain leaves them, convert puts a reference in their place. Answers its {id}.",
            vec![
                ("name", req(text("its name"))),
                ("base", req(point("its base point"))),
                ids_of("the entities it holds"),
                ("keep", words("what happens to the entities", &["delete", "retain", "convert"])),
            ],
            true,
        ),
        // ---- layouts, viewports, page ----
        command(
            "layout.add",
            "New layout",
            "Adds a paper-space layout without viewports; answers its {id}.",
            vec![("name", req(text("its name")))],
            true,
        ),
        command(
            "layout.rename",
            "Rename layout",
            "Renames a layout (its id stays).",
            vec![("id", req(record_id("the layout", "layout:"))), ("name", req(text("its new name")))],
            true,
        ),
        command("layout.delete", "Delete layout", "Deletes a layout and what it holds.", vec![("id", req(record_id("the layout", "layout:")))], true),
        command(
            "layout.duplicate",
            "Duplicate layout",
            "Copies a layout with what it holds; answers the copy's {id}.",
            vec![("id", req(record_id("the layout", "layout:"))), ("name", text("the copy's name (left out: a free name)"))],
            true,
        ),
        command(
            "plot.pageSetup",
            "Page setup",
            "Sets a layout's page; a member left out keeps its value. Sizes and margins in millimetres.",
            vec![
                ("layout", req(record_id("the layout", "layout:"))),
                ("paper", text("a paper name, as \"A4\", \"A3\", \"Letter\", \"ANSI B\"")),
                ("width", number("paper width, mm")),
                ("height", number("paper height, mm")),
                ("landscape", boolean("landscape")),
                ("margins", json!({ "type": "object", "description": "{left, top, right, bottom}, mm" })),
                ("scale", number("plot scale, paper units per drawing unit")),
                ("scaleToFit", boolean("fit the plot to the paper")),
                ("plotStyleTable", text("a plot style table, as \"monochrome.ctb\"")),
                ("lineweights", boolean("plot lineweights")),
            ],
            true,
        ),
        command(
            "viewport.add",
            "New viewport",
            "Adds a viewport to a layout's sheet, its corners at `p1` and `p2` (paper units), showing the extents of model space; answers its {id} (an `entity:…`).",
            vec![("layout", req(record_id("the layout", "layout:"))), ("p1", req(point("one corner"))), ("p2", req(point("the opposite corner")))],
            true,
        ),
        command(
            "viewport.set",
            "Set viewport",
            "Changes a viewport, by the members object.query reads: `scale` paper units per model unit, or `viewHeight` the model height shown (the same zoom: give one); `viewCenter` the model point at its middle; `frozenLayers` every layer hidden in it only. A member left out keeps its value.",
            vec![
                ("id", entity_id("the viewport")),
                ("scale", number("paper units per model unit")),
                ("viewCenter", point("the model point at its middle")),
                ("viewHeight", number("the model height shown")),
                ("locked", boolean("locked")),
                (
                    "frozenLayers",
                    json!({ "type": "array", "items": { "type": "string" }, "description": "`layer:…` ids: every layer hidden in this viewport ([] for none)" }),
                ),
            ],
            true,
        ),
        // ---- the drawing ----
        command(
            "file.setUnits",
            "Units",
            "Sets how lengths and angles are shown and the unit of the drawing; a member left out keeps its value.",
            vec![
                ("lengthFormat", words("lengths", LENGTH_FORMATS)),
                ("lengthPrecision", integer("decimal places of lengths, 0 to 8")),
                ("angleFormat", words("angles", ANGLE_FORMATS)),
                ("anglePrecision", integer("decimal places of angles, 0 to 8")),
                ("insertUnits", text("the drawing's unit: unitless, inches, feet, miles, millimeters, centimeters, meters, kilometers, …")),
            ],
            true,
        ),
        command(
            "file.setLimits",
            "Limits",
            "Sets the drawing's limits.",
            vec![("min", req(point("the lower left"))), ("max", req(point("the upper right")))],
            true,
        ),
        command(
            "file.properties",
            "Drawing properties",
            "Reads the drawing's facts and settings; `set` changes settings: {linetypeScale (the drawing's linetype scale), dimensionScale (the overall scale of dimensions), pointMode (how point objects are drawn: 0 a dot, 3 a cross, …), pointSize}. Answers {facts, settings, units, limits}: `settings` as `set` takes them, `units` as file.setUnits and `limits` as file.setLimits take them.",
            vec![("set", json!({ "type": "object", "description": "{linetypeScale?, dimensionScale?, pointMode?, pointSize?}" }))],
            // The default call reads. The host checks the presence of `set` before allowing a write.
            false,
        ),
        command(
            "file.audit",
            "Audit",
            "Checks the drawing; `fix: true` repairs what it can.",
            vec![("fix", boolean("repair (left out: false)"))],
            true,
        ),
        command(
            "file.purge",
            "Purge",
            "Deletes unused named records of `kind` (left out: all kinds).",
            vec![(
                "kind",
                words("which", &["all", "blocks", "dimStyles", "groups", "layers", "linetypes", "mleaderStyles", "tableStyles", "textStyles"]),
            )],
            true,
        ),
        // ---- reads that compute ----
        command(
            "object.query",
            "Query",
            "Lists entities with their members as object.set takes them, filtered by `layout` (left out: model space), `kind`, `layer` and `window` (two corners [{x, y}, {x, y}], those inside). Answers {count, returned, offset, entities, nextOffset?}: `count` entities match, `returned` of them are in this answer (at most `limit`, and as many as fit in one answer), and while more match `nextOffset` is the `offset` of the next page.",
            vec![
                ("layout", layout()),
                (
                    "kind",
                    text(
                        "a stored kind: line, circle, arc, ellipse, lwPolyline, polyline3d, spline, point, ray, xLine, text, mText, attDef, insert, dimension, leader, mLeader, hatch, solid, viewport, wipeout, table, …",
                    ),
                ),
                ("layer", record_id("only on this layer", "layer:")),
                (
                    "window",
                    json!({ "type": "array", "items": point("a corner"), "description": "two corners [{x, y}, {x, y}]: only entities inside" }),
                ),
                ("limit", integer("at most this many (left out: 200); fewer when they do not fit in one answer")),
                ("offset", integer("skip this many, `nextOffset` of the page before (left out: 0)")),
            ],
            false,
        ),
        command(
            "object.measure",
            "Measure",
            "Computes, without changing anything, one of: extents {extents: [ids]} → {extents: [{id, x, y, width, height}]}; distance {distance: [a, b]} (each an `entity:…` id or a point {x, y}) → {distance, from, to} (points {x, y}); intersections {intersections: [id, id]} → {points}.",
            vec![
                ("extents", json!({ "type": "array", "description": "`entity:…` ids" })),
                ("distance", json!({ "type": "array", "description": "[a, b]: each an `entity:…` id or a point {x, y}" })),
                ("intersections", json!({ "type": "array", "description": "two `entity:…` ids" })),
            ],
            false,
        ),
    ]
}

/// The offered command `id`, if an agent runs it.
pub fn find(id: &str) -> Option<Kept> {
    kept().into_iter().find(|k| k.id == id)
}

/// Whether `id` is an offered command (served through [`super::CALL`]).
pub fn is_kept(id: &str) -> bool {
    kept().iter().any(|k| k.id == id)
}
