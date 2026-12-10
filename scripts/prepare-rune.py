"""Materialize the pinned, licensed Rune crate with Webryft's small layout patch.

Generated upstream sources stay outside Git, like Cargo's dependency cache. Internal
dependencies still use the same pinned Git source, so Rune Kit shares their types.
"""
import argparse
import io
import json
from pathlib import Path
import re
import subprocess
import tarfile
import tomllib

REVISION = "c3a8473772204814c96a0ed9a42609b9a5828e39"
URL = "https://github.com/anomalyco/rune"
ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "experimental/rune/.framework/rune"


def git(source, *arguments):
    return subprocess.check_output(["git", "-C", str(source), *arguments])


def toml(value):
    if isinstance(value, dict):
        return "{ " + ", ".join(f"{k} = {toml(v)}" for k, v in value.items()) + " }"
    if isinstance(value, list):
        return "[" + ", ".join(map(toml, value)) + "]"
    return json.dumps(value, ensure_ascii=False)


def manifest(crate, workspace):
    crate = crate.replace("\r\n", "\n")
    # Examples and upstream workspace-only tests are not application dependencies.
    crate = crate.split("[[example]]", 1)[0]
    package = workspace["workspace"]["package"]
    for field in ("edition", "license"):
        crate = crate.replace(f"{field}.workspace = true", f"{field} = {toml(package[field])}")

    def dependency(match):
        name, declaration = match.groups()
        local = tomllib.loads(f"value = {declaration}")["value"]
        inherited = workspace["workspace"]["dependencies"][name]
        value = {"version": inherited} if isinstance(inherited, str) else dict(inherited)
        if "path" in value:
            del value["path"]
            value.update(git=URL, rev=REVISION)
        local.pop("workspace")
        if "features" in local:
            local["features"] = list(dict.fromkeys(value.get("features", []) + local["features"]))
        value.update(local)
        return f"{name} = {toml(value)}"

    crate = re.sub(r"^([\w-]+) = (\{ workspace = true[^\n]+\})$", dependency, crate, flags=re.M)
    assert "workspace = true" not in crate
    for group, entries in workspace["workspace"].get("lints", {}).items():
        crate += f"\n[lints.{group}]\n" + "\n".join(f"{name} = {toml(value)}" for name, value in entries.items()) + "\n"
    return crate + "\n[workspace]\n"


def write(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.exists() or path.read_bytes() != content:
        path.write_bytes(content)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path)
    parser.add_argument("--baseline", action="store_true", help="Prepare unmodified layout for A/B measurements")
    parser.add_argument("--eager-input-fill", action="store_true", help="Keep upstream offscreen input filling for A/B measurements")
    args = parser.parse_args()
    candidates = [args.source] if args.source else [ROOT / ".references/rune", OUTPUT.parent / "upstream"]
    candidates += list((Path.home() / ".cargo/git/checkouts").glob("rune-*/*"))
    candidates += list((Path.home() / ".cargo/git/db").glob("rune-*"))
    source = next((p for p in candidates if p and p.exists() and subprocess.run(
        ["git", "-C", str(p), "cat-file", "-e", f"{REVISION}^{{commit}}"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0), None)
    if source is None:
        source = OUTPUT.parent / "upstream"
        if not (source / ".git").exists():
            source.mkdir(parents=True, exist_ok=True)
            subprocess.run(["git", "init", str(source)], check=True)
        subprocess.run(["git", "-C", str(source), "fetch", "--depth=1", URL, REVISION], check=True)
    workspace = tomllib.loads(git(source, "show", f"{REVISION}:Cargo.toml").decode())
    archive = git(source, "archive", REVISION, "crates/rune", "LICENSE")
    with tarfile.open(fileobj=io.BytesIO(archive)) as files:
        for member in files:
            if not member.isfile():
                continue
            path = Path(member.name)
            if member.name == "LICENSE":
                target = OUTPUT / "LICENSE"
            else:
                assert path.parts[:2] == ("crates", "rune") and ".." not in path.parts
                target = OUTPUT.joinpath(*path.parts[2:])
            data = files.extractfile(member).read()
            if target.name == "Cargo.toml" and target.parent == OUTPUT:
                data = manifest(data.decode(), workspace).encode()
            if member.name == "crates/rune/src/el/text_spec.rs" and not args.baseline:
                old = "(input || self.by_line) && self.wrap && !self.redacted"
                # Inputs can reuse explicit paragraphs without soft wrapping.
                # Static by-line texts keep the upstream wrapping requirement.
                new = "(input || (self.by_line && self.wrap)) && !self.redacted"
                text = data.decode()
                assert text.count(old) == 1, "Pinned layout guard changed; review the patch"
                data = text.replace(old, new).encode()
            if member.name == "crates/rune/src/runtime/text_fill.rs" and not args.baseline and not args.eager_input_fill:
                # Unwrapped inputs have fixed paragraph heights. Reuse Rune's
                # existing visible-line + one-viewport-margin fill path rather
                # than scheduling frames to shape the entire offscreen buffer.
                text = data.decode().replace("\r\n", "\n")
                replacements = [
                    ("if n.input.is_some() { return true; }",
                     "if n.input.is_some() && n.text.as_ref().is_none_or(|s| s.wrap) { return true; }"),
                    ("if self.tree.nodes[i].input.is_some() { return; }",
                     "if self.tree.nodes[i].input.is_some() && self.tree.nodes[i].text.as_ref().is_none_or(|s| s.wrap) { return; }"),
                    ("let is_input = self.tree.nodes[i].input.is_some();",
                     "let is_input = self.tree.nodes[i].input.is_some();\n            let fills_all = is_input && self.tree.nodes[i].text.as_ref().is_none_or(|s| s.wrap);"),
                    ("let eff_reach = match (is_input, reach)",
                     "let eff_reach = match (fills_all, reach)"),
                    ("if is_input {\n                more |= built.waiting();",
                     "if fills_all {\n                more |= built.waiting();"),
                ]
                for old, new in replacements:
                    assert text.count(old) == 1, "Pinned fill scheduler changed; review the patch"
                    text = text.replace(old, new)
                data = text.encode()
            write(target, data)
    mode = "baseline" if args.baseline else "unwrapped input paragraph reuse"
    print(f"Prepared Rune {REVISION} ({mode}): {OUTPUT}")


if __name__ == "__main__":
    main()
