#!/usr/bin/env python3
"""Write the apps' licence notices (NFR-MNT-006, NFR-MNT-007): every library in them, and the
copyright and licence texts those licences say to pass on.

    python tools/make-notices.py [desktop] [android] [--check]

desktop: app-desktop/licences/THIRD-PARTY-NOTICES.txt and MPL-2.0.txt, built into the Windows, Linux
         and Pi apps (Settings > About > Open-source software) and put in their packages. The
         Rust crates are those of chartcore-ffi on every desktop target, so the Pi's Linux-only
         crates are in it too.
android: app-android/licenses/notices.json (the Android app's Settings > About).

With neither, both. Run it when dependencies change, and commit the result. --check only
compares, and fails if a file is out of date; release packaging runs it that way, so a release
carries the notices of its tagged commit.

The libraries come from cargo and Gradle, not from a list. It stops on a licence hard rule 2
doesn't allow, on a library with no licence text, and if MapLibre Android's version isn't the one
its notices (tools/licenses) are for. Needs cargo; android also needs JAVA_HOME and ANDROID_HOME as
build-android.ps1 sets them.
"""
import glob
import json
import os
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
KEPT = ROOT / "tools" / "licenses"
DESKTOP = ROOT / "app-desktop" / "licences"
ANDROID = ROOT / "app-android" / "licenses" / "notices.json"
CACHE = pathlib.Path(os.environ.get("GRADLE_USER_HOME", pathlib.Path.home() / ".gradle")) / "caches/modules-2/files-2.1"
# MapLibre Android's tag (tools/patches/android/series).
MAPLIBRE = "13.7.1"
DESKTOP_TARGETS = ["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"]
ANDROID_TARGETS = ["aarch64-linux-android"]

# Hard rule 2, and the permissive ones some crates add for a part of them.
ALLOWED = {"MIT", "BSD-2-Clause", "BSD-3-Clause", "Apache-2.0", "ISC", "Zlib", "MPL-2.0", "0BSD", "Unicode-3.0"}
# Licence names in Maven POMs, as SPDX. A bare "BSD" is ambiguous (2- or 3-clause), so it is only
# read for MapLibre, whose licence file says which (android_libraries).
POM = {
    "The Apache Software License, Version 2.0": "Apache-2.0", "The Apache License, Version 2.0": "Apache-2.0",
    "Apache-2.0": "Apache-2.0",
}
# No licence file in these, nor a licence whose standard text needs no name put in it.
OWN_TEXT = {"i_key_sort": "i_key_sort-MIT.txt"}


class Texts:
    """Licence texts, each kept once however many libraries have it."""

    def __init__(self):
        self.texts, self.where = [], {}

    def add(self, t):
        t = "\n".join(line.rstrip() for line in t.replace("\r\n", "\n").replace("﻿", "").strip("\n").split("\n"))
        if t not in self.where:
            self.where[t] = len(self.texts)
            self.texts.append(t)
        return self.where[t]

    def kept(self, name):
        return self.add((KEPT / name).read_text(encoding="utf-8"))


def allowed(expression):
    """Whether an SPDX expression (MIT OR Apache-2.0, (A OR B) AND C, ...) leaves a choice that's
    allowed: OR needs one side allowed, AND both."""
    words = re.findall(r"[()]|[^\s()]+", re.sub(r"\s+WITH\s+\S+", "", expression.replace("/", " OR ")))
    at = 0

    def either():
        nonlocal at
        ok = both()
        while at < len(words) and words[at] == "OR":
            at += 1
            ok = both() or ok
        return ok

    def both():
        nonlocal at
        ok = one()
        while at < len(words) and words[at] == "AND":
            at += 1
            ok = one() and ok
        return ok

    def one():
        nonlocal at
        if at >= len(words):
            raise ValueError(expression)
        word = words[at]
        at += 1
        if word == "(":
            ok = either()
            if at >= len(words) or words[at] != ")":
                raise ValueError(expression)
            at += 1
            return ok
        return word in ALLOWED

    try:
        ok = either()
    except ValueError:
        return False
    return ok and at == len(words)


