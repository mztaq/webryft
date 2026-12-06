# Webryft desktop design system

The primary interface uses Rune and Rune Kit. `experimental/rune/src/theme.rs`
owns the original charcoal and porcelain palettes, muted text, accent, selected,
border and error roles. It adapts the same tokens into Rune Kit controls.
Inter and the platform monospace family are provided through Rune's native
font system. Controls use 30-point rows, 6-point corner radii and 8-point gaps.
Document tabs are flat and horizontally scrollable; language artwork is SVG.

All animated app controls use one analytic spring token, `motion::SNAPPY`.
Rune retargets hover/press tracks without rebuilding the application's view.
Transitions are keyed and event-driven; no application animation timer runs at
idle. System reduced-motion settings and the local preference both disable
motion through the view context. Menus, dialogs and split dividers use Rune Kit
behavior, with the same theme. Backdrop blur and full docking remain pending.

The welcome catalogue changes between two and three columns. The properties
pane yields space below 1100 points. Split panes enforce minimum sizes and
support keyboard resizing. Focusable controls have labels and visible focus
rings. Error messages appear in the status bar as text as well as color.

Devicon and Lucide notices are beside the embedded vector assets. The Webryft
mark is original MIT-licensed SVG artwork. No runtime CDN or browser shell is
used. Reference patterns and limitations are recorded in reference-review.md.
