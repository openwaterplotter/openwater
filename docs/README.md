# OpenWater Chartplotter — Project Documentation

> "ChartPlotter" in the code (Q8). Status: in beta on every platform; the MVP is built, apart
> from its soak test, and much of R2 with it; see the
> [roadmap](05-roadmap.md). The design documents are living documents,
> updated as decisions change; the ADRs record why, and the git history what changed when.

A new, from-scratch marine chart plotter for recreational sailors. It should run well on
low-power hardware (Raspberry Pi), feel like a native app on Android, and be testable and
usable on a Windows desktop.

## Documents

| # | Document | Purpose |
|---|----------|---------|
| 1 | [Vision & Scope](01-vision-and-scope.md) | Why, for whom, what's in and out |
| 2 | [Requirements](02-requirements.md) | Numbered functional and non-functional requirements |
| 3 | [Architecture](03-architecture.md) | System structure, components, data flow |
| 4 | [Simulator (companion tool)](04-simulator.md) | Test-data generator for NMEA 0183 / NMEA 2000 / Signal K |
| 5 | [Roadmap](05-roadmap.md) | Phases, spikes, milestones |
| 6 | [Open Questions](06-open-questions.md) | Decisions still needed from the maintainer |
| 7 | [Development Approach](07-development-approach.md) | Languages, work order, how changes are checked |
| 8 | [Chart Sources](08-chart-sources.md) | Charts beyond NOAA: free, encrypted (S-63) and community sources, and the plan |
| 9 | [UX Principles](09-ux-principles.md) | Touch-first philosophy, where things live, what others do, what not to forget |
| 10 | [Dashboard](10-dashboard.md) | The Dashboard page: a grid of tiles  |
| 11 | [Glossary](11-glossary.md) | The words OpenWater uses: marker, route, route point, track |
| — | [Architecture Decision Records](adr/) | One file per significant decision |
| — | [Setup guides](setup/) | [Windows dev environment](setup/windows-dev-setup.md), [Raspberry Pi](setup/raspberry-pi-setup.md) |
| — | [The project](dev/project.md) | Platforms, stack, repo layout, environment, code style (moved from `CLAUDE.md`) |
| — | [Developer notes](dev/) | Building, testing and releasing, one file per area; `CLAUDE.md` says when to read each |

## Conventions

- Requirements use stable IDs (`FR-CHT-001`, `NFR-PERF-002`). Never renumber; deprecate instead.
- Priority uses MoSCoW (**M**ust / **S**hould / **C**ould / **W**on't-this-time).
- Each requirement is tagged with the release it targets: `MVP`, `R2`, `R3`, `Later`.
- Decisions that are expensive to reverse get an ADR in `adr/NNNN-title.md`.
- An **independent implementation** from the published specifications: no code from OpenCPN or
  any other GPL project (see [ADR-0001](adr/0001-independent-implementation.md)).
