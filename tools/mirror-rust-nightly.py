"""Download nightly Rust for WSL on Windows, for when downloads inside WSL break.

On some Windows machines, large HTTPS downloads inside WSL fail partway with "bad record mac"
/ "cannot decrypt peer's message", while Windows downloads the same files fine. This
mirrors the files rustup needs for `nightly --profile minimal` (x86_64 Linux) into a
folder; rustup in WSL installs from it and still checks every SHA-256 against the
official manifest. See docs/setup/windows-dev-setup.md, step 7b.

    python tools/mirror-rust-nightly.py C:/dev/rustdist
    # then in Debian:
    RUSTUP_DIST_SERVER=file:///mnt/c/dev/rustdist rustup toolchain install nightly --profile minimal
"""
import pathlib, sys, tomllib, urllib.request

ROOT = "https://static.rust-lang.org"
TARGET = "x86_64-unknown-linux-gnu"
out = pathlib.Path(sys.argv[1])

def fetch(url: str) -> pathlib.Path:
    assert url.startswith(ROOT + "/"), url
    dest = out / url[len(ROOT) + 1 :]
    dest.parent.mkdir(parents=True, exist_ok=True)
    if not dest.exists():
        print("get", url, flush=True)
        tmp = dest.with_suffix(dest.suffix + ".part")
        urllib.request.urlretrieve(url, tmp)
        tmp.replace(dest)
    return dest

manifest = fetch(f"{ROOT}/dist/channel-rust-nightly.toml")
fetch(f"{ROOT}/dist/channel-rust-nightly.toml.sha256")
m = tomllib.loads(manifest.read_text(encoding="utf-8"))
minimal = m["profiles"]["minimal"]
for pkg in minimal:
    t = m["pkg"][pkg]["target"].get(TARGET) or m["pkg"][pkg]["target"].get("*")
    if not t or not t.get("available"):
        continue
    fetch(t.get("xz_url") or t["url"])
print("done:", m["date"], minimal)
