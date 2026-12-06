// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-05        *
// ***************************************************
//! Taxonomie compositionnelle légère (A’Hearn / Lowell + comètes célèbres).
//!
//! Pas de fetch runtime : table embarquée pour piloter les couleurs de coma / queues.
//! Les comètes absentes retombent sur le fallback procédural de `comet_render`.

/// Classe optique simplifiée → axes de palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompositionClass {
    /// C₂/CN « normal » — coma souvent verdâtre.
    Typical,
    /// Pauvre en chaînes carbonées (C₂) — coma peu ou pas verte.
    CarbonChainDepleted,
    /// Poussière dominante — queues ambre / crème, gaz secondaire.
    Dusty,
    /// Gaz riche — coma C₂ forte, queue d’ions bien bleue.
    GasRich,
}

/// Entrée de lookup : sous-chaînes (minuscules) dans désignation ou nom.
struct TaxonomyEntry {
    needles: &'static [&'static str],
    class: CompositionClass,
}

/// Overrides connus (depleted Lowell + apparitions célèbres).
/// Les aiguilles numériques sont du type `21p/` / `21p ` pour éviter `2p` ⊂ `12p`.
const TAXONOMY: &[TaxonomyEntry] = &[
    // --- Carbon-chain depleted (A’Hearn / Lowell) ---
    TaxonomyEntry {
        needles: &["21p/", "21p ", "giacobini"],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &[
            "31p/",
            "31p ",
            "schwassmann-wachmann 2",
            "schwassmann–wachmann 2",
        ],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &["43p/", "43p ", "wolf-harrington", "wolf–harrington"],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &["57p/", "57p ", "du toit-neujmin", "du toit–neujmin"],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &[
            "73p/",
            "73p ",
            "schwassmann-wachmann 3",
            "schwassmann–wachmann 3",
        ],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &["87p/", "87p "],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &["101p/", "101p ", "chernykh"],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &["114p/", "114p ", "wiseman-skiff", "wiseman–skiff"],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &["123p/", "123p ", "west-hartley", "west–hartley"],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &["126p/", "126p "],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &["155p/", "155p "],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &["168p/", "168p ", "hergenrother"],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &["217p/", "217p "],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &["260p/", "260p "],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &["290p/", "290p ", "jager"],
        class: CompositionClass::CarbonChainDepleted,
    },
    TaxonomyEntry {
        needles: &["398p/", "398p ", "boattini"],
        class: CompositionClass::CarbonChainDepleted,
    },
    // --- Typical / green coma ---
    TaxonomyEntry {
        needles: &["c/2022 e3", "(ztf)"],
        class: CompositionClass::GasRich,
    },
    TaxonomyEntry {
        needles: &["c/2014 q2", "lovejoy"],
        class: CompositionClass::GasRich,
    },
    TaxonomyEntry {
        needles: &["c/1996 b2", "hyakutake"],
        class: CompositionClass::GasRich,
    },
    TaxonomyEntry {
        needles: &["46p/", "46p ", "wirtanen"],
        class: CompositionClass::Typical,
    },
    TaxonomyEntry {
        needles: &["103p/", "103p ", "hartley 2", "hartley"],
        class: CompositionClass::Typical,
    },
    TaxonomyEntry {
        needles: &["2p/", "2p ", "encke"],
        class: CompositionClass::Typical,
    },
    TaxonomyEntry {
        needles: &["9p/", "9p ", "tempel 1"],
        class: CompositionClass::Typical,
    },
    TaxonomyEntry {
        needles: &["19p/", "19p ", "borrelly"],
        class: CompositionClass::Typical,
    },
    TaxonomyEntry {
        needles: &["81p/", "81p ", "wild 2"],
        class: CompositionClass::Typical,
    },
    // --- Dusty ---
    TaxonomyEntry {
        needles: &["c/2006 p1"],
        class: CompositionClass::Dusty,
    },
    TaxonomyEntry {
        needles: &["c/2011 l4", "panstarrs"],
        class: CompositionClass::Dusty,
    },
    TaxonomyEntry {
        needles: &["c/2002 v1"],
        class: CompositionClass::Dusty,
    },
    TaxonomyEntry {
        needles: &["c/2013 a1", "siding spring"],
        class: CompositionClass::Dusty,
    },
    // Presets morphologiques — classes pour cohérence couleur.
    TaxonomyEntry {
        needles: &["hale-bopp", "hale bopp", "c/1995 o1"],
        class: CompositionClass::GasRich,
    },
    TaxonomyEntry {
        needles: &["neowise", "c/2020 f3"],
        class: CompositionClass::Dusty,
    },
    TaxonomyEntry {
        needles: &["67p/", "67p ", "churyumov"],
        class: CompositionClass::Typical,
    },
    TaxonomyEntry {
        needles: &["halley", "1p/", "1p "],
        class: CompositionClass::Typical,
    },
];

