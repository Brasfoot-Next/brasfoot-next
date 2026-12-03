#!/usr/bin/env python3
"""Builds crates/app/assets/game.zip: the pictures and lists of the original game's jar that
the app shows, so that it works without the game installed (the web build, a fresh desktop).

    python3 tools/bundle/build.py [path/to/bf22-23-mod.jar]

Pictures are stored as they are (PNG is already compressed), text is deflated. Add a path to
ICONS when a screen starts using another icon of the jar.
"""
import os
import sys
import zipfile

ICONS = [
    "bolaouro.png",
    "bolaouro_s2.png",
    "estrela.png",
    "estrelared.png",
    "iconchecked.png",
    "iconmoneys.png",
    "icontusao.png",
    "trgen.png",
]


def wanted(name: str) -> bool:
    if name.startswith("aflags/") and name.endswith(".png"):
        return True
    if name.startswith("aicons/") and name[len("aicons/"):] in ICONS:
        return True
    return (name.startswith("arquivos/names/") or name.startswith("arquivos/surnames/")) and name.endswith(".txt")


def main() -> None:
    jar = sys.argv[1] if len(sys.argv) > 1 else os.path.expanduser("~/.local/share/brasfoot/bf22-23-mod.jar")
    root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    out = os.path.join(root, "crates/app/assets/game.zip")
    with zipfile.ZipFile(jar) as source, zipfile.ZipFile(out, "w") as target:
        names = sorted(n for n in source.namelist() if wanted(n))
        for name in names:
            method = zipfile.ZIP_STORED if name.endswith(".png") else zipfile.ZIP_DEFLATED
            info = zipfile.ZipInfo(name, date_time=(2000, 1, 1, 0, 0, 0))
            info.compress_type = method
            target.writestr(info, source.read(name), compresslevel=9 if method == zipfile.ZIP_DEFLATED else None)
    missing = [i for i in ICONS if f"aicons/{i}" not in names]
    if missing:
        sys.exit(f"not in the jar: {missing}")
    print(f"{out}: {len(names)} files, {os.path.getsize(out)} bytes")


if __name__ == "__main__":
    main()
