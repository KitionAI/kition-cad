# Changelog

## Unreleased

## 0.2.2027010117

- Mirror and Grip Mirror keep the measurements of rotated linear dimensions and arc lengths.
- Scale changes a multileader’s arrowhead and landing line in proportion to its text or block.

- Write Block to a DWG tells the types and the number of the objects it leaves out, as Save does.
- Explode keeps the closing edge of a closed 3D polyline, including both endpoint elevations.
- Explode keeps the elevation of a lightweight polyline on the lines and arcs it produces.
- The commands `file.save`, `file.saveAs` and `file.bytes` tell of a drawing property that holds a point
  when they write a DXF, which has no text for it.
- Path Array by spacing no longer places an extra copy at the start of a closed path.

- Explode keeps literal backslashes, braces and percent signs in dimension text.
- `cad_create` takes no `size`, and refuses one: a drawing has no size of its own. It took a size and made the same file without it.

## 0.2.2026123007

- Who saved a DXF last, its revision, the base of its links and those of its times that are
  set stay in the DXF saved from it.
- A DWG written by the engine's native build has the title, subject, author, keywords, comments, custom
  properties and times of the drawing. Save and Save As tell what the DWG goes without of the
  properties, and which objects Kition CAD does not know, before they write the file.
- A drawing property set with `variable.set` is text, also when it is all digits.

## 0.2.2026122913

- Changes since 0.2.2026122801.

## 0.2.2026122821

- The text an agent gives a table's title, header and cells stays as written. Backslashes and braces in
  it were read as formatting codes. Cells are read as they show.
- The exact color set for new objects is there again when a DXF is opened again. The file had the
  nearest color number alone, and new lines were drawn in that.
- The title, subject, author, keywords, comments and custom properties of a DXF are in the DXF saved
  from it. They were left out, and nothing said so.
- Percent signs in plain text written by an agent stay as typed through a DXF save.
- Find and Replace use the words shown in table cells and keep their formatting.
- Typing `'zoom` or `'pan` during a command returns to the same prompt and point.
- Starting another command during the first one of a new drawing and cancelling it no longer adds an empty Undo step.
- A polyline made from a spline follows tight bends. Trim stops at the crossings beside the pick.
- A .kcad file keeps only relative paths for external references.
- Replace keeps the letters around a match when changing case changes the length of a word.

## 0.2.2026122801

- Comments stay on their objects and layouts when you reopen a DXF.
- Undo and Redo keep changes the host makes during or after a command.
- An agent can continue an edit when someone changes an unrelated object. If a text style
  comes into use before the agent deletes it, the agent is asked to check again.
- A `.kcad` that someone else saved while it is open brings the comments saved in it: a reply is there
  and is kept by the next save, and a comment on an object that file brings is on that object. Undoing
  a restored version whose comments differ leaves nothing to save. A comment written while the drawing
  is being saved, and one that came from someone else, are saved by the next save. Editing one comment
  of a thread waits for whoever is changing that thread, also for a person who may only comment.
- The last copy taken back with COPY's Undo is gone from the screen at once.
- An agent moves a comment thread to another place and deletes a comment, by the same rules as the
  person it works for: one who may only comment takes back their own comments alone.
- A font of the computer is offered and found by each of its names, also the one in another language.
- A drawing inserted too far out to be kept asks for the insertion point again, and an object that
  already uses one of its blocks or layers keeps them. A block reference scaled past what a number
  holds is refused.
- A picture above the drawing's folder (`../assets/logo.png`) keeps its path in a `.kcad`. A path that
  leaves the workspace reads as a file that is not there, as before. A relative path a DXF or DWG
  writes with backslashes is read with slashes, and is the same file before a save and after it.
- COPY takes the Undo and Array options its prompt offers: Undo takes back the last copy, Array makes
  evenly spaced copies. A command whose own Undo took back all of it leaves no empty undo step, and
  Redo still works after it.
- Undo in the middle of a command in a layout's viewport keeps the zoom made since the step it takes
  back.
