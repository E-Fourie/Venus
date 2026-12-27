"""Prints the licence of every Rust library that goes into Venus, for the app to carry with it."""
import json, os, re, subprocess, sys

m = json.loads(subprocess.check_output(["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", "aarch64-apple-darwin", "--manifest-path", sys.argv[1]]))
print("Venus is built with these libraries. Each keeps its own licence.\n")
for p in sorted(m["packages"], key=lambda p: p["name"]):
    if p["source"] is None: continue
    d = os.path.dirname(p["manifest_path"])
    print("=" * 80 + f"\n{p['name']} {p['version']}  ({p['license'] or 'see below'})  {p['repository'] or ''}\n")
    for f in sorted(f for f in os.listdir(d) if re.match(r"(licen[cs]e|copying|notice|unlicense)", f, re.I) and os.path.isfile(os.path.join(d, f))):
        print(open(os.path.join(d, f), errors="replace").read().strip() + "\n")
