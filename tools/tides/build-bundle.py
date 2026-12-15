"""Builds the tide station bundle (core/tides/data/stations.json) from NOAA CO-OPS (public domain).

  python tools/tides/build-bundle.py [--cache build/tides-cache] [--out core/tides/data/stations.json]

One request for the station list, then for each reference station its harmonic constants and
datums, and for each subordinate station its offsets (about 4,800 small requests; answers are
kept in the cache directory, so a second run, or one after an interruption, is quick). Constants
change rarely: run it a few times a year, then commit the file. The bundle is what the app reads
(tides::bundle), so tides work with no internet.
"""
import argparse, concurrent.futures as cf, datetime, json, os, sys, time, urllib.request

# The constituents the predictor knows (core/tides/src/constituents.rs; the bundle test checks that
# none is missing). A station with others (Anchorage has 120, shallow-water ones) would be
# predicted wrongly, so it is left out and listed until they are added.
KNOWN = set("M2 S2 N2 K1 M4 O1 M6 MK3 S4 MN4 NU2 S6 MU2 2N2 OO1 LAM2 S1 M1 J1 MM SSA SA MSF MF RHO "
            "Q1 T2 R2 2Q1 P1 2SM2 M3 L2 2MK3 K2 M8 MS4".split())
API = "https://api.tidesandcurrents.noaa.gov/mdapi/prod/webapi/"
FEET = 0.3048


def fetch(cache, name, url, pause=0.25):
    """The JSON at `url`, from the cache if it was fetched before. NOAA answers "403 Forbidden" to
    a client that asks too fast, for several minutes: wait it out, then carry on."""
    path = os.path.join(cache, name)
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    last = None
    for attempt in range(8):
        try:
            time.sleep(pause)
            req = urllib.request.Request(url, headers={"User-Agent": "openwater-tide-bundle"})
            with urllib.request.urlopen(req, timeout=60) as r:
                text = r.read().decode("utf-8")
            data = json.loads(text)
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)
            return data
        except Exception as e:  # network, a bad answer, or being told to slow down: wait, retry
            last = e
            time.sleep(min(30 * 2 ** attempt, 600) if "403" in str(e) or "429" in str(e) else 3)
    raise RuntimeError(f"{url}: {last}")


def metres(units):
    u = (units or "").lower()
    if u in ("meters", "metric"):
        return 1.0
    if u in ("feet", "english"):
        return FEET
    raise ValueError(f"units {units!r}")


def reference(cache, s):
    sid = s["id"]
    harcon = fetch(cache, f"{sid}.harcon.json", f"{API}stations/{sid}/harcon.json?units=metric")
    datums = fetch(cache, f"{sid}.datums.json", f"{API}stations/{sid}/datums.json?units=metric")
    hu, du = metres(harcon.get("units")), metres(datums.get("units"))
    d = {x["name"]: x["value"] for x in datums.get("datums", [])}
    if "MSL" not in d or "MLLW" not in d:
        raise ValueError("no MSL or MLLW datum")
    cons = [(c["name"], c["amplitude"] * hu, c["phase_GMT"]) for c in (harcon.get("HarmonicConstituents") or [])]
    if not cons:
        raise ValueError("no harmonic constants")
    unknown = sorted({n for n, _, _ in cons if n not in KNOWN})
    if unknown:
        raise ValueError(f"{len(unknown)} constituents the predictor doesn't have ({', '.join(unknown[:3])}...)")
    # What charted clearances are measured from (FR-ENV-001): not every station has them.
    above = {k.lower(): (d[k] - d["MLLW"]) * du for k in ("MHW", "MHHW") if k in d}
    return {"msl": (d["MSL"] - d["MLLW"]) * du, **above, "cons": cons}


def subordinate(cache, s):
    sid = s["id"]
    o = fetch(cache, f"{sid}.offsets.json", f"{API}stations/{sid}/tidepredoffsets.json")
    if o.get("type") != "S" or not o.get("refStationId"):
        raise ValueError("not subordinate")
    rule = o.get("heightAdjustedType")
    if rule not in ("R", "F"):
        raise ValueError(f"height rule {rule!r}")
    vals = [o.get(k) for k in ("heightOffsetHighTide", "heightOffsetLowTide", "timeOffsetHighTide", "timeOffsetLowTide")]
    if any(v is None for v in vals):
        raise ValueError("missing offset")
    scale = FEET if rule == "F" else 1.0  # fixed offsets are feet in NOAA's file; the bundle has metres
    return {"ref": o["refStationId"], "rule": rule,
            "hh": round(vals[0] * scale, 4), "hl": round(vals[1] * scale, 4),
            "th": vals[2], "tl": vals[3]}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cache", default="build/tides-cache")
    ap.add_argument("--out", default="core/tides/data/stations.json")
    ap.add_argument("--threads", type=int, default=3)
    ap.add_argument("--max-left-out", type=int, default=25)
    args = ap.parse_args()
    os.makedirs(args.cache, exist_ok=True)

    listing = fetch(args.cache, "stations.json", f"{API}stations.json?type=tidepredictions")["stations"]
    names, harmonic, subs, problems = [], [], [], []

    def work(s):
        try:
            return s, (reference if s["type"] == "R" else subordinate)(args.cache, s), None
        except Exception as e:
            return s, None, str(e)

    with cf.ThreadPoolExecutor(args.threads) as pool:
        for i, (s, data, err) in enumerate(pool.map(work, listing), 1):
            if i % 250 == 0:
                print(f"{i}/{len(listing)}", file=sys.stderr)
            if err:
                problems.append(f"{s['id']} {s['name']}: {err}")
                continue
            base = {"id": s["id"], "name": s["name"], "state": s.get("state", ""),
                    "lat": round(s["lat"], 5), "lon": round(s["lng"], 5)}
            if s["type"] == "R":
                cons = []
                for name, amp, phase in data["cons"]:
                    if name not in names:
                        names.append(name)
                    cons.append([names.index(name), round(amp, 4), round(phase, 2)])
                above = {k: round(data[k], 4) for k in ("mhw", "mhhw") if k in data}
                harmonic.append({**base, "msl": round(data["msl"], 4), **above, "c": cons})
            else:
                subs.append({**base, **data})

    ids = {h["id"] for h in harmonic}
    orphans = [s for s in subs if s["ref"] not in ids]
    subs = [s for s in subs if s["ref"] in ids]
    problems += [f"{s['id']} {s['name']}: reference {s['ref']} has no constants" for s in orphans]
    # Normally a handful. Many more means NOAA or the network failed part-way: don't replace a good
    # bundle with a smaller one (run again; the answers so far are in the cache).
    if len(problems) > args.max_left_out:
        for p in problems[:20]:
            print("  left out:", p, file=sys.stderr)
        sys.exit(f"{len(problems)} stations left out (more than {args.max_left_out}); {args.out} not written")
    out = {"version": 1, "generated": datetime.date.today().isoformat(),
           "source": "NOAA CO-OPS (public domain)", "constituents": names,
           "harmonic": harmonic, "subordinate": subs}
    with open(args.out, "w", encoding="utf-8", newline="\n") as f:
        json.dump(out, f, separators=(",", ":"), ensure_ascii=False)
        f.write("\n")
    print(f"{len(harmonic)} reference and {len(subs)} subordinate stations, {len(names)} constituents, "
          f"{os.path.getsize(args.out) / 1e6:.2f} MB; {len(problems)} left out", file=sys.stderr)
    for p in problems:
        print("  left out:", p, file=sys.stderr)


if __name__ == "__main__":
    main()
