#!/usr/bin/env python3
"""Fetches the map's label fonts: Noto Sans Regular, Bold and Italic as MapLibre glyph ranges
(PBF), from the openmaptiles/fonts release v2.0, checked against its SHA-256. The packaging
scripts copy them into each build (only the ranges below U+3000).

    python tools/fetch-fonts.py                 # into testdata/downloads/fonts
    python tools/fetch-fonts.py --to <folder>

Noto Sans is under the SIL Open Font License 1.1 (tools/make-notices.py carries its notice).
Python's standard library only, so it runs the same on Windows, Linux and macOS.
"""
import argparse
import hashlib
import shutil
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

URL = "https://github.com/openmaptiles/fonts/releases/download/v2.0/v2.0.zip"
SHA256 = "3a7a6c2dcd940a840aa6ffac8f39758252a667a0b329945b071fb44bf00e7f47"
# The font stacks the chart styles name (core/enc/src/style.rs); 256 ranges of 256 code points each.
STACKS = ("Noto Sans Regular", "Noto Sans Bold", "Noto Sans Italic")
RANGES = 256

ROOT = Path(__file__).resolve().parent.parent


def complete(to: Path) -> bool:
    return all(len(list((to / s).glob("*.pbf"))) == RANGES for s in STACKS)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--to", type=Path, default=ROOT / "testdata" / "downloads" / "fonts")
    args = parser.parse_args()
    to: Path = args.to
    if complete(to):
        print(f"The map fonts are in {to} already.")
        return 0
    with tempfile.TemporaryDirectory() as tmp:
        zip_path = Path(tmp) / "fonts.zip"
        print(f"Downloading {URL} (74 MB)...")
        with urllib.request.urlopen(URL) as response, open(zip_path, "wb") as out:
            shutil.copyfileobj(response, out)
        digest = hashlib.sha256(zip_path.read_bytes()).hexdigest()
        if digest != SHA256:
            print(f"The download's SHA-256 is {digest}, not {SHA256}: not used.", file=sys.stderr)
            return 1
        with zipfile.ZipFile(zip_path) as z:
            for name in z.namelist():
                stack, _, file = name.partition("/")
                # Only the three stacks' .pbf files, and never a path that climbs out.
                if stack in STACKS and file.endswith(".pbf") and "/" not in file and ".." not in file:
                    (to / stack).mkdir(parents=True, exist_ok=True)
                    (to / stack / file).write_bytes(z.read(name))
    if not complete(to):
        print(f"The release didn't hold {RANGES} ranges for each of {', '.join(STACKS)}.", file=sys.stderr)
        return 1
    print(f"The map fonts are in {to}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
