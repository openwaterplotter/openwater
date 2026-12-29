#!/usr/bin/env python3
"""Makes core/enc/data/cities.tsv, how well known the world's cities are (core/enc/src/cities.rs),
from Natural Earth's 1:10m "Populated places (simple)", version 5.1.2, public domain:

    curl -LO https://naciscdn.org/naturalearth/10m/cultural/ne_10m_populated_places_simple.zip
    python tools/make-cities.py ne_10m_populated_places_simple.zip

One line a city: name, latitude, longitude and "scalerank", 0 (New York) to 7 (Everett). The
lesser ones, 8 and up, are left out: on the map they're like a town that isn't listed.
Python's standard library only.
"""
import argparse
import struct
import zipfile
from pathlib import Path

LEAST_KNOWN = 7
OUT = Path(__file__).resolve().parent.parent / "core" / "enc" / "data" / "cities.tsv"


def rows(dbf: bytes):
    """The records of a dBASE table, each a dict of its columns' text."""
    count, header, length = struct.unpack("<IHH", dbf[4:12])
    columns, at = [], 32
    while dbf[at] != 0x0D:
        columns.append((dbf[at : at + 11].split(b"\0")[0].decode().lower(), dbf[at + 16]))
        at += 32
    for i in range(count):
        # A record starts with a byte that says whether it's deleted.
        at = header + i * length + 1
        row = {}
        for name, width in columns:
            row[name] = dbf[at : at + width].decode("utf-8").strip()
            at += width
        yield row


def main() -> None:
    parser = argparse.ArgumentParser(description="Makes core/enc/data/cities.tsv from Natural Earth's cities.")
    parser.add_argument("zip", type=Path, help="ne_10m_populated_places_simple.zip")
    with zipfile.ZipFile(parser.parse_args().zip) as z:
        dbf = z.read("ne_10m_populated_places_simple.dbf")
    cities = sorted(
        {
            (r["name"], round(float(r["latitude"]), 2), round(float(r["longitude"]), 2), int(r["scalerank"]))
            for r in rows(dbf)
            if int(r["scalerank"]) <= LEAST_KNOWN
        }
    )
    lines = "".join(f"{name}\t{lat:.2f}\t{lon:.2f}\t{rank}\n" for name, lat, lon, rank in cities)
    OUT.write_text(lines, encoding="utf-8", newline="\n")
    print(f"{len(cities)} cities in {OUT}")


if __name__ == "__main__":
    main()
