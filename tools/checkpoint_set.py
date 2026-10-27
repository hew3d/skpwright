#!/usr/bin/env python3
"""Checkpoint set, base: a greedy cover of corpus/2017 files covering every
feature the corpus exercises (corpus/README.md, "Checkpoint set"), with
box.skp pinned first. This proposes the cover only; the committed set
differs from it where corpus/README.md says so (pid-stress is left out,
render-aa-off added), and additions beyond it are decided by the
mutation test (docs/DEVELOPMENT.md). Run from the repo root:
python3 -I tools/checkpoint_set.py [matrix.csv]
Reads only; the optional argument names a file for the files x labels matrix."""
import collections, csv, json, os, re, subprocess, sys

ROOT = os.getcwd()
OUT = sys.argv[1] if len(sys.argv) > 1 else None
MB = 1 << 20

tracked = subprocess.run(["git", "ls-files", "corpus/2017"], capture_output=True,
                         text=True, check=True).stdout.split("\n")
files = sorted(f for f in tracked if f.endswith(".skp") and "~" not in os.path.basename(f))
names = [os.path.basename(f)[:-4] for f in files]
size = {n: os.path.getsize(f) for n, f in zip(names, files)}

# stress labels, from corpus/2017/README.md (Scale and stress; long-name row)
STRESS = {
    "pid-stress": ["stress: big-tag escape", "stress: pid mask escalation"],
    "long-name": ["stress: string length escalation"],
}

CLS = re.compile(rb"\xff\xff.{2}(.)\x00(C[A-Za-z0-9]{2,40})", re.S)


def classes(path):
    out = set()
    for m in CLS.finditer(open(path, "rb").read()):
        if len(m.group(2)) == m.group(1)[0]:
            out.add(m.group(2).decode())
    return out


def ents(x):
    return x if isinstance(x, list) else []


def model_labels(d, units_major):
    L = set()
    for k, v in d["model"]["units"].items():
        if units_major.get(k) != v:
            L.add(f"units: {k} non-default")
    if "geo" in json.dumps(d["model"]).lower():
        L.add("geo-location")
    lay = d.get("layers") or []
    if len(lay) > 1: L.add("multiple layers")
    if any(not l.get("visible", True) for l in lay): L.add("hidden layer")
    for m in d.get("materials") or []:
        if m.get("texture"): L.add("material: textured")
        else: L.add("material: solid")
        if (m.get("alpha") if m.get("alpha") is not None else 1) < 1: L.add("material: alpha<1")
    if d.get("pages"):
        L.add("scene")
        for p in d["pages"]:
            c = p.get("camera") or {}
            if c.get("perspective") is False: L.add("scene: parallel camera")
            if c.get("perspective") is True: L.add("scene: perspective camera")
    defs = d.get("definitions") or []
    groups = [x for x in defs if x.get("group")]
    comps = [x for x in defs if not x.get("group")]
    if groups: L.add("group definition")
    if comps: L.add("component definition")
    if len(defs) > 1: L.add("multiple definitions")
    allents = []
    for df in defs:
        es = df.get("entities")
        if not isinstance(es, list):
            L.add("elided definition")
        else:
            allents += es
            if any(e.get("type") in ("Group", "ComponentInstance") for e in es if isinstance(e, dict)):
                L.add("nested definition")
    top = ents(d.get("entities"))
    if not isinstance(d.get("entities"), list): L.add("elided top-level entities")
    allents += top
    for e in allents:
        if not isinstance(e, dict): continue
        t = e["type"]
        L.add(f"entity: {t}")
        if t == "Edge":
            if e.get("soft"): L.add("edge soft")
            if e.get("smooth"): L.add("edge smooth")
            if e.get("hidden"): L.add("edge hidden")
            if e.get("curve"):
                L.add("edge on curve")
                L.add("curve: " + str(e["curve"].get("type")))
        elif t == "Face":
            if e.get("hidden"): L.add("face hidden")
            if e.get("front_material"): L.add("face front material")
            if e.get("back_material"): L.add("face back material")
            if e.get("inner_loops"): L.add("face with inner loops")
            if e.get("uv_front"): L.add("face uv_front")
            if e.get("uv_back"): L.add("face uv_back")
        elif t in ("Group", "ComponentInstance"):
            if e.get("hidden"): L.add(f"{t} hidden")
            if e.get("material"): L.add(f"{t} painted")
            tr = e.get("transformation")
            if tr and tr != [1.0, 0, 0, 0, 0, 1.0, 0, 0, 0, 0, 1.0, 0, 0, 0, 0, 1.0]:
                L.add(f"{t} non-identity transform")
                det = (tr[0] * (tr[5] * tr[10] - tr[6] * tr[9]) - tr[1] * (tr[4] * tr[10] - tr[6] * tr[8])
                       + tr[2] * (tr[4] * tr[9] - tr[5] * tr[8]))
                if det < 0: L.add("mirrored transform")
    return L


# majority units
dumps = {}
for n in names:
    p = f"corpus/model/{n}.json"
    if os.path.exists(p): dumps[n] = json.load(open(p))
cnt = collections.defaultdict(collections.Counter)
for d in dumps.values():
    for k, v in d["model"]["units"].items(): cnt[k][json.dumps(v)] += 1
major = {k: json.loads(c.most_common(1)[0][0]) for k, c in cnt.items()}

labels = {}
for n, f in zip(names, files):
    L = {"class: " + c for c in classes(f)}
    if n in dumps: L |= model_labels(dumps[n], major)
    L |= set(STRESS.get(n, []))
    labels[n] = L
nodump = [n for n in names if n not in dumps]
allL = sorted(set().union(*labels.values()))

if OUT:
    with open(OUT, "w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(["file", "size"] + allL)
        for n in names:
            w.writerow([n, size[n]] + [int(l in labels[n]) for l in allL])


def greedy(pool, pin="box"):
    cov, chosen = set(), []
    order = [pin] if pin in pool else []
    while True:
        if order:
            n = order.pop()
        else:
            best = max(((len(labels[x] - cov), -size[x], x) for x in pool if x not in chosen), default=None)
            if not best or best[0] == 0: break
            n = best[2]
        chosen.append(n); cov |= labels[n]
    return chosen, cov


def report(title, pool):
    chosen, cov = greedy(pool)
    target = set().union(*(labels[x] for x in pool))
    print(f"\n== {title}: {len(chosen)} files, {sum(size[x] for x in chosen):,} bytes, "
          f"{len(cov)}/{len(allL)} labels")
    for i, n in enumerate(chosen):
        others = set().union(*(labels[x] for x in chosen if x != n))
        uniq = sorted(labels[n] - others)
        print(f"{i+1:2}. {n} ({size[n]:,} B) labels={len(labels[n])} unique={uniq}")
    unc = sorted(set(allL) - cov)
    print("uncovered labels:", unc if unc else "none")
    return chosen


print(f"files: {len(names)}; labels: {len(allL)}; no model dump: {nodump}")
print("units majority:", json.dumps(major))
occ = collections.defaultdict(list)
for n in names:
    for l in labels[n]: occ[l].append(n)
print("\n== labels occurring in exactly one file")
for l in allL:
    if len(occ[l]) == 1: print(f"  {l}  <- {occ[l][0]}")
report("full cover (box pinned)", names)
report("cover excluding files > 1 MB", [n for n in names if size[n] <= MB])
print("\nexcluded >1MB:", [(n, size[n]) for n in names if size[n] > MB])
if OUT:
    print("matrix:", OUT)
