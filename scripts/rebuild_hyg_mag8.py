#!/usr/bin/env python3
"""Régénère data/hyg_mag8.csv depuis HYG (noms IAU, Bayer/Flamsteed, HD).

Télécharge HYG v4.x si besoin, filtre mag ≤ 8, écrit
hip,ra,dec,mag,bv,proper,bf,hd (ra/dec en radians).
"""

from __future__ import annotations

import csv
import gzip
import math
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "data"
OUT = DATA / "hyg_mag8.csv"
RAW = DATA / "hyg_raw"
HYG_URL = (
    "https://codeberg.org/astronexus/hyg/media/branch/main/data/hyg/CURRENT/hyg_v44.csv.gz"
)
HYG_FALLBACK_URL = (
    "https://raw.githubusercontent.com/astronexus/HYG-Database/master/hyg/CURRENT/hygdata_v41.csv"
)
MAG_LIMIT = 8.0
DEG = math.pi / 180.0
HOUR_TO_RAD = math.pi / 12.0  # HYG ra est en heures


def download_url(url: str, dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp = dest.with_suffix(dest.suffix + ".part")
    print(f"téléchargement {url}", flush=True)
    with urllib.request.urlopen(url, timeout=180) as resp, tmp.open("wb") as fh:
        while True:
            chunk = resp.read(1024 * 1024)
            if not chunk:
                break
            fh.write(chunk)
            print(f"\r  {tmp.stat().st_size / 1e6:.1f} Mo", end="", flush=True)
    print(flush=True)
    # Git LFS pointer accidentally fetched
    head = tmp.read_bytes()[:20]
    if head.startswith(b"version https://git-lfs"):
        tmp.unlink(missing_ok=True)
        raise RuntimeError(f"pointeur Git LFS reçu pour {url}")
    tmp.replace(dest)


def download_hyg() -> Path:
    gz = RAW / "hyg_v44.csv.gz"
    if gz.exists() and gz.stat().st_size > 1_000_000:
        print(f"HYG déjà présent: {gz}", flush=True)
        return gz
    try:
        download_url(HYG_URL, gz)
        return gz
    except Exception as e:
        print(f"HYG v44 indisponible ({e}), bascule v41 CSV", flush=True)
    csv_path = RAW / "hygdata_v41.csv"
    if not (csv_path.exists() and csv_path.stat().st_size > 1_000_000):
        download_url(HYG_FALLBACK_URL, csv_path)
    return csv_path


def open_hyg(path: Path):
    if path.suffix == ".gz":
        return gzip.open(path, "rt", encoding="utf-8", newline="")
    return path.open(encoding="utf-8", newline="")


def parse_optional_u32(s: str) -> str:
    s = (s or "").strip()
    if not s:
        return ""
    try:
        return str(int(float(s)))
    except ValueError:
        return ""


def main() -> None:
    # Supprime un éventuel pointeur LFS d'un essai précédent.
    bad = RAW / "hyg_v44.csv.gz"
    if bad.exists() and bad.stat().st_size < 500:
        bad.unlink()

    src = download_hyg()
    rows: list[dict[str, str]] = []
    with open_hyg(src) as fh:
        reader = csv.DictReader(fh)
        for rec in reader:
            try:
                mag = float(rec.get("mag") or "99")
            except ValueError:
                continue
            if mag > MAG_LIMIT:
                continue
            # Sol et entrées sans position
            proper = (rec.get("proper") or "").strip()
            if proper == "Sol":
                continue
            try:
                # Prefer rarad/decrad when present; else ra(hours)/dec(deg).
                if rec.get("rarad") not in (None, "") and rec.get("decrad") not in (
                    None,
                    "",
                ):
                    ra = float(rec["rarad"])
                    dec = float(rec["decrad"])
                else:
                    ra = float(rec["ra"]) * HOUR_TO_RAD
                    dec = float(rec["dec"]) * DEG
            except (KeyError, ValueError):
                continue
            bv_s = (rec.get("ci") or "").strip()
            rows.append(
                {
                    "hip": parse_optional_u32(rec.get("hip") or ""),
                    "ra": f"{ra:.10f}",
                    "dec": f"{dec:.10f}",
                    "mag": f"{mag:.3f}",
                    "bv": bv_s,
                    "proper": proper,
                    "bf": (rec.get("bf") or "").strip(),
                    "hd": parse_optional_u32(rec.get("hd") or ""),
                }
            )

    if len(rows) < 30_000:
        raise SystemExit(f"trop peu d'étoiles HYG: {len(rows)}")

    OUT.parent.mkdir(parents=True, exist_ok=True)
    with OUT.open("w", encoding="utf-8", newline="") as fh:
        writer = csv.DictWriter(
            fh, fieldnames=["hip", "ra", "dec", "mag", "bv", "proper", "bf", "hd"]
        )
        writer.writeheader()
        writer.writerows(rows)

    named = sum(1 for r in rows if r["proper"])
    no_hip = sum(1 for r in rows if not r["hip"])
    print(
        f"écrit {OUT} · {len(rows):,} étoiles · {named:,} noms propres · "
        f"{no_hip:,} sans HIP",
        flush=True,
    )


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