def crates(texts, root, targets):
    """The crates a package links on any of these targets (normal dependencies, not build tools),
    as notice entries."""
    used, packages = set(), {}
    for target in targets:
        meta = json.loads(subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
            cwd=ROOT / "core", check=True, capture_output=True).stdout.decode("utf-8"))
        packages.update({p["id"]: p for p in meta["packages"]})
        nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
        todo, seen = [next(i for i, p in packages.items() if p["name"] == root)], set()
        while todo:
            i = todo.pop()
            if i not in seen:
                seen.add(i)
                todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] in (None, "normal") for k in d["dep_kinds"])]
        used |= seen
    items = []
    for p in sorted((packages[i] for i in used if packages[i]["source"]), key=lambda p: (p["name"], p["version"])):
        name, licence = p["name"], p["license"] or ""
        if not licence or not allowed(licence):
            sys.exit(f"{name} {p['version']}: licence {licence or 'missing'!r} isn't allowed")
        folder = pathlib.Path(p["manifest_path"]).parent
        files = sorted(f for f in folder.iterdir() if f.is_file() and re.match(r"(?i)(un)?licen[cs]e|copying|notice", f.name))
        if name in OWN_TEXT:
            ids = [texts.kept(OWN_TEXT[name])]
        elif files:
            ids = [texts.add(f.read_text(encoding="utf-8", errors="replace")) for f in files]
        elif "Apache-2.0" in licence:
            ids = [texts.kept("Apache-2.0.txt")]
        elif licence == "MPL-2.0":
            ids = [texts.kept("MPL-2.0.txt")]
        else:
            sys.exit(f"{name} {p['version']}: no text for its licence ({licence})")
        # (MPL-2.0 says to tell where the source is: this version's, unchanged.)
        items.append({"name": f"{name} {p['version']}", "license": licence,
                      "url": f"https://crates.io/crates/{name}/{p['version']}", "texts": ids})
    return items


# ---- Desktop (Windows, Linux, Pi) ----

DESKTOP_HEAD = """\
OpenWater Chartplotter - third-party software
=============================================

OpenWater Chartplotter is open source under the Mozilla Public License 2.0 (MPL-2.0.txt,
under Licenses). Copyright 2026 The OpenWater Chartplotter authors. The OpenWater name and
logo are not covered by that licence. It is built on the software below; each part keeps its
own license.

Qt (Core, Gui, Network, OpenGL, Qml, Quick, QuickShapes, Svg), version shown under About
  Licensed under the GNU Lesser General Public License version 3 (LGPL 3, text under
  Licenses, which refers to the GPL 3 text). Copyright (C) The Qt Company Ltd. and other
  contributors. Qt is used unmodified and is linked dynamically: it is the separate Qt
  library files delivered with the app (on Windows the Qt6*.dll files and the platforms,
  imageformats, iconengines, networkinformation, tls and qml folders next to the program).
  The matching Qt source code is available from https://download.qt.io/archive/qt/ (or ask
  via openwaterplotter.com). You may replace these files with your own build of the same
  Qt version.
  Qt is a trademark of The Qt Company Ltd. https://www.qt.io/

MapLibre Native and MapLibre Native Qt (the map drawing library)
  BSD 2-Clause (text under Licenses). Copyright (c) MapLibre contributors.
  https://github.com/maplibre/maplibre-native-qt

Noto Sans (map label fonts)
  SIL Open Font License 1.1. Copyright (c) The Noto Project Authors.
  https://github.com/notofonts/latin-greek-cyrillic

Time zone boundaries (the clock's time zone from the boat's position)
  From timezone-boundary-builder (https://github.com/evansiroky/timezone-boundary-builder),
  release 2026f, simplified for the app. Contains information from OpenStreetMap
  (https://www.openstreetmap.org), which is made available under the Open Database License
  (ODbL) 1.0: https://opendatacommons.org/licenses/odbl/1-0/
  (c) OpenStreetMap contributors and the timezone-boundary-builder contributors.

NMEA 2000 message layouts (reading data from NMEA 2000 gateways)
  Written from the PGN database of canboat (https://github.com/canboat/canboat), Apache
  License 2.0. Copyright (c) Kees Verruijt and the canboat contributors. Used as a
  specification only; no canboat code is included.

Windows only
  Microsoft Visual C++ runtime (vcruntime140*.dll, msvcp140*.dll): redistributable under the
  Visual Studio license terms.
  opengl32sw.dll: Qt's software OpenGL fallback (Mesa llvmpipe, MIT license, text under
  Licenses), used only when a PC has no usable OpenGL driver.

Chart data comes from NOAA and other sources the user chooses; see the chart manager for the
terms that apply to each. The world map is made with Natural Earth (public domain).

Rust libraries in the chart and navigation core
  (name version (license); [n] is its copyright and license text, at the end)
"""


