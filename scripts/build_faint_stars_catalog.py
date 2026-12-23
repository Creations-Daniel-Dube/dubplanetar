#!/usr/bin/env python3
"""Produit data/faint_mag12.bin (8 < V <= 12) à partir de Stellarium hip_gaia3.

Lit stars_2, stars_3 et stars_4 (magnitude jusqu'à 12), dédoublonne vs HYG, écrit le
binaire embarqué par dubPlanetar (FG12 v2 : Gaia, HIP, B−V).
Copie aussi name.fab → data/star_names.fab.
"""

from __future__ import annotations

import argparse
import json
import math
import os
import struct
import sys
import urllib.request
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "data"
RAW = DATA / "faint_raw"
STELLARIUM_CACHE = RAW / "stellarium"
HYG = DATA / "hyg_mag8.csv"
OUT = DATA / "faint_mag12.bin"
NAMES_OUT = DATA / "star_names.fab"

MAG_MIN = 8.0  # exclusif
MAG_MAX = 12.0  # inclus
MATCH_ARCSEC = 15.0  # Gaia / Stellarium vs positions HYG
MATCH_RAD = MATCH_ARCSEC / 206_264.806_247_096_36
DEG = math.pi / 180.0

MAGIC = b"FG12"
VERSION = 2
N_DEC = 180
N_RA = 360
# gaia u64, hip u32, ra f32, dec f32, mag f32, bv_milli i16
STAR_STRUCT = struct.Struct("<QIfffh")
HEADER_STRUCT = struct.Struct("<4sI I HH")
BV_UNKNOWN = -32768

FILE_MAGIC = 0x835F040A
FILE_MAGIC_OTHER = 0x0A045F83
FILE_MAGIC_NATIVE = 0x835F040B
STAR_CATALOG_JDEPOCH = 2457389.0
MAS2RAD = 4.8481368110953594e-9
AU = 149597870.691
JYEAR_SECONDS = 31557600.0
STAR1_STRUCT = struct.Struct("<qiiiiiihhHHhBH3s")
STAR2_STRUCT = struct.Struct("<qiiiihhHH")
STAR3_STRUCT = struct.Struct("<q3s3sBB")
STELLARIUM_RELEASE = "https://github.com/Stellarium/stellarium-data/releases/download/stars-3.0/"