fn haystack_matches(hay: &str, needle: &str) -> bool {
    // Aiguilles `Np/` / `Np ` : frontières strictes pour éviter `2p` ⊂ `12p`.
    let numbered = needle
        .strip_suffix('/')
        .or_else(|| needle.strip_suffix(' '))
        .filter(|t| {
            t.ends_with('p')
                && t[..t.len() - 1].chars().all(|c| c.is_ascii_digit())
                && !t[..t.len() - 1].is_empty()
        });
    if let Some(token) = numbered {
        return numbered_p_token(hay, token);
    }
    hay.contains(needle)
}

fn numbered_p_token(hay: &str, token: &str) -> bool {
    let mut start = 0;
    while let Some(rel) = hay[start..].find(token) {
        let i = start + rel;
        let left_ok = i == 0 || !hay.as_bytes()[i - 1].is_ascii_digit();
        let end = i + token.len();
        let right_ok =
            end >= hay.len() || matches!(hay.as_bytes()[end], b'/' | b' ' | b')' | b'-' | b'|');
        if left_ok && right_ok {
            return true;
        }
        start = i + 1;
    }
    false
}

/// Résout la classe compositionnelle si la désignation / le nom matche.
pub fn resolve_composition(designation: &str) -> Option<CompositionClass> {
    let lower = designation.to_ascii_lowercase();
    for entry in TAXONOMY {
        for needle in entry.needles {
            if haystack_matches(&lower, needle) {
                return Some(entry.class);
            }
        }
    }
    None
}

/// Heuristique « périodique » (JFC) depuis la désignation seule — plus souvent depleted.
pub fn designation_looks_periodic(designation: &str) -> bool {
    let d = designation.trim();
    if let Some(c) = d.chars().next() {
        if c == 'P' || c == 'D' || c.is_ascii_digit() {
            return true;
        }
    }
    let lower = d.to_ascii_lowercase();
    if lower.starts_with("p/") || lower.starts_with("d/") {
        return true;
    }
    if let Some(head) = lower.split('/').next() {
        if let Some(rest) = head.strip_suffix('p') {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depleted_and_green_lookups() {
        assert_eq!(
            resolve_composition("21P/Giacobini-Zinner"),
            Some(CompositionClass::CarbonChainDepleted)
        );
        assert_eq!(
            resolve_composition("C/2022 E3 (ZTF)"),
            Some(CompositionClass::GasRich)
        );
        assert_eq!(
            resolve_composition("C/2020 F3 (NEOWISE)"),
            Some(CompositionClass::Dusty)
        );
        assert!(resolve_composition("C/2024 X9 (Unknown)").is_none());
    }

    #[test]
    fn numbered_needles_do_not_collide() {
        // `2p` ne doit pas avaler `12P` / `21P`.
        assert_eq!(
            resolve_composition("12P/Pons-Brooks"),
            None,
            "12P n'est pas dans la table"
        );
        assert_eq!(
            resolve_composition("2P/Encke"),
            Some(CompositionClass::Typical)
        );
        assert_eq!(
            resolve_composition("21P/Giacobini-Zinner"),
            Some(CompositionClass::CarbonChainDepleted)
        );
    }

    #[test]
    fn periodic_heuristic() {
        assert!(designation_looks_periodic("12P/Pons-Brooks"));
        assert!(designation_looks_periodic("67P/Churyumov-Gerasimenko"));
        assert!(!designation_looks_periodic("C/2020 F3 (NEOWISE)"));
    }
}
