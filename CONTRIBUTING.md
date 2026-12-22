# Contributing

Thank you for helping. Issues and pull requests are welcome.

## Every change has an issue

Each change starts from a GitHub issue that says what's wrong or what's wanted, and why. Open one
if there isn't one yet; for anything bigger than a small fix, wait for a reply on it before you
write much code. The pull request names the issue in its description: `Fixes #12` when it closes
it, `Part of #12` when it doesn't. A check on every pull request asks for one.

Pull requests are squash-merged, so each commit on `main` carries its pull request's number, and
the pull request leads to the issue. That's where a change's history lives: comments in the code
say why the code is as it is, not how it got there.

## Sign your commits (DCO)

Contributions are accepted under the project's licence, the [Mozilla Public License 2.0](LICENSE),
with a [Developer Certificate of Origin](https://developercertificate.org/) sign-off. By adding
this line to each commit message you certify that you wrote the change, or otherwise have the
right to submit it under that licence:

```
Signed-off-by: Your Name <you@example.com>
```

`git commit -s` adds it for you. No separate agreement is needed.

## Hard rules

The code cites these as "hard rule N".

1. **An independent implementation** ([ADR-0001](docs/adr/0001-independent-implementation.md)).
   Work from the published specifications. Never copy, translate or read for reference the code
   of OpenCPN or any other GPL project, and never build against it. Running another plotter as a
   program (to compare its output, say) is fine.
2. **Dependency licences** (NFR-MNT-006, [requirements](docs/02-requirements.md)): only MIT, BSD,
   Apache-2.0, ISC, Zlib or MPL-2.0, or LGPL linked dynamically (Qt). No GPL or AGPL in shipped
   code. Name each new dependency, with its licence, in the pull request. Files under another
   licence are listed in [`REUSE.toml`](REUSE.toml).
3. **Offline first.** Nothing at runtime may require the internet. Online features are optional
   conveniences.
4. **The core never draws.** The apps talk to the Rust core only through its state stream and
   commands, the same for both apps' bindings
   ([ADR-0005](docs/adr/0005-state-and-commands.md)).
5. **Parsers never panic** on untrusted input. They return errors, and get tests and fuzzing;
   clippy's lints check it in the parser crates.
6. **Plain words for sailors.** Non-technical use comes first: no jargon on the default paths;
   power-user options live under "Advanced".
7. **No compiling on the Pi.** The Pi's binaries are cross-compiled on Debian
   ([linux-dev-setup.md](docs/setup/linux-dev-setup.md)) and copied over.

## The name and logo

Forks are welcome, under their own name: see [TRADEMARKS.md](TRADEMARKS.md).

## Building and testing

Start with [`docs/README.md`](docs/README.md) and the setup guides in [`docs/setup/`](docs/setup/).
Every pull request, and every change to `main`, runs the checks in
[`.github/workflows/ci.yml`](.github/workflows/ci.yml); the same commands work locally:

- the core (in `core/`), chartsim (in `sim/`) and chartscope (in `tools/chartscope/`):
  `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`;
- licences: `cargo deny check licenses bans sources` (in `core/`; for the other two, in their
  folders with `--config` and the path of `core/deny.toml`), `reuse lint`, and
  `python tools/make-notices.py --check` (after a dependency change, run it without `--check` and
  commit the notices);
- the Android app's unit tests: `./gradlew testDebugUnitTest` (in `app-android/`);
- the desktop app's QML tests: `ctest --test-dir <build folder>`.

Two more run by hand, as they need a screen: the Android app's UI tests on the emulator
([android.md](docs/dev/android.md)), and the desktop app's end-to-end runs against chartsim,
`python tools/tests/end_to_end.py` ([desktop.md](docs/dev/desktop.md)).

The map's label fonts aren't in the repository: `python tools/fetch-fonts.py` fetches them.

## Written with AI

The project was written with AI assistance. [`CLAUDE.md`](CLAUDE.md) holds the conventions agents
and people both follow, on top of this file.
