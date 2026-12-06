# Placement and data are shared; materials are each platform's

Status: accepted

There are two interface designs, desktop and mobile, chosen by the window's size class and not by the platform. A large window on a phone-class system gets the desktop design. Within one design, what is where is identical on every platform; the core defines it once as data and no interface rearranges it.

Each interface uses the newest design language its platform offers in a stable release: current libadwaita, current WinUI, and Material 3 Expressive. Shared across platforms: placement, rules, the themes' and accents' colors, what Photolith draws on the canvas, and settings. Each platform's own: controls, typography, spacing, lines, shadows, corners and surfaces. The design language's rules are shared (one gap, one row height, concentric radii, separators inside panels); their values are each platform's.

## Why

- Habits carry over from one platform to another only if things stay where they are.
- An app feels native only when its platform draws it. A look-alike of another toolkit, or lines and shadows drawn by the app, never quite match the system around them.

## Consequences

- No custom control where a stock one exists, and no imitation of one platform's widgets on another.
- The token file holds only what is the same everywhere. The GTK interface names the libadwaita metrics it uses once, in `apps/linux/src/metrics.rs`, each with where libadwaita sets it; WinUI and Material bring their own.
- A layout rule with a value (a dock's least size, a step) has one home in the core, which publishes the actual sizes, so no interface picks a default.
