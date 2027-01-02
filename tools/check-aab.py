#!/usr/bin/env python3
"""Check an Android App Bundle before it's uploaded (package-android.ps1 runs this): it has the Play
Store's app ID (which can never change) and isn't debuggable, the core and
MapLibre are there for each kind of processor, every native library is laid out for 16 KB memory
pages (the Play Store refuses others), and the fonts, the world map and the licence notices are in.
R8 has been through its code (the Play Store requires it, issue #69), and its mapping file is in,
which Play Console needs to read a crash report.

    python tools/check-aab.py <file.aab>
"""
import struct
import sys
import zipfile

ABIS = ("arm64-v8a", "x86_64")
LIBRARIES = ("libchartcore_uniffi.so", "libmaplibre.so", "libjnidispatch.so")
ASSETS = ("notices.json", "basemap/world-land.geojson", "fonts/Noto Sans Regular/0-255.pbf")

APP_ID = "com.openwaterplotter.app"
MAPPING = "BUNDLE-METADATA/com.android.tools.build.obfuscation/proguard.map"


def varint(b, i):
    value = shift = 0
    while True:
        byte = b[i]
        i += 1
        value |= (byte & 127) << shift
        shift += 7
        if byte < 128:
            return value, i


def fields(b):
    """A protobuf message's fields: (number, value)."""
    i = 0
    while i < len(b):
        key, i = varint(b, i)
        if key & 7 == 0:
            value, i = varint(b, i)
        else:
            size, i = varint(b, i) if key & 7 == 2 else ({1: 8, 5: 4}[key & 7], i)
            value = b[i:i + size]
            i += size
        yield key >> 3, value


def attributes(node):
    """Each element of the bundle's manifest (aapt2's XmlNode): (name, its attributes)."""
    for number, value in fields(node):
        if number == 1:
            element = list(fields(value))
            name = next(v for n, v in element if n == 3).decode()
            pairs = [dict(fields(v)) for n, v in element if n == 4]
            yield name, {p.get(2, b"").decode(): p.get(3, b"").decode() for p in pairs}
            for n, child in element:
                if n == 5:
                    yield from attributes(child)


bad = []
with zipfile.ZipFile(sys.argv[1]) as z:
    names = set(z.namelist())
    manifest = dict(attributes(z.read("base/manifest/AndroidManifest.xml")))
    app_id = manifest["manifest"].get("package")
    if app_id != APP_ID:
        bad.append(f"the app ID is {app_id}, not {APP_ID}")
    if manifest["application"].get("debuggable") == "true":
        bad.append("it's debuggable")
    for abi in ABIS:
        bad += [f"missing {abi}/{lib}" for lib in LIBRARIES if f"base/lib/{abi}/{lib}" not in names]
    bad += [f"missing {a}" for a in ASSETS if f"base/assets/{a}" not in names]
    # Only a build R8 renamed things in has one.
    if MAPPING not in names:
        bad.append("no R8 mapping file: is isMinifyEnabled on for release builds (app/build.gradle.kts)?")
    libraries = sorted(n for n in names if n.endswith(".so"))
    for n in libraries:
        if n.split("/")[-2] not in ABIS:
            bad.append(f"{n}: not one of {', '.join(ABIS)}")
            continue
        b = z.read(n)
        # ELF64: where the program headers are, how big each is and how many; type 1 is LOAD.
        (start,), (size, count) = struct.unpack_from("<Q", b, 32), struct.unpack_from("<HH", b, 54)
        for i in range(count):
            at = start + i * size
            align = struct.unpack_from("<Q", b, at + 48)[0]
            if struct.unpack_from("<I", b, at)[0] == 1 and align % 16384:
                bad.append(f"{n}: laid out for {align}-byte pages, not 16384")
                break
if bad:
    sys.exit("\n".join(bad))
print(f"Bundle OK: {app_id} {manifest['manifest'].get('versionName')}, {len(libraries)} native libraries, all for 16 KB pages.")
