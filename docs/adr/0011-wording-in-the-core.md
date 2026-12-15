# ADR-0011: The core writes the English the user reads, until localization

- **Status:** Accepted 2026-12-09.
- **Related:** FR-UI-007 (localization-ready, R2), ADR-0005 (state stream + commands), hard
  rule 4 (the core never draws), hard rule 6 (non-technical UX).

## Context

Some of what the apps show is finished English built inside the Rust core rather than in the
Qt and Android apps:

- the tap's words about chart objects (`enc::explain`) and the route planner's reasons
  (`enc::plan`);
- weather and chart download messages (`weather` errors, `weather::mosaic`, `charts` band
  names, `chartcore` chart manager and connection errors);
- ship and AIS aid-to-navigation descriptions (`vessel`);
- why a setting change was refused (`settings`).

Hard rule 4 says the core never draws. Words aren't drawing, but finished sentences sit
awkwardly with it. They also block translation: a shell can't translate a sentence it receives
whole. The open-source review asked for the choice to be written down so contributors don't
take it for an accident.

## Decision

1. **For now the core keeps writing these sentences, in American English** (as all text the
   user sees; `docs/dev/project.md`). Both apps then show the same words, written and tested
   once, in Rust next to the data they describe.
2. **Localization is a feature (FR-UI-007, R2), not a clean-up.** Moving the wording out of the
   core is done then, as part of that feature, even if a second language doesn't come with it.
   It isn't done during the feature freeze before the open-source release.
3. **Until then**, new wording in the core:
   - stays in plain words for sailors (hard rule 6) and never shows internal ids such as a
     setting's key;
   - is kept together, in one module or one set of functions per crate where it can be, so it
     can later be swapped for message ids with parameters.
4. **When FR-UI-007 is built**, the core sends codes with their values (for example
   `{"what":"wreck","depth_m":3.0}` or `{"error":"out_of_range","min":0,"max":200}`) and each
   app words them from its own translation files. Units stay as now: the core gives metres and
   the app formats them in the user's unit.

## Consequences

- One wording for both apps today, and the tap's words keep their tests in `enc`.
- No translation is possible until FR-UI-007; that's accepted for an English-first beta.
- The FR-UI-007 work will touch `enc`, `weather`, `charts`, `vessel`, `settings` and
  `chartcore`, and both apps' text handling. Keeping the wording together now makes it smaller.
