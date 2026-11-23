#!/usr/bin/env python3
"""Unpack and pack the design preview docs/Siphon.html.

The file is a bundled export. Each screen is a gzip+base64 entry in the
"__bundler/manifest" script. The "__bundler/template" script holds the board
page (one iframe per screen) as a JSON string. "__bundler/page_order" lists the
screen ids in board order.

  unpack <html> <dir>             write <dir>/template.html, <dir>/page_order.json
                                  and <dir>/<id>.html for each screen
  pack <dir> <html> [--css FILE]  put the files from <dir> back into <html>
                                  --css: replace the app styles of each screen
                                  with FILE (the built CSS from `npm run build`).
                                  The screen keeps its own @font-face rules.

Only the Python standard library is used.
"""

import base64
import gzip
import json
import re
import sys
from pathlib import Path

SCRIPT = r'(<script type="__bundler/{name}">)(.*?)(</script>)'


def script_body(html: str, name: str) -> str:
    match = re.search(SCRIPT.format(name=re.escape(name)), html, re.S)
    if not match:
        sys.exit(f'error: no "__bundler/{name}" script in the file')
    return match.group(2)


def set_script_body(html: str, name: str, body: str) -> str:
    pattern = re.compile(SCRIPT.format(name=re.escape(name)), re.S)
    if not pattern.search(html):
        sys.exit(f'error: no "__bundler/{name}" script in the file')
    return pattern.sub(lambda m: m.group(1) + body + m.group(3), html, count=1)


def script_json(value) -> str:
    # "</" would close the <script> element early.
    return json.dumps(value, ensure_ascii=False).replace("</", "<\\u002F")


def unpack(src: Path, out: Path) -> None:
    html = src.read_text(encoding="utf-8")
    manifest = json.loads(script_body(html, "manifest"))
    order = json.loads(script_body(html, "page_order"))
    template = json.loads(script_body(html, "template"))
    out.mkdir(parents=True, exist_ok=True)
    (out / "template.html").write_text(template, encoding="utf-8")
    (out / "page_order.json").write_text(json.dumps(order, indent=2) + "\n", encoding="utf-8")
    titles = dict(re.findall(r'about:blank#([0-9a-f-]+)" title="([^"]*)"', template))
    for entry_id, entry in manifest.items():
        if entry["mime"] != "text/html":
            sys.exit(f"error: entry {entry_id} has mime {entry['mime']}; this script handles only text/html")
        data = base64.b64decode(entry["data"])
        if entry["compressed"]:
            data = gzip.decompress(data)
        (out / f"{entry_id}.html").write_bytes(data)
        print(f"{entry_id}.html  {titles.get(entry_id, '?')}")


FONT_FACE = re.compile(r"@font-face\s*\{[^}]*\}")


def replace_css(screen: str, css: str) -> str:
    match = re.search(r"(<style>)(.*?)(</style>)", screen, re.S)
    if not match:
        sys.exit("error: a screen has no <style> element")
    fonts = "\n".join(FONT_FACE.findall(match.group(2)))
    app_css = FONT_FACE.sub("", css).strip()
    return screen[: match.start(2)] + "\n" + fonts + "\n" + app_css + "\n" + screen[match.end(2) :]


def pack(src: Path, dest: Path, css_file: Path | None) -> None:
    html = dest.read_text(encoding="utf-8")
    manifest = json.loads(script_body(html, "manifest"))
    order = json.loads((src / "page_order.json").read_text(encoding="utf-8"))
    template = (src / "template.html").read_text(encoding="utf-8")
    css = css_file.read_text(encoding="utf-8") if css_file else None
    for entry_id in order:
        if f"about:blank#{entry_id}" not in template:
            sys.exit(f"error: template.html has no iframe for {entry_id}")
    new_manifest = {}
    for entry_id in order:
        screen = (src / f"{entry_id}.html").read_text(encoding="utf-8")
        if css is not None:
            screen = replace_css(screen, css)
        data = gzip.compress(screen.encode("utf-8"), mtime=0)
        new_manifest[entry_id] = {
            "mime": "text/html",
            "compressed": True,
            "data": base64.b64encode(data).decode("ascii"),
        }
    dropped = set(manifest) - set(new_manifest)
    if dropped:
        print("removed entries:", ", ".join(sorted(dropped)))
    html = set_script_body(html, "manifest", json.dumps(new_manifest))
    html = set_script_body(html, "page_order", json.dumps(order))
    html = set_script_body(html, "template", script_json(template))
    dest.write_text(html, encoding="utf-8")
    print(f"packed {len(order)} screens into {dest}")


def main(argv: list[str]) -> None:
    if len(argv) >= 3 and argv[0] == "unpack":
        unpack(Path(argv[1]), Path(argv[2]))
    elif len(argv) in (3, 5) and argv[0] == "pack":
        css = None
        if len(argv) == 5:
            if argv[3] != "--css":
                sys.exit(__doc__)
            css = Path(argv[4])
        pack(Path(argv[1]), Path(argv[2]), css)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
