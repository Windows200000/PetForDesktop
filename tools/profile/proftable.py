"""Per-function CPU table from a samply profile.
usage: python proftable.py <profile.json.gz> <process name part> <samply load server url> [top N]
The server url is what `samply load --no-open` prints (http://127.0.0.1:PORT/TOKEN); it supplies the
function names. Self = CPU in the function itself; total = CPU in it and everything it calls.
Weights are each sample's thread CPU time, so waiting threads count nothing."""
import gzip, json, sys, urllib.request
from collections import Counter

path, want, server = sys.argv[1], sys.argv[2].lower(), sys.argv[3].rstrip("/")
top = int(sys.argv[4]) if len(sys.argv) > 4 else 40
d = json.load(gzip.open(path))
libs = d["libs"]
threads = [t for t in d["threads"] if want in str(t.get("processName", "")).lower()]

# pass 1: every (lib, address) on a stack that used CPU
need = {}
for th in threads:
    ft, fn, rt, stk, smp = th["frameTable"], th["funcTable"], th["resourceTable"], th["stackTable"], th["samples"]
    cpu = smp.get("threadCPUDelta") or [1] * smp["length"]
    for i in range(smp["length"]):
        s = smp["stack"][i]
        if s is None or not cpu[i]:
            continue
        while s is not None:
            f = stk["frame"][s]
            res = fn["resource"][ft["func"][f]]
            if res is not None and res >= 0 and rt["lib"][res] is not None:
                need.setdefault(rt["lib"][res], set()).add(ft["address"][f])
            s = stk["prefix"][s]

# symbolicate through samply's server (Tecken v5 API)
names = {}
for li, addrs in need.items():
    lib = libs[li]
    addrs = sorted(a for a in addrs if a is not None and a >= 0)
    for k in range(0, len(addrs), 2000):
        chunk = addrs[k:k + 2000]
        body = {"memoryMap": [[lib["debugName"], lib["breakpadId"]]], "stacks": [[[0, a] for a in chunk]]}
        req = urllib.request.Request(server + "/symbolicate/v5", data=json.dumps({"jobs": [body]}).encode(), headers={"Content-Type": "application/json"})
        try:
            r = json.load(urllib.request.urlopen(req, timeout=300))
            for a, fr in zip(chunk, r["results"][0]["stacks"][0]):
                if fr.get("function"):
                    names[(li, a)] = fr["function"]
        except Exception as e:
            print("symbols failed for", lib["name"], e)


def short(n):
    if len(n) > 19 and n[-19:-16] == "::h":
        n = n[:-19]
    return n[:120]


self_c, total_c, mod_c = Counter(), Counter(), Counter()
total = 0
t0, t1 = None, None
for th in threads:
    ft, fn, rt, stk, smp, strs = th["frameTable"], th["funcTable"], th["resourceTable"], th["stackTable"], th["samples"], th["stringArray"]
    cpu = smp.get("threadCPUDelta") or [1] * smp["length"]
    for i in range(smp["length"]):
        t = smp["time"][i]
        t0 = t if t0 is None else min(t0, t)
        t1 = t if t1 is None else max(t1, t)
        s, w = smp["stack"][i], cpu[i] or 0
        if s is None or not w:
            continue
        total += w
        seen, leaf = set(), True
        while s is not None:
            f = stk["frame"][s]
            func = ft["func"][f]
            res = fn["resource"][func]
            li = rt["lib"][res] if res is not None and res >= 0 else None
            mod = libs[li]["name"] if li is not None else "?"
            key = (short(names.get((li, ft["address"][f]), strs[fn["name"][func]])), mod)
            if leaf:
                self_c[key] += w
                mod_c[mod] += w
                leaf = False
            if key not in seen:
                total_c[key] += w
                seen.add(key)
            s = stk["prefix"][s]

secs = (t1 - t0) / 1000.0 if t0 is not None else 0
ms = total / 1000.0  # threadCPUDelta is in microseconds
print(f"process '{want}': {ms:.0f} ms CPU over {secs:.0f} s = {ms / secs / 10 if secs else 0:.3f} % of one core")
print("\nby module (self):")
for m, c in mod_c.most_common(12):
    print(f"  {c / 1000:9.1f} ms  {c * 100 / max(total, 1):5.1f} %  {m}")
for title, cnt in (("TOTAL (function + what it calls)", total_c), ("SELF (time in the function itself)", self_c)):
    print(f"\ntop {top} by {title}:")
    for (nm, m), c in cnt.most_common(top):
        print(f"  {c / 1000:9.1f} ms  {c * 100 / max(total, 1):5.1f} %  {nm}  [{m}]")
