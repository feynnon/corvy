#!/usr/bin/env python3
"""The licences of everything a program is built from.

    licenses.py go FOLDER PACKAGE [TAGS]         one Go program, as JSON
    licenses.py cargo Cargo.toml PACKAGE [ARGS]  one Rust program, as JSON
    licenses.py text FILE.json…                  all of them, as one text

Go and Rust programs carry their libraries in them, so whoever passes the
programs on has to pass on these licences too. Only what is really compiled in
counts: no tests, no build tools, nothing for other systems.
"""
import json, os, pathlib, re, subprocess, sys

NAMES = re.compile(r"^(third[-_ ]party[-_ ]?)?(un)?(licen[cs]es?|copying|copyright|notices?|patents)([-_. ].*)?$", re.I)
CODE = re.compile(r"\.(go|rs|py|js|c|h|html)$", re.I)


def out(*cmd, cwd=None):
    return subprocess.run(cmd, cwd=cwd, check=True, stdout=subprocess.PIPE, text=True).stdout


def texts(folder):
    """The licence files at the top of a library, and in LICENSES/."""
    found = []
    for d in (pathlib.Path(folder), pathlib.Path(folder) / "LICENSES"):
        if d.is_dir():
            files = [f for f in sorted(d.iterdir()) if f.is_file() and not CODE.search(f.name)]
            found += [f for f in files if d.name == "LICENSES" or NAMES.match(f.name)]
    return [f.read_text(errors="replace").strip() for f in found]


def go(folder, package, tags=""):
    line = "{{with .Module}}{{.Path}}\t{{.Version}}\t{{if .Replace}}{{.Replace.Dir}}{{else}}{{.Dir}}{{end}}{{end}}"
    env = out("go", "env", "GOROOT", "GOVERSION", cwd=folder).split()
    parts = {("Go standard library", env[1]): env[0]}
    for l in out("go", "list", "-deps", "-tags", tags, "-f", line, package, cwd=folder).splitlines():
        if l.strip():
            name, version, where = l.split("\t")
            parts[(name, version)] = where
    return [{"name": n, "version": v, "licence": "", "texts": texts(d)} for (n, v), d in sorted(parts.items())]


def cargo(manifest, package, *args):
    host = re.search(r"host: (\S+)", out("rustc", "-vV", cwd=os.path.dirname(manifest) or ".")).group(1)
    meta = json.loads(out("cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", host,
                          "--manifest-path", manifest, *args, cwd=os.path.dirname(manifest) or "."))
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo = [p["id"] for p in meta["packages"] if p["name"] == package and p["id"] in meta["workspace_members"]]
    if not todo:
        sys.exit(f"no package {package} in {manifest}")
    seen = set()
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        for d in nodes[i]["deps"]:
            macro = any("proc-macro" in t["kind"] for t in packages[d["pkg"]]["targets"])
            if not macro and any(k["kind"] is None for k in d["dep_kinds"]):
                todo.append(d["pkg"])
    parts = []
    for i in seen:
        p = packages[i]
        folder = os.path.dirname(p["manifest_path"])
        found = texts(folder)
        if not found and i in meta["workspace_members"]:
            found = texts(meta["workspace_root"])
        parts.append({"name": p["name"], "version": p["version"], "licence": p["license"] or "", "texts": found,
                      "authors": p["authors"], "source": p["repository"] or ""})
    return sorted(parts, key=lambda p: (p["name"], p["version"]))


def text(files):
    """Each licence once, below the names of the libraries that have it."""
    parts, by_text = {}, {}
    for f in files:
        for p in json.load(open(f)):
            parts[(p["name"], p["version"])] = p
    bare = []
    for (name, version), p in sorted(parts.items()):
        for t in p["texts"]:
            key = re.sub(r"\s+", " ", t)
            # The Mozilla licence wants people told where the source is.
            where = f" (source: {p.get('source') or name})" if "Mozilla Public License" in t[:400] else ""
            by_text.setdefault(key, (t, []))[1].append(f"{name} {version}".strip() + where)
        if not p["texts"]:
            who = ", ".join(a.split(" <")[0] for a in p.get("authors", [])) or "its authors"
            bare.append(f"{name} {version}: {p['licence'] or 'see its source'}, by {who} {p.get('source', '')}".rstrip())
    rule = "\n" + "=" * 78 + "\n"
    yield "The libraries inside the programs that come with Corvy, and their licences.\n"
    for t, names in sorted(by_text.values(), key=lambda x: x[1][0].lower()):
        yield rule + "\n".join(sorted(set(names), key=str.lower)) + "\n" + "-" * 78 + "\n" + t + "\n"
    if bare:
        yield rule + "These come without a licence file. What their authors declare:\n\n" + "\n".join(bare) + "\n"


if __name__ == "__main__":
    kind, *args = sys.argv[1:] or [""]
    if kind in ("go", "cargo"):
        json.dump({"go": go, "cargo": cargo}[kind](*args), sys.stdout, indent=1)
    elif kind == "text":
        sys.stdout.writelines(text(args))
    else:
        sys.exit(__doc__)
