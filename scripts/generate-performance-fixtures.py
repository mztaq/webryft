"""Generate offline workloads into a NEW directory; never overwrite a project."""
import argparse
from pathlib import Path
import shutil

parser = argparse.ArgumentParser()
parser.add_argument("output", type=Path)
args = parser.parse_args()
args.output.mkdir(parents=True, exist_ok=False)
sizes = [10 * 1024, 100 * 1024, 1024 * 1024, 5 * 1024 * 1024, 16 * 1024 * 1024]
for size in sizes:
    directory = args.output / str(size)
    directory.mkdir()
    text = "Coastal fieldwork, Ελληνικά, العربية, 日本語, 🌊. " * 15
    header = "<!doctype html><html><head><meta charset='utf-8'><title>Offline performance fixture</title></head><body><h1 id='heading'>Coastal fieldwork</h1>\n"
    row = f"<p>{text}</p>\n"
    count = max(1, (size - len(header.encode()) - 14) // len(row.encode()))
    html = header + row * count + "</body></html>"
    (directory / "index.html").write_text(html, encoding="utf-8", newline="\n")
    css = ".coast {color:#24685e;margin:1rem;display:grid;grid-template-columns:1fr 2fr;}\n"
    js = "function coast(value) { return value.map(item => item * 2 + 1); }\n"
    (directory / "large.css").write_text(css * (size // len(css)), encoding="utf-8", newline="\n")
    (directory / "large.js").write_text(js * (size // len(js)), encoding="utf-8", newline="\n")
for count in [1000, 10000, 50000]:
    directory = args.output / f"elements-{count}"
    directory.mkdir()
    (directory / "index.html").write_text("<!doctype html><html><body>" + "<span>Coast</span>" * count + "</body></html>", encoding="utf-8", newline="\n")
image = Path(__file__).resolve().parent.parent / "tests/fixtures/igcse-site/images/coast.svg"
directory = args.output / "image-heavy"
directory.mkdir()
for index in range(96):
    shutil.copyfile(image, directory / f"coast-{index}.svg")
(directory / "index.html").write_text("<!doctype html><html><head><style>body{display:grid;grid-template-columns:repeat(4,1fr)}img{width:100%;height:auto}</style></head><body>" + "".join(f"<img src='coast-{i}.svg' alt='Coastal fieldwork {i}'>" for i in range(96)) + "</body></html>", encoding="utf-8", newline="\n")
directory = args.output / "script-heavy"
directory.mkdir()
script = "\n".join(f"function coast{i}(value) {{return value*{i}+1}}" for i in range(30000))
(directory / "site.js").write_text(script + "\ndocument.getElementById('status').textContent='Script workload complete';", encoding="utf-8", newline="\n")
(directory / "index.html").write_text("<!doctype html><html><head><script defer src='site.js'></script></head><body><h1>Script workload</h1><p id='status'>Design preview</p></body></html>", encoding="utf-8", newline="\n")
directory = args.output / "directory-10000"
directory.mkdir()
for index in range(10000):
    (directory / f"Coast_{index % 37}_{index}.html").write_text("<p>Coast</p>", encoding="utf-8", newline="\n")
print(args.output.resolve())
