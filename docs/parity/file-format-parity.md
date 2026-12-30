# File-format parity

Every format AutoCAD reads or writes, with Kition CAD's support, fidelity and tests. Work
items are in [gaps.md](../gaps.md); each feature's status is in
[target-app-parity.md](target-app-parity.md).

**Headline (estimated):** file formats ≈ **30%** of AutoCAD's. Opening the commonest 2D DXF/DWG
drawings works; entities Kition CAD doesn't model are written back to DXF with their own tags, but
objects it doesn't model are dropped, a DXF is always written as R2000 and a DWG as 2004, and no test
uses a real third-party file.

## Sources

- Kition CAD: read from `crates/formats/dxf`, `crates/formats/io` (`dxf_read.rs`, `dxf_write.rs`, `pdf.rs`,
  `svg.rs`, `tests.rs`) and `crates/formats/dwg`, without running them.
- AutoCAD: the formats in its Open/Save As/Import/Export/Attach/Plot dialogs, from Autodesk's
  published documentation.
- No AutoCAD-produced file is committed or used as a fixture. Real-file tests
  (`crates/formats/io/tests/fidelity.rs`) read a local corpus named by `KITION_CAD_CORPUS` and
  skip when it is unset.

## DWG, version by version

AutoCAD opens every DWG version from R2.0 onward and saves 2018 (AC1032, still the current
DWG format), 2013, 2010, 2007, 2004, 2000 and R14. Kition CAD reads DWG by converting it to DXF
with the `acadrust` crate and reading that DXF; it saves by writing its own R2000 DXF and
converting it to a DWG of 2004.

