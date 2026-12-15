# ADR-0001: An independent implementation from published specifications

- **Status:** Accepted 2026-10-16.

## Context
Chart plotters already exist, among them OpenCPN, a mature open-source plotter (C++/wxWidgets,
GPL-2.0 or later). Its desktop-era interface and architecture don't fit this project's goals:
low-power hardware first, touch screens, and a native Android app.

## Decision
Build a new code base, written from the published specifications and openly licensed
documentation: IHO S-57 and S-52 for charts, NMEA 0183 and NMEA 2000, AIS (ITU-R M.1371),
Signal K, GPX, and the formats' own documentation.

No code, data files or symbols from OpenCPN or any other GPL project are used, copied or
translated. The chart symbols and colours are this project's own (Q15). Other plotters,
OpenCPN among them, may be run as programs, e.g. as an independent receiver to check that the
simulator's output is understood by others (spike S5).

## Consequences
- The project chooses its own licence and architecture.
- [NFR-MNT-005](../02-requirements.md): no code copied or closely translated from GPL projects.
  Dependencies follow NFR-MNT-006.
