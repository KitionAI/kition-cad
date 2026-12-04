# Changelog

## Unreleased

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