def desktop():
    texts = Texts()
    items = crates(texts, "chartcore-ffi", DESKTOP_TARGETS)
    lines = [DESKTOP_HEAD]
    for item in items:
        refs = " ".join(f"[{i + 1}]" for i in item["texts"])
        lines.append(f"  {item['name']}  ({item['license']})  {refs}\n")
    lines.append("\n\nCopyright and license texts of the Rust libraries\n"
                 "=================================================\n")
    for i, t in enumerate(texts.texts):
        lines.append(f"\n---- [{i + 1}] ----\n\n{t}\n")
    files = {
        DESKTOP / "THIRD-PARTY-NOTICES.txt": "".join(lines),
        DESKTOP / "MPL-2.0.txt": (KEPT / "MPL-2.0.txt").read_text(encoding="utf-8"),
    }
    return files, f"{len(items)} Rust crates, {len(texts.texts)} texts"


# ---- Android ----

def pom_licences(group, name, version, depth=0):
    found = glob.glob(str(CACHE / group / name / version / "*" / f"{name}-{version}.pom"))
    if not found:
        sys.exit(f"{group}:{name}:{version}: its POM isn't in Gradle's cache")
    pom = pathlib.Path(found[0]).read_text(encoding="utf-8")
    names = [n.strip() for n in re.findall(r"<license>.*?<name>(.*?)</name>", pom, re.S)]
    parent = re.search(r"<parent>(.*?)</parent>", pom, re.S)
    if names or not parent or depth > 4:
        return names
    up = [re.search(f"<{k}>(.*?)</{k}>", parent[1])[1].strip() for k in ("groupId", "artifactId", "version")]
    return pom_licences(*up, depth + 1)


def android_libraries(texts):
    gradle = ROOT / "app-android" / ("gradlew.bat" if os.name == "nt" else "gradlew")
    run = subprocess.run([str(gradle), "-q", "-I", str(ROOT / "tools" / "android-deps.init.gradle"), ":app:owDeps"],
                         cwd=gradle.parent, capture_output=True, text=True)
    deps = [line[4:].strip() for line in run.stdout.splitlines() if line.startswith("DEP ")]
    if run.returncode or not deps:
        sys.exit("gradle couldn't list the libraries:\n" + run.stdout[-2000:] + run.stderr[-2000:])
    items, maplibre = [], None
    for dep in deps:
        group, name, version = dep.split(":")
        if group == "org.maplibre.gl" and name == "android-sdk":
            # Ours (tools/patches/android/series) is the tag's source with patches: its notices too.
            maplibre = version.split("-openwater")[0]
            continue
        # MapLibre's POMs say "BSD"; its LICENSE.md (kept in tools/licenses) is BSD 2-Clause.
        pom = {**POM, "BSD": "BSD-2-Clause"} if group == "org.maplibre.gl" else POM
        licences = [pom.get(n, n) for n in pom_licences(group, name, version)]
        if name == "jna" and "Apache-2.0" in licences:
            # A choice of two: used under this one.
            licences = ["Apache-2.0"]
        if not licences or any(licence not in ALLOWED for licence in licences):
            sys.exit(f"{dep}: licence {licences} isn't allowed (or its POM name needs adding to POM)")
        if licences == ["BSD-2-Clause"] and group == "org.maplibre.gl":
            ids = [texts.kept(f"maplibre-android-{MAPLIBRE}.md")]
        elif licences == ["Apache-2.0"]:
            ids = [texts.kept("Apache-2.0.txt")]
        else:
            sys.exit(f"{dep}: no text for its licence ({licences})")
        items.append({"name": f"{group}:{name} {version}", "license": licences[0], "url": "", "texts": ids})
    if maplibre != MAPLIBRE:
        sys.exit(f"MapLibre is {maplibre}, its notices {MAPLIBRE}: get platform/android/LICENSE.md of the tag "
                 f"android-v{maplibre} into tools/licenses, and change MAPLIBRE here")
    return items