- A spline is cut to within a tolerance where it bends, not at even steps along it. A corner or a bump
  between two near knots was missing from the drawing, the exports, the extents, the Midpoint snap, a
  trim and the hatch it bounds. Trim takes nothing but the part picked, also where two crossings are
  nearly in one place. A spline of a degree above 10, which only a damaged `.kcad` has, shows as the
  lines between its control points instead of taking minutes.
- Text in a DXF older than R2007 is read in the code page the file names, so Chinese, Japanese,
  Korean, Cyrillic, Greek and other text is right, and stays right when the drawing is saved. It was
  read as Latin text, and the first save wrote that. A character written as `\M+nXXXX` is read too,
  also where a long text is cut inside it, and a file that begins with a UTF-8 mark opens. A text that
  has the characters of such an escape itself keeps them through a save.
- A changed drawing is not saved over a DXF it does not hold all of: text in a code page Kition CAD
  does not know, or not valid in the one the file names, splines off the drawing plane, which show
  flat, a hatch with more curved edges than one can hold, and a table with more rows, columns or cells
  than one can hold. The editor says what it is as the
  drawing opens and offers Save as Kition Drawing, and Save As under another name works. A comment
  alone is saved as before, and the file keeps its bytes.
- Before the first save of a DXF another program wrote, the editor says what the save leaves out of
  that file: a later release, objects, dimension settings it has no field for (`DIMTOFL`, `DIMATFIT`),
  in styles and in the header, extended data, classes, the geometry of solids, the height of wipeouts.
  `cad_check` reports both as `cad.not-kept`.
- The arrowheads of dimension styles in a DXF older than R2000, which names their blocks, are shown
  and saved. Every arrow was the closed filled one, and the save dropped the names. In every release
  the arrow of one end counts only while the file says that the ends have their own.
- A wipeout whose image has more pixels than one, or whose boundary is two corners, is read where the
  file has it. One whose boundary is switched off hides all of its image.
- A hatch bounded by splines keeps those edges, and a leader the height of its points. One bounded by
  a clockwise part of an ellipse is on the right side of it.
- A drawing with a spline of many thousand fit points opens. Its curve was solved in memory that grew
  with the square of their count. It shows every turn: it was drawn and exported with 4000 straight
  pieces at most. Object snap, Trim and the measurements look at the pieces of two such curves that
  are near each other, not at every pair of them.
- Renaming a layer renames it in the lists of frozen and coloured layers of layout viewports, on the
  attributes of block references, in saved layer states and in the layers Layer Previous and
  Unisolate put back.
- An agent's move, rotation, scaling, mirroring, copy, array or deletion that would leave some of its
  entities as they are, because their layer is locked or their kind is only kept, names them and
  changes nothing. It answered `done`. A copy in place still copies every kind.
- Undo and Redo are offered only while they change something. In a long session they were offered past
  the last hundred steps and did nothing, and so was Redo after an agent had changed the drawing.
- Comment threads stay when a change is refused and the drawing goes on from a new state. Until then
  Undo goes back only as far as it takes nobody else's edits with it.
- What an agent or a colleague does while a command runs stays when the command is refused, for a
  locked layer or coordinates too large, or fails: only its own edits go back. The whole drawing went
  back to the start of the command. A command that drew nothing meanwhile leaves no Undo step, and the
  Undo option inside Trim, Extend, Offset, Fillet, Chamfer, Lengthen, Edit Polyline, Edit Spline and
  Edit Text keeps what others did.
- A command that is refused ends, and says when something it drew stays. A change made from a panel
  in the middle of a command is an Undo step of its own, and so is what the command drew before it:
  one Undo took back both.
- The text an agent gives a paragraph, a leader, a multileader or a dimension is plain text, and so is
  what it reads. A backslash or a brace was read as an MTEXT formatting code, so `D:\Plans\Level {A}`
  lost letters and braces and broke into two lines. New text for a paragraph with fonts, colours or
  heights of its own keeps them on the part that stays. An escaped backslash before a `P` no longer
  breaks the line in the editor's text box and Properties panel, nor in the size a selection window
  and the drawing's extents go by.
