"""Resume pad173 en recorridos ABBA terminados. Sólo lee la carpeta local."""
import argparse
from pathlib import Path
import re

WINDOW = re.compile(
    r"^\[pad173\] .*?perf=(\d+) .*?giros=(\d+) aplazados=(\d+) "
    r".*?swaps=(\d+) perdidos=(\d+) hid_swap=(\d+)@(\d+) "
    r"tramos_ms=(\d+)/(\d+)/(\d+)", re.MULTILINE
)


def summarize(folder):
    path = folder / "latido.txt"
    if not path.is_file():
        return "pendiente"
    text = path.read_text(errors="replace")
    limits = re.findall(
        r"recorrido desde el juego (andando|terminado) \(frame presentado (\d+)\)", text
    )
    if [key for key, _ in limits] != ["andando", "terminado"]:
        return "recorrido sin delimitar"
    start, end = (int(frame) for _, frame in limits)
    windows = [tuple(map(int, row)) for row in WINDOW.findall(text) if start <= int(row[0]) <= end]
    if not windows:
        return "sin ventanas pad173 en el recorrido"
    turns, deferred, swaps, lost = (sum(row[i] for row in windows) for i in range(1, 5))
    counts = f"ventanas={len(windows)} giros={turns} aplazados={deferred} swaps={swaps} perdidos={lost}"
    if not swaps:
        return counts + " sin giros presentados"
    peak = max((row for row in windows if row[3]), key=lambda row: row[5])
    total, frame, read, submit, present = peak[5:]
    return f"{counts} max_ms={total} main={frame} tramos_ms={read}/{submit}/{present}"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tanda", type=Path)
    args = parser.parse_args()
    if not args.tanda.is_dir():
        parser.error("No existe la carpeta de la tanda")
    for name in ("a1m", "b1m", "b2m", "a2m"):
        print(name, summarize(args.tanda / name))
