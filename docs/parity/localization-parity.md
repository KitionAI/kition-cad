# Localization parity

Which languages Kition CAD's interface and drawing text support. Work items are in
[gaps.md](../gaps.md).

## What Kition CAD has

- **A display-time string catalog** in this kit's editor (`web/src/i18n/upstream/`, loaded by
  `@kition/base/editor`'s `loadPhrases`/`withPhrases`; the editor has no settings menu of its own,
  so the host (Kition) sets the locale; [localization.md](../features/localization.md)). The Ukrainian catalog has
  **973 rows**, covering menus, command labels, tool groups and tooltips, status controls,
  object snaps, drafting prompts and property labels. Engine diagnostics and command history
  stay English, and uncatalogued text falls back to English.
- **Simplified Chinese** (`PHRASES['zh-CN']` and the zh-CN catalog in `web/src/strings.ts`): 492
  phrases and 31 editor strings, every label the editor shows: the engine's command titles and
  menu groups (ribbon tabs, menus, the command line's completions), the editor's menus, the status
  bar and its menus, the Properties rows and object types, the grip menu. `web/tests/phrases.mjs`
  fails on any label left in English. Command prompts and their options stay English by design,
  as do engine diagnostics and the command history.
- **Drawing text:** TrueType/OpenType/`.ttc` through `skrifa` with per-character font fallback
  and FONTALT, so CJK characters render, in the editor and in exports, with the fonts the kit ships
  (Inter, Droid Sans Fallback, Nanum Gothic). DXF text is written with `\U+` escapes so
  non-ASCII survives in R2000 files. Glyphs are placed one per code point: there is **no
  shaping** (Arabic joining, Devanagari conjuncts), **no bidi** (right-to-left order) and **no
  vertical text**. SHX fonts are not read; our stroke font stands in.
- **Text input:** the browser's IME, in the editor's HTML fields; the command line ignores keys
  while a composition is in progress (`web/src/CommandLine.tsx`).

## Languages

Every UI percentage is counted from the catalogs (0 rows for every language without a catalog
file).

| Language | Code | UI strings translated | Dialogs / tooltips / help | Script support | Native review | Status |
|---|---|---|---|---|---|---|
| English | en | source (100%) | 100% (help is a command reference) | Latin: yes | n/a | full |
| Simplified Chinese | zh-Hans | 491 phrases + 31 editor strings: every label the editor shows (measured by `web/tests/phrases.mjs`); command prompts, diagnostics and history English | labels and tooltips yes; the hatch and colour dialogs yes; no help | CJK glyphs render via fallback; the IME types into the command line and in-place text; no vertical text | no | partial |
| Spanish | es | 0 (0%) | 0% | Latin: yes | no | none |
| Hindi | hi | 0 (0%) | 0% | Devanagari: no shaping | no | none |
| Arabic | ar | 0 (0%) | 0% | No shaping, no RTL layout or bidi text | no | none |
| French | fr | 0 (0%) | 0% | Latin: yes | no | none |
| Portuguese | pt | 0 (0%) | 0% | Latin: yes | no | none |
| Indonesian | id | 0 (0%) | 0% | Latin: yes | no | none |
| Japanese | ja | 0 (0%) | 0% | CJK glyphs render; no vertical text | no | none |
| German | de | 0 (0%) | 0% | Latin: yes (long strings will need layout checks) | no | none |
| Korean | ko | 0 (0%) | 0% | Hangul renders | no | none |
| Vietnamese | vi | 0 (0%) | 0% | Latin with stacked diacritics: renders per code point, untested | no | none |
| Ukrainian | uk | 973 catalog rows (≈ 100% of the catalog; ≈ 80% of all UI strings, estimated: engine diagnostics and uncatalogued text stay English) | tooltips yes (no dialogs or command reference in this kit's editor) | Cyrillic: yes (the host's own fonts, via the Kit UI protocol's theme tokens) | translated by a contributor; no second review | partial |

Other languages shipped: Simplified Chinese (partial) and Ukrainian (partial).