- Find and Replace search multiline text, leaders and dimension texts as they show, and leave their
  formatting as it is. They searched the stored codes: a path was not found, and the name of a font
  could be replaced. A `\X` in a dimension's text starts a new line; the text after it was lost.
- The check no longer calls a text that shows `\~` empty and offers to delete it.
- `¹`, `²`, `³`, `×` and `µ` are characters of the drafting font, so a room area (`23.3 m²`) is in one
  font. They came from another font, or were boxes where none was at hand.

## 0.2.2026122601

- The editor draws Chinese, Japanese, Korean and Russian text. It had only the kit's drafting font, so every such character was a box. The fonts (Inter, Droid Sans Fallback, Nanum Gothic) are files the kit brings (`resources.lock.json`), in neither of its packages, and a drawing loads only those its text needs. The `kition-cad` executable uses the same files, so exports and previews match the editor.
- Text styles use the fonts of the computer when the program that runs the kit lends them, also when a style names a font by its file, such as `simkai.ttf`.
- A host's steps through the tools (`origin: "system"`) take the parameters and ids `cad_commands` lists, on a file that is open too, and answer the same ids. The kit read them as its editor's own calls and refused what the guide shows, such as `layer.add`.
- An agent's comment in a drawing that is open names its entities and space by the ids `cad_inspect` gives (`entity:1A`), as on a closed one. It was refused as no entity.
- The summary of a drawing says what is in it (`120 entities, 4 layers`, or `empty`). It was the size of the picture.
- The Layers panel shows a layer's colour as its swatch, with the name in the tooltip and the list. The
  drop-down was so narrow that it showed the first letter of the name.

## 0.2.7

- An agent can add text, a dimension or a leader to a drawing you have open. With the `basis` its
  tools ask for, such a call failed with an internal error, because the open page answered with the
  drawing's own keys (`textstyle:Standard`) instead of the ids the tools use (`textStyle:Standard`).
- A comment an agent adds to a `.dxf` without changing the drawing is kept. The answer said it was
  saved, and the comment was gone in the next session. The comment is something to save now, a reply,
  a resolve and a delete too; the `.dxf` keeps its bytes and the threads go into the comments part
  beside it.
- A drawing opened again on a busy machine shows the view you left. It could open fitted to the window
  instead, and that view was then kept.
- `kit.json` claims conformance level `agent-ready`: the expected previews in `conformance/expected/`
  are the ones `cad_inspect` answers.
- `cad_check` and `file.audit` report what was damaged in the file and repaired when it was opened,
  until a save writes the repair. `file.audit {fix: true}` saves it.
- `file.audit` answers its report to an agent, and writes nothing without `fix` or when nothing is
  wrong.
- Objects on a layer their file does not define keep it: opening the file creates the layer under
  its name instead of putting them on layer 0.
- An Escape pressed on the canvas right after a click no longer clears a command typed quickly
  after it: the editor answered the click first and then gave the Escape to the command line.
- A prompt's options listed beside the cursor (Down Arrow) can be picked with the mouse. The list hid
  as the pointer came onto it, so a click made without haste missed it, and could draw a point
  under it instead.
- A `.kcad` whose `content.json` is a host's snapshot (it holds a `version`) is refused as `damaged`.
- `object.query` answers as many entities as fit in one answer of the tools, counts them in
  `returned`, and gives `nextOffset` while more match. Before, a long answer was cut and `returned`
  still counted what was cut away.
- What a refused command names instead is a thing to use, or "nothing" with the reason, and only
  commands an agent is offered.
- `object.changeSpace` no longer describes its required `layout` as one that can be left out.
- `cad_check` and `cad_inspect` list a stored value the schema does not allow as the warning
  `cad.invalid-value`, with its object, what is stored and what is expected; the file still opens
  and saves the same bytes. A tool call with an argument the tool does not have is refused.

## 0.2.6

