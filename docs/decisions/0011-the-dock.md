# The dock: panels and tools docked on four sides

Status: accepted

The arrangement of panels is the user's. Columns stand at the documents' start and end sides or lie across above and below them. The tool strip is one of the columns, in one lane of buttons or two. Panels never float free.

- **Dragging.** A panel moves by its tab or folded icon, a group by its head, a column by its bar. Each shows the same chip under the pointer. Each column, and the documents, is one drop target, and the core's rules name the place under the pointer: a new column beside a long side, a new group at a group's end, among a group's tabs, or into a group. One mark shows that place, and letting go sends that place and nothing else, so the mark always shows what will happen. A whole panel column can join a group or stand among another column's groups; the tools column goes only where a column goes.
- **Without a drag.** The core publishes a menu for each panel, group and column, with Close, Close Tab Group, Collapse or Expand, and Move Panel and Move Tab Group. Moves are steps from where the part is: along the tabs, to the previous or next group or column, out to a new group, up or down its column, or a new column on any side of the documents. A column's menu opens from its bar by a secondary click, the Menu key or Shift+F10. After a move the focus returns to the part moved.
- **Resizing.** A column's size across and a group's size along its column are set by dragging the gap or separator between them. Each handle takes keyboard focus. The arrow keys move it, and its menu has Larger and Smaller; the core publishes the step and the limits.
- **Tabs.** A group's tabs are flat toggles in its head. Names stay whole while they fit, then shorten with an ellipsis down to a least width. Tabs that still do not fit leave the row for a drop-down at its end; the tab in front always stays. Never a scrolling row: hidden tabs must be findable.

Every change is a command and is not undoable.

## Why

- Rearranging by docking at the level professional editors offer, in both directions, with several columns and the tools on either side.
- Every drag has a way without dragging, as WCAG 2.2 asks (2.5.7).
- Steps, not a list of every destination: named destinations grow with the square of the groups.

## Consequences

- An interface only reports gestures and measures; the landing rules are the core's (decision 0002).
- The dock is not rebuilt during a drag; it rebuilds once the toolkit has ended it.