| DWG version | Code | AutoCAD | Kition CAD read | Kition CAD write | Tested how |
|---|---|---|---|---|---|
| R1.0–R2.6, R9, R10, R11/R12 | MC0.0–AC1009 | read | **no** (`is_dwg` accepts only `AC10xx` magic; acadrust doesn't target pre-R13) | no | — |
| R13 | AC1012 | read | acadrust claims support; untested | no | none |
| R14 | AC1014 | read, write | acadrust claims support; untested | **no** | none |
| 2000–2002 | AC1015 | read, write | via bridge; untested | no | none |
| 2004–2006 | AC1018 | read, write | yes via bridge | **yes, always this version** | synthetic round trips (`dwg_roundtrip_keeps_non_ascii_text`, `dwg_roundtrip_keeps_extension_data`) |
| 2007–2009 | AC1021 | read, write | via bridge; untested | no | none |
| 2010–2012 | AC1024 | read, write | via bridge | no | one synthetic file (`ac1024_dwg_with_many_entities_opens`, made by rewriting `$ACADVER`) |
| 2013–2017 | AC1027 | read, write | via bridge; untested | no | none |
| 2018–2027 | AC1032 | read, write (default) | via bridge; untested on real files | no | none |
| Web build | — | — | **no** (error: "save as DXF") | no | — |

Everything lost in the DXF read/write paths below is also lost through DWG, plus whatever
`acadrust`'s own DXF output omits (proxy objects, ACIS data, custom objects: not measured). A
10 MB DWG can fail after about two minutes; size limits stop runaway conversions early, but
throughput is the open problem. **DWG ≈ 30% read, ≈ 15% write.**

## DXF, version by version

| DXF version | AutoCAD | Kition CAD read | Kition CAD write |
|---|---|---|---|
| R12 (AC1009), ASCII | read, write | yes: no version gating; old-style POLYLINE/VERTEX read (polyface meshes flattened to 3D polylines) | **no** |
| R12 binary | read, write | **no** (binary parser expects R13+ 2-byte group codes) | no |
| R13–R2018, ASCII | read, write each of 2000/2004/2007/2010/2013/2018 | yes, one reader for all versions | **R2000 (AC1015) only** |
| R13–R2018, binary | read, write | yes | **no** (ASCII only) |
| Code pages (`$DWGCODEPAGE`, ANSI_874/932/936/949/950/125x) | yes | yes; a file in another page opens and is not saved over | writes `\U+` escapes, which is correct |
| `\U+`/`\M+` escapes | yes | yes; `\M+4` (Johab) stays as it is written | `\U+` yes |

### DXF content: read and write by object type

| Content | Read | Write | Notes |
|---|---|---|---|
| LINE, POINT, CIRCLE, ARC, ELLIPSE, LWPOLYLINE (widths, bulges, elevation), SPLINE, RAY, XLINE | yes | yes | round-trip tests |
| POLYLINE 2D/3D | yes | yes (as LWPOLYLINE / 3D POLYLINE) | polyface and polygon meshes flattened: lossy |
| TEXT, MTEXT, ATTDEF, INSERT + ATTRIB | yes | yes | ATTDEF prompt kept |
| DIMENSION (all 7 kinds) | yes | yes, with anonymous `*D` blocks | `*D` blocks duplicate on re-save (known); DIMASSOC objects written |
| LEADER | yes | yes | |
| MULTILEADER | **no** (becomes Unknown) | read ones written back with their tags (DXF); our MLeaders are written as LEADER + MTEXT | MULTILEADER is AutoCAD's default leader since 2008 |
| HATCH pattern / solid | yes | yes | |
| HATCH gradient | yes | yes | |
| SOLID, TRACE, 3DFACE | yes | yes | |
| ACAD_TABLE | yes | yes (entity + block) | |
| VIEWPORT | yes | yes; frozen-layer lists kept | VP layer colour overrides lost |
| IMAGE | partial (no IMAGEDEF, so the file path is empty) | **dropped** | |
| WIPEOUT | yes | yes | |
| MLINE, REGION, 3DSOLID, BODY, SURFACE, MESH, TOLERANCE, SHAPE, HELIX, UNDERLAY, OLE2FRAME, LIGHT, CAMERA, SECTION, POINTCLOUD, proxy entities | kept as Unknown (raw tags) | DXF: written back with their tags (handle kept, owner the current space, reactors and extension dictionaries left out); DWG: **dropped**, and the save lists them | the objects they point to (styles, ACIS data of R2007+ files) are not written |
| Header variables | all read | those the kit uses, the drawing properties (title, subject, author, keywords, comments, last saved by, revision, link base, custom) and those of the times that are set | of a DWG of 2004 or later the custom properties are read up to the first that has neither a name nor a value, 256 at most; a DWG written has 65534 bytes of a property and 256 custom ones; of a property read back from a DWG, a line break is `^J` and a caret with a space is the caret |
| Tables: LAYER (+ transparency, description), LTYPE, STYLE, DIMSTYLE, BLOCK_RECORD | yes | yes | |
| Tables: VPORT, VIEW, UCS, APPID | **not read** | VPORT one record; VIEW and UCS empty; APPID yes | named views and UCSs lost |
| Objects: LAYOUT, DICTIONARY, XRECORD, TABLESTYLE, DIMASSOC | yes | yes | |
| Objects: GROUP, MLINESTYLE, MLEADERSTYLE, IMAGEDEF, SCALE, VISUALSTYLE, PLOTSETTINGS, materials, field objects | ignored | not written (ACAD_GROUP empty) | groups lost |
| Foreign xdata, extension dictionaries, reactors | **not kept** | — | third-party application data lost |
| Handles and owners | regenerated | consistent | handles change on every save |

**DXF ≈ 50% read, ≈ 30% write** (estimated; weights: common 2D entities 50%, annotation objects
20%, tables/objects 15%, foreign data preservation 15%).

## Other formats

| Format | AutoCAD | Kition CAD |
|---|---|---|
| DWT templates | open, save | no (no template support) |
| DWS standards | open, save, CHECKSTANDARDS | no |
| PDF output (PLOT, EXPORTPDF) | multi-sheet, layers, searchable text, hyperlinks | vector PDF 1.4, one page, lineweights; **no font objects** (text is strokes), no layers (OCG), no multi-sheet |
| PDF import (PDFIMPORT) and PDF underlays (PDFATTACH) | yes | no |
| Raster images attach (PNG, JPEG, TIFF, BMP …) | yes | IMAGE entity exists, no attach/loading/display path |
| PNG / JPEG / BMP / TIFF export | PNGOUT, JPGOUT, BMPOUT, TIFOUT | PNG; SVG too (AutoCAD doesn't export SVG) |
| DWF/DWFx export, DWF underlay | yes | no |
| DGN import/export/underlay | yes | no (needs a public spec; maintainer decision) |
| WMF, EPS, ACIS SAT, STL, FBX, IGES/STEP (Windows), 3DS | various | no; most are 3D and wait for 3D modelling |
| SHX fonts (`.shx`, big fonts) | read | **not parsed**: our stroke font or FONTALT stands in, so text metrics differ from AutoCAD |
| Linetype (`.lin`) and hatch pattern (`.pat`) files | load user files | own built-in library only; user files can't be loaded |
| Plot styles (`.ctb`, `.stb`), plotter configs (`.pc3`), `.pmp` | yes | plot style tables in our own JSON format ([plot-styles.md](../features/plot-styles.md)) and kept in the drawing; binary `.ctb`/`.stb` not read (no public spec); no `.pc3`/`.pmp` |
| Scripts (`.scr`) | SCRIPT | no: agents send command steps as JSON through the headless kit's `cad_run`; no SCRIPT command reading a `.scr` file |
| Aliases (`.pgp`), CUI(x), workspaces | yes | no |
| AutoLISP (`.lsp`, `.fas`, `.vlx`), `.dll`/`.arx` plug-ins | yes | no |
| Data extraction (`.csv`, `.xls`) and data links | yes | no |
| eTransmit (`.zip` packages) | yes | no |

## Tests

`crates/formats/io/src/tests.rs` has 56 tests (round trips of entities, styles, associativity, tables,
constraints, non-ASCII text, DWG round trips, hostile input). **All inputs are synthetic**:
inline strings or our own writer's output. No test opens a file made by another program, and no
external validator runs in CI. The next step is
a licensed real-file corpus with an open → save → re-open → compare test per file.