def android():
    texts = Texts()
    groups = [
        {"title": "OpenWater Chartplotter", "items": [
            {"name": "OpenWater Chartplotter", "license": "MPL-2.0", "url": "https://openwaterplotter.com",
             "texts": [texts.kept("MPL-2.0.txt")],
             "note": "Copyright 2026 The OpenWater Chartplotter authors. The OpenWater name and logo are not "
                     "covered by the licence."},
        ]},
        {"title": "The map and its data", "items": [
            {"name": f"MapLibre Native {MAPLIBRE}, and what's in it", "license": "BSD-2-Clause and others",
             "url": "https://github.com/maplibre/maplibre-native",
             "texts": [texts.kept(f"maplibre-android-{MAPLIBRE}.md")],
             "note": "Portions of this software are copyright © The FreeType Project (www.freetype.org). All rights "
                     "reserved. FreeType is used under the FreeType License."},
            {"name": "Noto Sans (the map's lettering)", "license": "OFL-1.1",
             "url": "https://github.com/notofonts/latin-greek-cyrillic", "texts": [texts.kept("noto-sans-OFL.txt")]},
            {"name": "Time zone boundaries", "license": "ODbL-1.0",
             "url": "https://opendatacommons.org/licenses/odbl/1-0/", "texts": [],
             "note": "From timezone-boundary-builder, release 2026f, simplified for the app. Contains information from "
                     "OpenStreetMap (www.openstreetmap.org), made available under the Open Database License (ODbL) 1.0. "
                     "© OpenStreetMap contributors and the timezone-boundary-builder contributors."},
            {"name": "World map", "license": "Public domain", "url": "https://www.naturalearthdata.com/", "texts": [],
             "note": "Made with Natural Earth. Charts come from NOAA and other sources you choose."},
            {"name": "NMEA 2000 message layouts", "license": "Apache-2.0", "url": "https://github.com/canboat/canboat",
             "texts": [texts.kept("Apache-2.0.txt")],
             "note": "Written from canboat's PGN database. Copyright © Kees Verruijt and the canboat contributors. Used "
                     "as a specification only: none of its code is in the app."},
        ]},
        {"title": "Android libraries", "items": android_libraries(texts)},
        {"title": "Chart and navigation core", "items": crates(texts, "chartcore-uniffi", ANDROID_TARGETS)},
    ]
    count = sum(len(g["items"]) for g in groups)
    new = json.dumps({"groups": groups, "texts": texts.texts}, ensure_ascii=False, indent=0) + "\n"
    return {ANDROID: new}, f"{count} entries, {len(texts.texts)} texts"


def main():
    args = sys.argv[1:]
    check = "--check" in args
    which = [a for a in args if a != "--check"]
    unknown = [a for a in which if a not in ("desktop", "android")]
    if unknown:
        sys.exit(__doc__)
    stale = []
    for name, make in (("desktop", desktop), ("android", android)):
        if which and name not in which:
            continue
        files, summary = make()
        for path, new in files.items():
            if check:
                if not path.exists() or path.read_text(encoding="utf-8") != new:
                    stale.append(path.relative_to(ROOT).as_posix())
            else:
                path.parent.mkdir(exist_ok=True)
                path.write_text(new, encoding="utf-8", newline="\n")
        print(f"{name}: {'checked' if check else 'wrote'} {', '.join(p.name for p in files)} ({summary})")
    if stale:
        sys.exit("The licence notices are out of date: run python tools/make-notices.py and commit "
                 + ", ".join(stale) + ".")


main()
