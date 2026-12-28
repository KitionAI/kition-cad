<div align="center">

# Kition CAD

**Kition CAD: a 2D CAD editor for .dxf drawings, for people and AI agents**

Layers · Blocks · Dimensions · Move, copy, rotate and mirror · PDF, SVG and PNG export · Tools for agents

[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-5645d4)](LICENSE)
[![npm: @kition/sdk](https://img.shields.io/npm/v/@kition/sdk?label=%40kition%2Fsdk&color=5645d4)](https://www.npmjs.com/package/@kition/sdk)
[![KHP 202612](https://img.shields.io/badge/KHP-202612-5645d4)](https://github.com/kitharness/kitharness)
[![Engine: Rust](https://img.shields.io/badge/engine-Rust%20%2B%20WebAssembly-5645d4)](bindings/wasm)

[Use it in Kition](https://kition.ai) · [Embed it](#embed-it-in-your-app) · [Give it to your agent](#give-it-to-your-agent) · [Showcase](https://github.com/KitionAI/kition-showcase/tree/main/cad) · [Developer docs](https://developer.kition.ai) · [KHP](https://github.com/kitharness/kitharness)

</div>

A drawing usually lives in one desktop program on one machine. Colleagues mark up a PDF, and you
redraw every comment by hand. An AI assistant can tell you which wall to move, but it cannot open
the `.dxf` and move it.

CAD puts a 2D drafting editor in a browser tab, on plain `.dxf` files. You draw from the ribbon,
with the pointer, or by typing a command and its coordinates. The same engine runs headless for an
AI agent: it reads the drawing, draws and edits with the editor's own commands, and runs the same
check. An agent's write names the revision it read, so a change that rests on something you have
since edited is refused instead of written over yours.

<img src="assets/readme/hero.png" alt="The CAD editor on a single-line diagram of a house's lighting and socket circuits, with the Home ribbon, the Layers panel and the command line." width="100%" />

## What it does

### Why CAD

- **Your drawing stays a `.dxf`.** Lines, polylines, circles, arcs, text, layers, blocks and
  dimensions are written to DXF and read back the same; a save-and-reopen test proves each.
- **Draw with the pointer or the keyboard.** Pick a tool on the ribbon and click, or type the
  command and its points. The prompt says what comes next, and the drawing previews the result
  before you click.
- **Layers and blocks keep a sheet in order.** Give each layer its colour, make one current, turn
  one off or freeze it. A symbol drawn once as a block appears wherever it is inserted.
- **Dimensions and edits as a drafter expects.** Linear, aligned and radius dimensions. Move, copy,
  rotate, scale and mirror; polar arrays and hatches.
- **Your agent drafts on the same drawing.** An AI agent reads the layers and blocks, measures,
  draws and edits with the editor's commands, and fixes what the check reports. It can work in a
  draft that you review before anything changes.
- **Share what you drew.** Export the drawing as a PDF, an SVG or a PNG, framed to its extents.

### See it

<table>
<tr>
<td width="50%"><img src="assets/readme/see-1.png" alt="Three luminaires of lighting circuit C1 selected with a window, each a LAMP block with its ID label, and the Properties panel reading 3 selected, Block Reference." /><br /><b>Blocks</b>: every luminaire is the one block LAMP with its own ID; select some and Properties says what they are.</td>
<td width="50%"><img src="assets/readme/see-2.png" alt="The circuit diagram with its Text layer frozen so the labels are hidden, and the Layers panel showing Wires current, Text frozen and Frame locked." /><br /><b>Layers</b>: freeze the Text layer and every label leaves the view; Wires is current and Frame is locked.</td>
</tr>
<tr>
<td width="50%"><img src="assets/readme/see-3.png" alt="An office floor plan with a 4200 linear dimension being placed beside the meeting room, and the command line asking for the dimension line location." /><br /><b>Dimensions</b>: type <code>dimlinear</code> and two corners at the command line, then place the line with the pointer.</td>
<td width="50%"><img src="assets/readme/see-4.png" alt="A workstation block selected in the office plan and a copy of it following the pointer to an empty spot, with the command line asking for the second point." /><br /><b>Copy</b>: select a workstation, give a base point, and the copy follows the pointer until you click.</td>
</tr>
</table>

### Made with CAD

<table>
<tr>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/cad/two-bedroom-apartment-plan"><img src="assets/readme/made-1.png" alt="A two-bedroom apartment floor plan at 1:50 with solid walls, door swings, furniture, room areas and dimensions." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/cad/spur-gear-m4-z24"><img src="assets/readme/made-2.png" alt="An involute spur gear with 24 teeth, its pitch circle, a keyed bore and a gear data table." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/cad/garden-house-site-plan"><img src="assets/readme/made-3.png" alt="A site plan for a garden house with the plot boundary, a hatched house, drive and terrace, trees, contours and a north arrow." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/cad/office-car-park-layout"><img src="assets/readme/made-4.png" alt="A staff car park with 24 bays in two rows, two hatched accessible bays, aisle arrows and dimensions." /></a></td>
</tr>
</table>

Every sample is built with CAD's own commands. [See all of them](https://github.com/KitionAI/kition-showcase/tree/main/cad).

### Formats

| Opens | Creates | Exports |
| --- | --- | --- |
| `.kcad`, `.dxf` | `.dxf`, `.kcad` | `.pdf`, `.svg`, `.png` |

## Quick start

### Use it in Kition

Create a drawing in Kition (a `.dxf`) or open a `.dxf` or `.kcad` (CAD's own file), and it opens in this editor. Kition's agent works on the same
drawing, with the same commands. [Download Kition](https://github.com/KitionAI/kition/releases/latest).

### Embed it in your app

CAD's editor is a static package you host yourself, mounted into your page with
[`@kition/sdk/embed`](https://www.npmjs.com/package/@kition/sdk). Get the editor package from npm,
`@kition/cad` (`npm pack @kition/cad`), and serve its `cad-ui/` folder as static files
on its own origin, with the headers in the
[embed reference](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/reference/embed.md).
Then install the SDK (`npm install @kition/sdk`) and mount the editor:

```ts
import { KitionEmbed } from '@kition/sdk/embed'

const editor = await KitionEmbed.mount(document.getElementById('cad')!, {
  kit: { id: 'kit.cad', url: 'https://kits.example.com/cad-ui/' },       // the package you host
  file: { id: 'ground-floor', name: 'Ground floor.dxf' },
  storage: {
    read: async (id) => api.read(id),                                     // { bytes, version }
    write: async (id, bytes, { expectedVersion }) => api.write(id, bytes, expectedVersion), // refuse a stale version
    create: async (name, bytes) => api.create(name, bytes),              // exports (PDF, SVG, PNG) become new files
  },
})
```

Every save carries the version it read, so an edit made elsewhere is never written over. The
[embed guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/embed.md) adds people and
permissions, co-editing, and an agent working in the open editor.

### Give it to your agent

The engine also runs headless, and `kition`, the Kition SDK's command line, serves it as MCP tools
(`cad_inspect`, `cad_run`, `cad_check`, ...) on a folder of drawings, for any MCP client. Nothing is
compiled: you need neither Rust nor the Kition app. Install `kition`, then connect your agent in the
folder:

```sh
npm install -g @kition/cli        # Node.js 20 or later; gives the kition command
kition agent add claude           # or codex, cursor: registers kition's MCP server
```

Without installing it:
`claude mcp add kition -- npx -y @kition/cli mcp --workspace "$PWD"`. Without Node.js, install
`kition` with `curl -fsSL https://unpkg.com/@kition/cli/dist/install.sh | sh`
(Windows: `irm https://unpkg.com/@kition/cli/dist/install.ps1 | iex`)
and run the same `kition agent add`.

`kition` holds no kit. The first time the agent opens a `.dxf` file, through the `kit_inspect` tool
the server offers until CAD is installed, `kition` downloads CAD's headless executable into
`~/.kition/kits` and the cad tools appear. `kition kit install cad` downloads it ahead of time, and
`kition kit upgrade` moves it to the newest version. Claude Desktop, Cursor, Codex and the other
commands are in the SDK's
[agent guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/agent.md#connect-your-agent)
and [`kition` guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/cli.md). To run a
build of your own (working on the kit itself), see
[docs/development.md](docs/development.md#run-the-headless-kit-for-an-agent).

A real session on a copy of the circuit diagram above, trimmed:

```text
> cad_inspect {"path":"circuits.dxf"}
Opened `circuits.dxf`: 1307 × 924
{…,"details":{"blocks":[…,{"entities":4,"id":"block:LAMP","name":"LAMP"},{"entities":4,"id":"block:SOCKET","name":"SOCKET"},…],…,
  "layers":[…,{…,"entities":27,…,"id":"layer:Wires",…},{…,"entities":23,…,"id":"layer:Symbols",…},…],
  "layouts":[{"entities":68,"id":"layout:model","name":"Model"},…],…},…,"revision":"yda0",…}

> cad_run {"path":"circuits.dxf","basis":"yda0","steps":[
    {"command":"object.query","params":{"window":[{"x":140,"y":110},{"x":270,"y":140}]}}]}
Ran 1 commands on `circuits.dxf` (saved): 1307 × 924 Changes: no object changed.
{…,"completed":[{"changed":false,"command":"object.query","result":{"count":5,"entities":[…,
  {"at":{"x":172.0,"y":123.0,"z":0.0},"attribs":[{…,"tag":"ID","text":{…,"value":"L5",…}}],"block":"block:LAMP",…},
  {…,"at":{"x":184.0,"y":133.5},…,"id":"entity:E76C300000039","kind":"text",…,"text":"C2  Lighting, first floor",…}],…}}],…}

> cad_run {"path":"circuits.dxf","basis":"yda0","steps":[
    {"command":"object.move","params":{"ids":["entity:E76C300000039"],"delta":{"x":24,"y":0}}},
    {"command":"line.add","params":{"start":{"x":172,"y":135},"end":{"x":196,"y":135},"layer":"layer:Wires"}},
    {"command":"line.add","params":{"start":{"x":196,"y":135},"end":{"x":196,"y":127},"layer":"layer:Wires"}},
    {"command":"block.insert","params":{"block":"block:LAMP","at":{"x":196,"y":123},"attribs":{"ID":"L6"},"layer":"layer:Symbols"}},
    {"command":"object.query","params":{"kind":"insert","window":[{"x":140,"y":110},{"x":270,"y":140}]}}]}
Ran 5 commands on `circuits.dxf` (saved): 1307 × 924 Changes: objects 3 created, 1 changed.
{"changes":{"changed":[{"edits":[{"after":208,"before":184,"field":"kind.insert.x"}],…,"id":"entity:E76C300000039","type":"Entity"}],
  "created":[…,{…,"id":"entity:2212B00000002","type":"Entity"}],…},
  "completed":[{"command":"object.move","result":{"done":true}},…,{"command":"block.insert","result":{"id":"entity:2212B00000002"}},
    {"changed":false,"command":"object.query","result":{"count":3,"entities":[…,{"at":{"x":196.0,"y":123.0,"z":0.0},
      "attribs":[{…,"tag":"ID","text":{…,"value":"L6",…}}],"block":"block:LAMP",…}],…}}],
  "diagnostics":{"new":[],"resolved":[]},…,"revision":"yda1","saved":true}

> cad_check {"path":"circuits.dxf"}
Checked `circuits.dxf`: the kit found nothing wrong.
{"diagnostics":[]}
```

The agent read the diagram's blocks and layers and what stands at the end of the first-floor circuit
C2, then added a sixth luminaire, L6, to it: it moved the circuit's label out of the way, drew the
wire on the Wires layer, inserted the LAMP block with its ID on the Symbols layer, and counted three
LAMP references on the circuit, L4 to L6. The check found nothing wrong. The agent's guide is
[agent/guide.md](agent/guide.md).

## Maturity

Version 0.2.2026122821 · KHP 202612, conformance level `agent-ready`.

| Works today | Partly there | Not yet |
| --- | --- | --- |
| Lines, polylines, circles, arcs, rectangles and text | Typed commands: some prompt options are not there yet | `.dwg` files |
| Layers with colours, the current layer, frozen layers | Object snaps, ortho and polar tracking | External references, a block editor and dynamic blocks |
| Linear, aligned and radius dimensions | Blocks: an agent defines and inserts them; in the editor you select and edit them | 3D |
| Move, copy, rotate, scale, mirror, polar arrays and hatches | Layouts, viewports, page setup and plotting | |
| Export to PDF, SVG and PNG; an agent that reads, edits and checks the drawing | Dimension styles, leaders and tables | |

Known gaps: [docs/gaps.md](docs/gaps.md). What's next: [docs/roadmap.md](docs/roadmap.md).

## Build and contribute

Build and test instructions are in [docs/development.md](docs/development.md). Read
[CONTRIBUTING.md](.github/CONTRIBUTING.md) before opening a pull request, and ask questions in
[Discussions](https://github.com/KitionAI/kition/discussions) or on [Discord](https://discord.gg/xKu4UZp3q8).

<!-- kition-family:begin (generated by kition-base from templates/community/repositories.json, its family; edit the data there, not this text) -->
## The Kition family

Kition is the open pro suite for AI: 16 kits, editors that people and AI agents use on the same files, and the products around them ([all repositories](https://github.com/KitionAI)).

| Product | What it is | Links |
| --- | --- | --- |
| Kition Desktop | The open pro suite for AI: 16 editors and an agent in one desktop app | [GitHub](https://github.com/KitionAI/kition) · [kition.ai](https://kition.ai) |
| Kition Showcase | Sample files for every kit | [GitHub](https://github.com/KitionAI/kition-showcase) · [kition.ai/showcase](https://kition.ai/showcase) |
| Kition SDK | Put Kition's editors in your product, and give the same files to your AI agent | [GitHub](https://github.com/KitionAI/kition-sdk) · [developer.kition.ai](https://developer.kition.ai) |
| `kition` command line | Install kits on demand and run them for your agent: `npx @kition/cli` | [developer.kition.ai](https://developer.kition.ai) · [Guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/cli.md) |
| Kition One | A self-hosted team workspace built on Kition's kits, with real-time co-editing; in development | [one.kition.ai](https://one.kition.ai) |
| Kit Harness Protocol (KHP) | The open protocol by which an AI agent uses a kit | [GitHub](https://github.com/kitharness/kitharness) · [kitharness.org](https://kitharness.org) |
| Kition Base | What Kition's kits are built on: the engine contract, the data model, the protocols and the editor | [GitHub](https://github.com/KitionPkg/kition-base) |
| Kition Tessera | The design system for kits | [GitHub](https://github.com/KitionAI/kition-tessera) · [tessera.kition.ai](https://tessera.kition.ai) |
| Kition Universe | A 3D map of the kits and what they make | [GitHub](https://github.com/KitionAI/kition-universe) · [universe.kition.ai](https://universe.kition.ai) |
| Kition Resources | The open fonts and the recordings of instruments the editors use | [GitHub](https://github.com/KitionAI/kition-resources) |

| Product line | Kits |
| --- | --- |
| Office | [Note](https://github.com/KitionAI/kition-note) · [Table](https://github.com/KitionAI/kition-table) · [Board](https://github.com/KitionAI/kition-board) · [Doc](https://github.com/KitionAI/kition-doc) · [Sheet](https://github.com/KitionAI/kition-sheet) · [Slide](https://github.com/KitionAI/kition-slide) · [PDF](https://github.com/KitionAI/kition-pdf) · [HTML](https://github.com/KitionAI/kition-html) |
| Design | [Photo](https://github.com/KitionAI/kition-photo) · [Vector](https://github.com/KitionAI/kition-vector) · [Layout](https://github.com/KitionAI/kition-layout) · [Design](https://github.com/KitionAI/kition-design) |
| Media | [Film](https://github.com/KitionAI/kition-film) · [Motion](https://github.com/KitionAI/kition-motion) |
| Engineering | **CAD** · [Scene](https://github.com/KitionAI/kition-scene) |
<!-- kition-family:end -->

## License

Apache-2.0 ([LICENSE](LICENSE)). Third-party licenses and notices are listed in [NOTICE](NOTICE)
and [docs/attribution.md](docs/attribution.md).

Portions of this kit are derived from a project dual-licensed under MIT or Apache-2.0, used here
under the MIT License and credited in [NOTICE](NOTICE).
