# The dock: panels and tools docked on four sides

Status: accepted

The arrangement of panels is the user's. Columns stand at the documents' start and end sides or lie across above and below them. The tool strip is one of the columns, in one lane of buttons or two. Panels never float free.

- **Dragging.** A panel moves by its tab or folded icon, a group by the empty part of its head, a column by the handle that runs across its end nearest the start or the top. The core's rule names the place under the pointer: a new column beside a long side, a new group at a group's end, among a group's tabs, or into a group. One mark shows that place, and letting go sends that place and nothing else, so the mark always shows what will happen. A whole panel column can join a group or stand among another column's groups; the tools column goes only where a column goes.
- **Without a drag.** The core publishes a menu for each panel and one for each column, with Close, Close Tab Group, Collapse or Expand, the column's other form, and Move Panel, Move Tab Group and Move Column. Moves are steps from where the part is: along the tabs, to the previous or next group or column, out to a new group, up or down its column, or a new column on any side of the documents. A secondary click, the Menu key or Shift+F10 opens the panel's menu on its tab or icon, and the column's on its handle and everywhere else in it. After a move the focus returns to the part moved.
- **Resizing.** A column's size across and a group's size along its column are set by dragging the boundary between them, by the arrow keys on it, or from its menu, Larger and Smaller. The core keeps the size the user gave. Until then a part has its platform's default size, which never depends on what the part holds, so nothing moves when another panel comes to the front; on GTK that is libadwaita's most for a sidebar, 280 `sp`, and at most a quarter of the whole where parts share a column or lie above and below the documents. Each interface keeps parts between what they need and what the window has.
- **Two forms.** A column of panels stands open or folded to icons, the tools take one column of buttons or two, a group shows its panel or its tabs alone. A press on a column's handle turns it into its other form. So does resizing: once its boundary is two thirds of the way from the least length of the form it has to that of the other (`turns` in `core/app/src/layout.rs`), in either direction and within one drag. The third between turning and turning back keeps a hand held still from making it flicker.
- **Tabs.** A group's tabs stand in its head. However narrow the column, every tab can be reached and the one in front shows; how a row that is too short does this is each interface's own.

Every change is a command and is not undoable.

## Why

- Rearranging by docking at the level professional editors offer, in both directions, with several columns and the tools on either side.
- Every drag has a way without dragging, as WCAG 2.2 asks (2.5.7).
- Steps, not a list of every destination: named destinations grow with the square of the groups.
- One handle for moving, folding and the menu, in a place of its own: an arrow among the tools or in the head of a group reads as one of them, and a button in the window's header loses its column when that moves.

## Consequences

- An interface reports gestures and measures; the landing rule is the core's (decision 0002).
