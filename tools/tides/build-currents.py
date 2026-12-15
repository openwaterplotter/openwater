"""Builds the tidal current bundle (core/tides/data/currents.json) from NOAA CO-OPS (public domain).

  python tools/tides/build-currents.py [--cache build/tides-cache] [--out core/tides/data/currents.json]

NOAA lists a place once for each depth it predicts at (a "bin"); this keeps one entry per place,
by kind:
  h  harmonic: constants for the shallowest depth, so any time can be predicted
  s  subordinate: offsets from a reference station's constants, so the times and strengths of
     slack and strongest flow can be found, nothing in between
  (weak and variable places have no predictions: left out)
Speeds are knots, directions degrees true. A "profile" is one station's constants at one depth;
subordinate places point at their reference's profile. Answers are kept in the cache directory,
so a second run, or one after an interruption, is quick. Run it a few times a year, then commit.
"""
import argparse, concurrent.futures as cf, datetime, importlib.util, json, os, sys

KNOTS_PER_CM_S = 0.0194384
here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("bundle_tool", os.path.join(here, "build-bundle.py"))
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)
API = tool.API
DATA = "https://api.tidesandcurrents.noaa.gov/api/prod/datagetter"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cache", default="build/tides-cache")
    ap.add_argument("--out", default="core/tides/data/currents.json")
    ap.add_argument("--threads", type=int, default=3)
    ap.add_argument("--max-left-out", type=int, default=60)
    args = ap.parse_args()
    os.makedirs(args.cache, exist_ok=True)
    fetch = lambda name, url: tool.fetch(args.cache, name, url)

    listing = fetch("currents-list.json", f"{API}stations.json?type=currentpredictions&units=metric")["stations"]
    places = {}
    for s in listing:
        p = places.setdefault(s["id"], {"id": s["id"], "name": s["name"], "lat": round(s["lat"], 5),
                                        "lon": round(s["lng"], 5), "kind": s["type"].lower(), "bins": [],
                                        "url": s["currentpredictionoffsets"]["self"]})
        if s.get("currbin") is not None:
            p["bins"].append((s["currbin"], s.get("depth")))
    for p in places.values():
        p["bins"].sort(key=lambda b: (b[1] is None, b[1] or 0))
    harmonic = {i: p for i, p in places.items() if p["kind"] == "h"}
    today = datetime.date.today() + datetime.timedelta(days=1)

    problems, names, profiles, index = [], [], [], {}

    def profile(sid, bin_):
        """Constants of station `sid` at `bin_`, or an error."""
        h = fetch(f"{sid}.bin{bin_}.cur-harcon.json", f"{API}stations/{sid}/harcon.json?bin={bin_}&units=metric")
        rows = [r for r in (h.get("HarmonicConstituents") or []) if r.get("binNbr") == bin_]
        if not rows:
            raise ValueError(f"no constants for bin {bin_}")
        if "centimeters" not in (h.get("units") or ""):
            raise ValueError(f"units {h.get('units')!r}")
        unknown = sorted({r["constituentName"] for r in rows if r["constituentName"] not in tool.KNOWN})
        if unknown:
            raise ValueError(f"constituents the predictor doesn't have ({', '.join(unknown[:3])}...)")
        mean = rows[0].get("majorMeanSpeed")
        if mean is None:
            raise ValueError("no mean flow")
        return {"mean": mean * KNOTS_PER_CM_S, "azi": rows[0].get("azi"),
                "cons": [(r["constituentName"], r["majorAmplitude"] * KNOTS_PER_CM_S, r["majorPhaseGMT"]) for r in rows]}

    def directions(sid, bin_):
        """Mean flood and ebb directions, from a day's predictions (they are in every row)."""
        d = today.strftime("%Y%m%d")
        p = fetch(f"{sid}.bin{bin_}.cur-dirs.json",
                  f"{DATA}?product=currents_predictions&station={sid}&bin={bin_}&begin_date={d}&range=24"
                  f"&interval=MAX_SLACK&time_zone=gmt&units=english&format=json")
        row = p["current_predictions"]["cp"][0]
        flood, ebb = row.get("meanFloodDir"), row.get("meanEbbDir")
        # Some stations give only one way: the other is the opposite.
        if flood is None and ebb is None:
            raise ValueError("no directions")
        if flood is None:
            flood = (ebb + 180) % 360
        if ebb is None:
            ebb = (flood + 180) % 360
        return flood, ebb

    def work_h(p):
        bin_ = p["bins"][0][0]
        return p, bin_, profile(p["id"], bin_), directions(p["id"], bin_)

    def work_s(p):
        o = fetch(f"{p['id']}.cur-offsets.json", p["url"])
        need = ("refStationId", "refStationBin", "meanFloodDir", "meanEbbDir", "mfcTimeAdjMin", "sbeTimeAdjMin",
                "mecTimeAdjMin", "sbfTimeAdjMin", "mfcAmpAdj", "mecAmpAdj")
        if any(o.get(k) is None for k in need):
            raise ValueError("missing offset")
        ref = o["refStationId"]
        if ref not in harmonic:
            raise ValueError(f"reference {ref} has no constants")
        return p, o, ref, o["refStationBin"], profile(ref, o["refStationBin"])

    def add_profile(sid, bin_, data):
        key = (sid, bin_)
        if key not in index:
            cons = []
            for name, amp, phase in data["cons"]:
                if name not in names:
                    names.append(name)
                cons.append([names.index(name), round(amp, 4), round(phase, 2)])
            index[key] = len(profiles)
            profiles.append({"mean": round(data["mean"], 4), "c": cons})
        return index[key]

    stations = []
    with cf.ThreadPoolExecutor(args.threads) as pool:
        jobs = [(work_h, p) for p in harmonic.values() if p["bins"]]
        jobs += [(work_s, p) for p in places.values() if p["kind"] == "s"]
        for i, (fn, p) in enumerate(jobs):
            jobs[i] = (p, pool.submit(fn, p))
        for i, (p, fut) in enumerate(jobs, 1):
            if i % 250 == 0:
                print(f"{i}/{len(jobs)}", file=sys.stderr)
            try:
                got = fut.result()
            except Exception as e:  # a station without data is left out, and listed
                problems.append(f"{p['id']} {p['name']}: {e}")
                continue
            base = {k: p[k] for k in ("id", "name", "lat", "lon", "kind")}
            if p["kind"] == "h":
                _, bin_, data, (flood, ebb) = got
                depth = next((d for b, d in p["bins"] if b == bin_), None)
                stations.append({**base, "depth": depth, "p": add_profile(p["id"], bin_, data),
                                 "flood": flood, "ebb": ebb})
            else:
                _, o, ref, ref_bin, data = got
                stations.append({**base, "ref": add_profile(ref, ref_bin, data),
                                 "flood": o["meanFloodDir"], "ebb": o["meanEbbDir"],
                                 "t": [o["sbfTimeAdjMin"], o["mfcTimeAdjMin"], o["sbeTimeAdjMin"], o["mecTimeAdjMin"]],
                                 "a": [o["mfcAmpAdj"], o["mecAmpAdj"]]})

    if len(problems) > args.max_left_out:
        for line in problems[:20]:
            print("  left out:", line, file=sys.stderr)
        sys.exit(f"{len(problems)} stations left out (more than {args.max_left_out}); {args.out} not written")
    out = {"version": 2, "generated": datetime.date.today().isoformat(), "source": "NOAA CO-OPS (public domain)",
           "constituents": names, "profiles": profiles, "stations": stations}
    with open(args.out, "w", encoding="utf-8", newline="\n") as f:
        json.dump(out, f, separators=(",", ":"), ensure_ascii=False)
        f.write("\n")
    kinds = {k: sum(1 for s in stations if s["kind"] == k) for k in "hs"}
    print(f"{len(stations)} places {kinds}, {len(profiles)} profiles, {os.path.getsize(args.out) / 1e6:.2f} MB; "
          f"{len(problems)} left out", file=sys.stderr)
    for line in problems:
        print("  left out:", line, file=sys.stderr)


if __name__ == "__main__":
    main()
