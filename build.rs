// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-21        *
// ***************************************************
//! Embarque l'icône Windows, le catalogue HYG (mag ≤ 8) et les étoiles faibles (8 < mag ≤ 12).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const MAG_LIMIT: f32 = 8.0;

#[derive(Serialize, Deserialize)]
struct Star {
    hip: Option<u32>,
    ra: f64,
    dec: f64,
    mag: f32,
    bv: Option<f32>,
    proper: Option<String>,
    bf: Option<String>,
    hd: Option<u32>,
}

fn main() {
    println!("cargo:rerun-if-changed=images/dubPlanetar.ico");
    println!("cargo:rerun-if-changed=data/hyg_mag8.csv");
    println!("cargo:rerun-if-changed=data/faint_mag12.bin");
    println!("cargo:rerun-if-changed=data/star_names.fab");
    println!("cargo:rerun-if-changed=build.rs");

    build_star_catalog();
    embed_faint_catalog();
    embed_star_names();

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_icon();
    }
}

fn build_star_catalog() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let csv_path = manifest.join("data").join("hyg_mag8.csv");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("stars_mag8.bin");
    let stars = load_hyg_csv(&csv_path);
    assert!(
        !stars.is_empty(),
        "catalogue HYG mag≤{MAG_LIMIT} vide après lecture"
    );
    let bytes = postcard::to_allocvec(&stars).expect("sérialisation postcard des étoiles");
    std::fs::write(&out, bytes).expect("écriture de stars_mag8.bin");
}

fn optional_string(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

fn load_hyg_csv(path: &Path) -> Vec<Star> {
    let mut reader = csv::Reader::from_path(path).unwrap_or_else(|e| {
        panic!("impossible de lire {}: {e}", path.display());
    });
    let mut stars = Vec::with_capacity(45_000);
    for (i, row) in reader.records().enumerate() {
        let record = row.unwrap_or_else(|e| panic!("CSV ligne {}: {e}", i + 2));
        // hip, ra, dec, mag, bv, proper, bf, hd
        let hip = record.get(0).and_then(|s| {
            let s = s.trim();
            if s.is_empty() {
                None
            } else {
                s.parse::<u32>().ok()
            }
        });
        let ra: f64 = record
            .get(1)
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or_else(|| panic!("CSV ligne {}: ra invalide", i + 2));
        let dec: f64 = record
            .get(2)
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or_else(|| panic!("CSV ligne {}: dec invalide", i + 2));
        let mag: f32 = record
            .get(3)
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or_else(|| panic!("CSV ligne {}: mag invalide", i + 2));
        if mag > MAG_LIMIT {
            continue;
        }
        let bv = record.get(4).and_then(|s| {
            let s = s.trim();
            if s.is_empty() {
                None
            } else {
                s.parse::<f32>().ok()
            }
        });
        let proper = record.get(5).and_then(optional_string);
        let bf = record.get(6).and_then(optional_string);
        let hd = record.get(7).and_then(|s| {
            let s = s.trim();
            if s.is_empty() {
                None
            } else {
                s.parse::<u32>().ok()
            }
        });
        stars.push(Star {
            hip,
            ra,
            dec,
            mag,
            bv,
            proper,
            bf,
            hd,
        });
    }
    if stars.is_empty() {
        panic!("aucune étoile lue depuis {}", path.display());
    }
    stars
}

fn embed_faint_catalog() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let src = manifest.join("data").join("faint_mag12.bin");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("faint_mag12.bin");
    std::fs::copy(&src, &out).unwrap_or_else(|e| {
        panic!("impossible de copier {}: {e}", src.display());
    });
}

fn embed_star_names() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let src = manifest.join("data").join("star_names.fab");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("star_names.fab");
    if src.exists() {
        std::fs::copy(&src, &out).unwrap_or_else(|e| {
            panic!("impossible de copier {}: {e}", src.display());
        });
    } else {
        // Fichier optionnel tant que le rebuild faint n'a pas copié name.fab.
        std::fs::write(&out, b"# empty\n").expect("écriture star_names.fab vide");
    }
}

fn embed_windows_icon() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ico = Path::new(&manifest).join("images").join("dubPlanetar.ico");
    let ico = ico.to_string_lossy().replace('\\', "/");
    let rc = out.join("resource.rc");
    std::fs::write(&rc, format!("1 ICON \"{ico}\"\n")).expect("écriture du fichier de ressources");

    let obj = out.join("resource.o");
    let windres = if cfg!(windows) {
        "windres.exe"
    } else {
        "windres"
    };
    let status = std::process::Command::new(windres)
        .arg(&rc)
        .arg(&obj)
        .status()
        .expect("windres est introuvable");
    if !status.success() {
        panic!("windres n'a pas pu compiler l'icône");
    }

    let lib = out.join("libresource.a");
    let ar = if cfg!(windows) { "ar.exe" } else { "ar" };
    let status = std::process::Command::new(ar)
        .arg("rcs")
        .arg(&lib)
        .arg(&obj)
        .status()
        .expect("ar est introuvable");
    if !status.success() {
        panic!("ar n'a pas pu archiver l'icône");
    }

    println!("cargo:rustc-link-search=native={}", out.display());
    // Sans +whole-archive, ld --gc-sections jette l'icône : rien dans le
    // programme ne la référence.
    println!("cargo:rustc-link-lib=static:+whole-archive=resource");
}