def download(url: str, dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp = dest.with_suffix(dest.suffix + ".part")
    existing = tmp.stat().st_size if tmp.exists() else 0
    headers = {}
    if existing:
        headers["Range"] = f"bytes={existing}-"
    req = urllib.request.Request(url, headers=headers)
    print(f"téléchargement {url} -> {dest.name}", flush=True)
    with urllib.request.urlopen(req, timeout=120) as resp:
        mode = "ab" if existing and resp.status == 206 else "wb"
        if mode == "wb":
            existing = 0
        total = resp.headers.get("Content-Length")
        total_n = int(total) + existing if total else None
        written = existing
        with open(tmp, mode) as fh:
            while True:
                chunk = resp.read(1024 * 1024)
                if not chunk:
                    break
                fh.write(chunk)
                written += len(chunk)
                if total_n:
                    pct = 100.0 * written / total_n
                    print(
                        f"\r  {dest.name}: {written / 1e9:.2f}/{total_n / 1e9:.2f} Go ({pct:.1f}%)",
                        end="",
                        flush=True,
                    )
                else:
                    print(f"\r  {dest.name}: {written / 1e9:.2f} Go", end="", flush=True)
    print(flush=True)
    tmp.replace(dest)


def load_hyg() -> list[tuple[float, float]]:
    stars: list[tuple[float, float]] = []
    with HYG.open(encoding="utf-8") as fh:
        next(fh)
        for line in fh:
            parts = line.strip().split(",")
            if len(parts) < 4:
                continue
            try:
                mag = float(parts[3])
                ra = float(parts[1])
                dec = float(parts[2])
            except ValueError:
                continue
            if mag <= 8.0:
                stars.append((ra, dec))
    return stars


def cell_key(ra: float, dec: float) -> tuple[int, int]:
    dec_deg = dec / DEG
    ra_deg = (ra / DEG) % 360.0
    d = int(min(N_DEC - 1, max(0, math.floor(dec_deg + 90.0))))
    r = int(ra_deg) % N_RA
    return d, r


def angsep(ra1: float, dec1: float, ra2: float, dec2: float) -> float:
    sd = math.sin(0.5 * (dec2 - dec1))
    sr = math.sin(0.5 * (ra2 - ra1))
    a = sd * sd + math.cos(dec1) * math.cos(dec2) * sr * sr
    return 2.0 * math.asin(min(1.0, math.sqrt(max(0.0, a))))


def nearby_keys(ra: float, dec: float) -> list[tuple[int, int]]:
    d0, r0 = cell_key(ra, dec)
    keys = []
    for dd in (-1, 0, 1):
        d = d0 + dd
        if d < 0 or d >= N_DEC:
            continue
        for dr in (-1, 0, 1):
            keys.append((d, (r0 + dr) % N_RA))
    return keys


def bswap32(x: int) -> int:
    return int.from_bytes(x.to_bytes(4, "little"), "big")


def read_cat_u32(fh, swap: bool) -> int:
    (v,) = struct.unpack("<I", fh.read(4))
    return bswap32(v) if swap else v


def read_cat_f32(fh, swap: bool) -> float:
    bits = read_cat_u32(fh, swap)
    if swap:
        bits = struct.unpack("<I", struct.pack(">I", bits))[0]
    return struct.unpack("<f", struct.pack("<I", bits))[0]


def nr_of_zones(level: int) -> int:
    return (20 << (level << 1)) + 1


def rect_to_sphe(u: tuple[float, float, float]) -> tuple[float, float]:
    x, y, z = u
    ra = math.atan2(y, x)
    if ra < 0:
        ra += 2.0 * math.pi
    de = math.asin(max(-1.0, min(1.0, z)))
    return ra, de


def star1_fields(blob: bytes, dyrs: float = 0.0) -> tuple[int, int, float, float, float, int]:
    (
        gaia,
        x0,
        x1,
        x2,
        dx0,
        dx1,
        dx2,
        b_v,
        vmag,
        plx_u,
        _plx_err_u,
        rv_u,
        _sp,
        _obj,
        hip_bytes,
    ) = STAR1_STRUCT.unpack(blob)
    mag = vmag / 1000.0
    r0, r1, r2 = x0 / 2.0e9, x1 / 2.0e9, x2 / 2.0e9
    pm0, pm1, pm2 = dx0 / 1000.0, dx1 / 1000.0, dx2 / 1000.0
    plx = plx_u * 0.02
    rv = rv_u / 10.0
    hip_combined = hip_bytes[0] | (hip_bytes[1] << 8) | (hip_bytes[2] << 16)
    hip = hip_combined >> 5
    bv_milli = int(b_v)

    if x2 != 0 or dx2 != 0:
        have_plx = plx != 0.0
        plx_eff = plx if have_plx else 1.0
        pmvec = [pm0 * MAS2RAD, pm1 * MAS2RAD, pm2 * MAS2RAD]
        pmr0 = rv * plx_eff / (AU / JYEAR_SECONDS) * MAS2RAD
        pmtotsqr = pmvec[0] ** 2 + pmvec[1] ** 2 + pmvec[2] ** 2
        f2 = 1.0 / (1.0 + 2.0 * pmr0 * dyrs + (pmtotsqr + pmr0 * pmr0) * dyrs * dyrs)
        f = math.sqrt(f2)
        u = (
            (r0 * (1.0 + pmr0 * dyrs) + pmvec[0] * dyrs) * f,
            (r1 * (1.0 + pmr0 * dyrs) + pmvec[1] * dyrs) * f,
            (r2 * (1.0 + pmr0 * dyrs) + pmvec[2] * dyrs) * f,
        )
        ra, de = rect_to_sphe(u)
        return gaia, hip, ra, de, mag, bv_milli

    if dx0 != 0 or dx1 != 0:
        ra = r0 + dyrs * pm0 * MAS2RAD
        de = r1 + dyrs * pm1 * MAS2RAD
        return gaia, hip, ra, de, mag, bv_milli

    return gaia, hip, r0, r1, mag, bv_milli


def star2_fields(blob: bytes, dyrs: float = 0.0) -> tuple[int, int, float, float, float, int]:
    gaia, x0, x1, dx0, dx1, b_v, vmag, _plx, _plx_err = STAR2_STRUCT.unpack(blob)
    ra = x0 * MAS2RAD + dyrs * (dx0 / 1000.0) * MAS2RAD
    de = x1 * MAS2RAD + dyrs * (dx1 / 1000.0) * MAS2RAD
    return gaia, 0, ra, de, vmag / 1000.0, int(b_v)


def star3_fields(blob: bytes) -> tuple[int, int, float, float, float, int]:
    gaia, x0_b, x1_b, b_v, vmag_b = STAR3_STRUCT.unpack(blob)
    x0 = x0_b[0] | (x0_b[1] << 8) | (x0_b[2] << 16)
    x1 = x1_b[0] | (x1_b[1] << 8) | (x1_b[2] << 16)
    ra = x0 * 100.0 * MAS2RAD
    de = (x1 - 90.0 * 36000.0) * 100.0 * MAS2RAD
    mag = (vmag_b * 20 + 16000) / 1000.0
    # Stellarium: (0.025 * b_v) - 1.0  → millimag
    bv = 0.025 * b_v - 1.0
    bv_milli = int(round(bv * 1000.0))
    return gaia, 0, ra, de, mag, bv_milli


def rec_from_star(
    gaia_id: int, hip: int, ra: float, dec: float, mag: float, bv_milli: int
) -> tuple[int, int, float, float, float, int] | None:
    if not (MAG_MIN < mag <= MAG_MAX):
        return None
    if mag >= 90.0:
        return None
    if gaia_id == 0:
        # Identifiant obligatoire : pas de CRC silencieux.
        return None
    if bv_milli <= -9000 or bv_milli >= 9000:
        bv_milli = BV_UNKNOWN
    return gaia_id, hip, ra, dec, mag, bv_milli


def stellarium_catalog_dirs() -> list[Path]:
    roots: list[Path] = []
    extra_installs = [
        Path(r"D:\Program Files") / "Stellarium" / "stars" / "hip_gaia3",
        Path(os.environ.get("ProgramFiles", r"C:\Program Files")) / "Stellarium" / "stars" / "hip_gaia3",
        Path(os.environ.get("ProgramFiles(x86)", "")) / "Stellarium" / "stars" / "hip_gaia3",
    ]
    for base in (
        *extra_installs,
        Path(os.environ.get("APPDATA", "")) / "Stellarium" / "stars" / "hip_gaia3",
        STELLARIUM_CACHE,
    ):
        if not base:
            continue
        if (base / "starsConfig.json").exists() or (base / "defaultStarsConfig.json").exists():
            roots.append(base)
    return roots


def load_stellarium_config(cat_dir: Path) -> dict:
    for name in ("starsConfig.json", "defaultStarsConfig.json"):
        path = cat_dir / name
        if path.exists():
            return json.loads(path.read_text(encoding="utf-8"))
    raise FileNotFoundError(f"starsConfig.json introuvable dans {cat_dir}")


def catalogs_for_mag_range(config: dict) -> list[dict]:
    out: list[dict] = []
    for entry in config.get("catalogs", ()):
        mag_lo, mag_hi = entry.get("magRange", (99.0, -99.0))
        if mag_lo < MAG_MAX and mag_hi > MAG_MIN:
            out.append(entry)
    return out


def resolve_cat_path(cat_dir: Path, entry: dict) -> Path | None:
    name = entry.get("fileName", "")
    for path in (cat_dir / name,):
        if path.is_file():
            return path
    stem = name.split("_", 1)[0] if "_" in name else name
    matches = sorted(cat_dir.glob(f"{stem}_*.cat"))
    for path in matches:
        if path.name == name:
            return path
    if len(matches) == 1:
        return matches[0]
    return None


def iter_stellarium_cat(path: Path):
    star_size_by_type = {0: 48, 1: 32, 2: 16}
    with path.open("rb") as fh:
        magic = read_cat_u32(fh, False)
        swap = magic == FILE_MAGIC_OTHER
        if magic in (FILE_MAGIC, FILE_MAGIC_NATIVE):
            swap = False
        elif not swap:
            raise ValueError(f"{path.name}: magic catalogue invalide ({magic:#x})")
        cat_type = read_cat_u32(fh, swap)
        major = read_cat_u32(fh, swap)
        minor = read_cat_u32(fh, swap)
        level = read_cat_u32(fh, swap)
        mag_min_header = read_cat_u32(fh, swap)
        epoch_jd = read_cat_f32(fh, swap)
        if abs(epoch_jd - STAR_CATALOG_JDEPOCH) > 0.5:
            raise ValueError(f"{path.name}: époque JD {epoch_jd} ≠ {STAR_CATALOG_JDEPOCH}")
        star_size = star_size_by_type.get(cat_type)
        if star_size is None:
            raise ValueError(f"{path.name}: type catalogue inconnu {cat_type}")
        nz = nr_of_zones(level)
        zone_sizes = [read_cat_u32(fh, swap) for _ in range(nz)]
        nr_stars = sum(zone_sizes)
        print(
            f"  {path.name}: type {cat_type} v{major}_{minor} · "
            f"level {level} · mag_min {mag_min_header / 1000:.2f} · {nr_stars:,} étoiles",
            flush=True,
        )
        count = 0
        for zsize in zone_sizes:
            if zsize == 0:
                continue
            block = fh.read(zsize * star_size)
            if len(block) != zsize * star_size:
                raise OSError(f"{path.name}: lecture tronquée")
            for i in range(zsize):
                blob = block[i * star_size : (i + 1) * star_size]
                if cat_type == 0:
                    gaia, hip, ra, de, mag, bv_milli = star1_fields(blob)
                elif cat_type == 1:
                    gaia, hip, ra, de, mag, bv_milli = star2_fields(blob)
                else:
                    gaia, hip, ra, de, mag, bv_milli = star3_fields(blob)
                count += 1
                if count % 500_000 == 0:
                    print(f"    … {count:,}/{nr_stars:,}", flush=True)
                yield gaia, hip, ra, de, mag, bv_milli


def iter_stellarium_records(cat_dir: Path, download_missing: bool):
    config = load_stellarium_config(cat_dir)
    entries = catalogs_for_mag_range(config)
    if not entries:
        raise SystemExit("aucun fichier Stellarium ne couvre 8 < mag ≤ 12")
    print(f"Stellarium {cat_dir} · {len(entries)} fichier(s) pour mag ≤ 12", flush=True)

    for entry in entries:
        path = resolve_cat_path(cat_dir, entry)
        if path is None:
            url = entry.get("url") or (STELLARIUM_RELEASE + entry.get("fileName", ""))
            dest = cat_dir / entry["fileName"]
            if download_missing and url:
                download(url, dest)
                path = dest if dest.exists() else None
        if path is None:
            raise SystemExit(
                f"manquant: {entry.get('fileName')} dans {cat_dir} "
                "(téléchargez-le depuis Stellarium ou --download-missing)"
            )
        print(f"lecture {path.name}", flush=True)
        for gaia, hip, ra, de, mag, bv_milli in iter_stellarium_cat(path):
            rec = rec_from_star(gaia, hip, ra, de, mag, bv_milli)
            if rec is not None:
                yield rec


def copy_name_fab(cat_dir: Path) -> None:
    src = cat_dir / "name.fab"
    if not src.is_file():
        print(f"avertissement: {src} introuvable", flush=True)
        return
    NAMES_OUT.write_bytes(src.read_bytes())
    print(f"copié {src} → {NAMES_OUT}", flush=True)


def build_from_records(records, cat_dir: Path | None = None) -> None:
    hyg = load_hyg()
    hyg_index: dict[tuple[int, int], list[tuple[float, float]]] = defaultdict(list)
    for ra, dec in hyg:
        hyg_index[cell_key(ra, dec)].append((ra, dec))
    print(f"HYG mag<=8: {len(hyg)} étoiles")

    # (gaia, hip, ra, dec, mag, bv_milli)
    kept: list[tuple[int, int, float, float, float, int]] = []
    seen_ids: set[int] = set()
    faint_index: dict[tuple[int, int], list[int]] = defaultdict(list)
    skipped_hyg = 0
    skipped_dup = 0
    accepted_mag = 0
    with_bv = 0

    def near_hyg(ra: float, dec: float) -> bool:
        for key in nearby_keys(ra, dec):
            for hra, hdec in hyg_index.get(key, ()):
                if angsep(ra, dec, hra, hdec) <= MATCH_RAD:
                    return True
        return False

    def near_kept(ra: float, dec: float) -> bool:
        for key in nearby_keys(ra, dec):
            for idx in faint_index.get(key, ()):
                _, _, ora, odec, _, _ = kept[idx]
                if angsep(ra, dec, ora, odec) <= MATCH_RAD:
                    return True
        return False

    for rec in records:
        accepted_mag += 1
        gaia, hip, ra, dec, mag, bv_milli = rec
        if gaia in seen_ids:
            skipped_dup += 1
            continue
        if near_hyg(ra, dec):
            skipped_hyg += 1
            seen_ids.add(gaia)
            continue
        if near_kept(ra, dec):
            skipped_dup += 1
            seen_ids.add(gaia)
            continue
        seen_ids.add(gaia)
        faint_index[cell_key(ra, dec)].append(len(kept))
        kept.append(rec)
        if bv_milli != BV_UNKNOWN:
            with_bv += 1
        if accepted_mag % 200_000 == 0:
            print(
                f"  mag OK {accepted_mag:,} · retenues {len(kept):,} · HYG {skipped_hyg:,} · doublons {skipped_dup:,}",
                flush=True,
            )

    print(
        f"8<V<=12 {accepted_mag:,} · retenues {len(kept):,} · "
        f"HYG {skipped_hyg:,} · doublons {skipped_dup:,} · B−V {with_bv:,}"
    )
    if len(kept) < 100_000:
        raise SystemExit("trop peu d'étoiles faibles retenues")

    buckets: dict[tuple[int, int], list[tuple[int, int, float, float, float, int]]] = defaultdict(
        list
    )
    for rec in kept:
        buckets[cell_key(rec[2], rec[3])].append(rec)

    ordered: list[tuple[int, int, float, float, float, int]] = []
    index = [(0, 0)] * (N_DEC * N_RA)
    for d in range(N_DEC):
        for r in range(N_RA):
            start = len(ordered)
            stars = buckets.get((d, r), [])
            ordered.extend(stars)
            index[d * N_RA + r] = (start, len(stars))

    OUT.parent.mkdir(parents=True, exist_ok=True)
    with OUT.open("wb") as fh:
        fh.write(HEADER_STRUCT.pack(MAGIC, VERSION, len(ordered), N_DEC, N_RA))
        for start, count in index:
            fh.write(struct.pack("<II", start, count))
        for gaia, hip, ra, dec, mag, bv_milli in ordered:
            fh.write(STAR_STRUCT.pack(gaia, hip, ra, dec, mag, bv_milli))
    size_mb = OUT.stat().st_size / (1024 * 1024)
    print(f"écrit {OUT} · {len(ordered):,} étoiles · {size_mb:.1f} Mo")
    if OUT.stat().st_size > 95 * 1024 * 1024:
        raise SystemExit("fichier trop proche de la limite GitHub 100 Mo")
    if cat_dir is not None:
        copy_name_fab(cat_dir)


def build_from_stellarium(cat_dir: Path | None, download_missing: bool) -> None:
    dirs = [cat_dir] if cat_dir else stellarium_catalog_dirs()
    if not dirs:
        raise SystemExit(
            "catalogue Stellarium introuvable. Indiquez --stellarium-dir ou placez les .cat dans "
            f"{STELLARIUM_CACHE}"
        )
    for directory in dirs:
        try:
            build_from_records(
                iter_stellarium_records(directory, download_missing),
                cat_dir=directory,
            )
            return
        except FileNotFoundError:
            continue
    raise SystemExit("starsConfig.json introuvable dans les dossiers Stellarium listés")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--stellarium-dir",
        type=Path,
        help="dossier stars/hip_gaia3 (Program Files ou %%AppData%%)",
    )
    parser.add_argument(
        "--download-missing",
        action="store_true",
        help="télécharger les .cat manquants (URL du starsConfig.json)",
    )
    args = parser.parse_args()
    build_from_stellarium(args.stellarium_dir, args.download_missing)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)