- A `.dxf` carries no Kition identity: no save writes the XRECORD `KITION_CAD_DOCUMENT` any more,
  and one an older build wrote is not read (a save drops it). `file.identity` answers none for a
  `.dxf` and `file.fork` copies it unchanged; a `.kcad` keeps its document id as before.
- A drawing's comments in a `.dxf` live in the document's comments part (`comments.json`):
  `kit.json` declares `.dxf` in `collaboration.comments.home`, and the engine takes the part in
  once the drawing opened (`reconcileComments`).
- Comments keep the people they mention (`Comment.mentions`, `kdm.CommentMentions`).
- One comment permission rule by the person's role (KitCommon CM-C12): the editor sets the role
  (`setCommentRole`) and every comment command runs with it.

## 0.2.5

- Changes since 0.2.4.

## 0.2.4

- Changes since 0.2.3.

## 0.2.3

- Comment navigation resolves the current anchor and cycles through open threads with a surviving location.
- The manifest declares KHP 202612. The document format is unchanged.
- Activate a comment with Enter or a double-click to return to its drawing space and locate its pin.

## 0.2.2

- The editor uses Kition SDK 0.2.2. Agents use the same commands and data types in the editor and in headless sessions.

## 0.2.0

- Version 0.2.0: Kition's vocabulary unification is an incompatible change, so every Kition
  package moves from 0.1.x to 0.2.0 together. Protocol and format versions stay 1.
- Raster images (K5): the replica and a `.kcad` keep only a workspace-relative image path; an
  absolute one stays only in the DXF it was read from. The development page's file picker takes
  `.kcad` and `.dxf`, no longer `.dwg`, which Kition does not open (K10).
- Comments (K6): threads on entities or at a point of model space or a layout (`comment.list`,
  `add`, `reply`, `edit`, `resolve`, `move`, `delete`), the frame's comments panel and pins on the
  canvas that follow their entity; a thread's commands hold `thread:<id>` with the comment
  permission. Comments are not part of undo: Undo takes back drawing changes only. A `.kcad` keeps
  them, a DXF has none.
- A DXF names the Kition document it is (K4): every save writes the document id into an XRECORD
  `KITION_CAD_DOCUMENT` of the named object dictionary, and opening a DXF that carries one makes
  the replica under that id, so a copied or renamed file is still the same document.
  `file.identity` reads it, `file.fork` writes a new one; a DXF another program wrote carries none.
- Entities of types Kition CAD doesn't model (3D solids, regions, multilines, tolerances, …) are
  written back to the DXF with the tags they were read with (K3); saving no longer reports them
  (a DWG save, which can't keep them, still does).
- The person's view (the space shown and the camera) is kept by the host, never in the file, and
  comes back when the drawing opens again (K7).
- Kition CAD's own file, `.kcad` (K2): new drawings are `.kcad`, a ZIP of `mimetype`, `meta.json`
  (the document id) and `content.json` (the drawing's KDM content: its state with its object ids,
  no history); entries this build does not know are written back; a `.kcad` naming another
  document than its content, or cut, is refused. `file.identity` reads its document id. DXF stays
  the exchange format, opened and saved in place; with one open, File › Save as Kition Drawing…
  writes a `.kcad` beside it and opens it.
- Co-editing leases: every object a step's trial run writes is leased (the drawing's header and
  parametric settings, and objects no scene row names, included); a step whose trial run fails is
  refused and told; a lease held since a press, a command's first step or a dialog is confirmed
  before the step writes; a refusal says whether someone holds the object or the other editors
  cannot be reached (L1, L2, L4).
- The editor follows the frame redesign (C-UI1..8): Undo and Redo drawn once (Classic's history
  group, or the Edit panel in Menus); an icon of its own on every command of a tab, on every File
  row and on every row of the drawing's, the layout tabs' and the command's right-click menus;
  the Modify panel names its edits (Edit Attribute..., Edit Polyline, Edit Spline) and Dimension's
  Center Text is 居中 in Chinese; autosave on; a layer's linetype shows whole; the drawing takes
  the keyboard without a focus ring.

## 0.1.0

The first public version of Kition CAD.
