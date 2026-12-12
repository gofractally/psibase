#!/usr/bin/env python3
"""Put the recorded runs into the page: page/template.html + runs/*.json -> page/market.html.

The page is then one file with no outside requests. Order: the scripted
scenarios first, then the random runs, then the attack examples.
"""
import json
import pathlib

root = pathlib.Path(__file__).resolve().parent.parent
order = ["r4-crash", "r4-locked-maker", "r4-tiny-relay", "r4-run-on-pool", "r4-jump-revert", "drift", "crash", "band", "redemption", "run-on-pool", "quiet", "partial-crash"]
files = sorted((f for f in root.glob("runs/*.json") if f.stem != "partial-drift"), key=lambda p: (order.index(p.stem) if p.stem in order else 100 + p.stem.startswith("attack"), p.stem))
runs = []
for f in files:
    json.loads(f.read_text())  # refuse a broken file here, not in the browser
    runs.append(f.read_text().strip().replace("</", "<\\/"))
template = (root / "page/template.html").read_text()
marker = "/*__RUNS__*/[]"
assert template.count(marker) == 1
out = root / "page/market.html"
out.write_text(template.replace(marker, "[\n" + ",\n".join(runs) + "\n]"))
print(f"{out}: {len(runs)} runs, {out.stat().st_size} bytes")
