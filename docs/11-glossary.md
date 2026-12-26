# 11. Words we use

*Chart plotters use several words for nearly the same thing, so OpenWater picks
one for each and sticks to it, in the app, the help text and the documents.*

| Word | What it is | Not called |
|------|------------|------------|
| **Marker** | A single point you place on the chart, name, and give an icon. Kept until you delete it. | pin, waypoint, mark |
| **Route** | An ordered list of route points you can follow. Made on the chart; saved and loaded (FR-NAV-014). | |
| **Route point** | One point of a route, numbered from the start. Has no name or icon of its own. | waypoint |
| **Leg** | The line between two route points. | |
| **Track** | The path the boat has actually sailed, recorded as it goes (FR-NAV-005). | trail, breadcrumbs |
| **Dashboard** | The page of tiles, and each saved arrangement of them ("Sailing", "At anchor"); docs/10. | Data page |
| **Tile** | One thing on a dashboard: a number, a gauge, a graph, the chart. | widget, panel |
| **MOB** | Crew overboard (the abbreviation is from "man overboard"): the button with the red life ring, which marks the position at once and shows the way back (FR-NAV-010). | |

Notes:
- A marker and a route point are different things: moving a marker doesn't change a route.
  (Planned, not built yet: a marker becoming a route point, "Add to route", and a route point
  saved as a marker.)
- **GPX files** call a marker a *waypoint* (`wpt`) and a route point a *route point* (`rtept`).
  That is the file format's word; the app still says "marker" on screen. Exporting and importing
  convert between the two (FR-NAV-007).
- Code identifiers still use `waypoint` (`route.waypoints`, `wps`) for route points. They are
  renamed when the code is next changed, not in one pass.
