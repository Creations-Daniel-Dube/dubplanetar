// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-31        *
// ***************************************************
//! Paramètres visuelles du logiciel
//!
//! Les échelles d'étoiles valent 1.0, comme les défauts Stellarium.
//! Les facteurs de luminosité valent 1.0 pour conserver l'affichage actuel.
//! 2.0 double la grandeur concernée. Les valeurs ont une décimale : 1.0, 1.1, 2.5.
//! La carte Système Solaire reprend le portrait d'étoile commun, au champ de 70°.
//! L'écran Lune garde sa propre luminosité de Lune.

/// Échelle absolue des étoiles, comme Stellarium. 1.0 = défaut Stellarium.
pub const ECHELLE_ABSOLUE_ETOILES: f32 = 1.0;

/// Échelle relative des étoiles, comme Stellarium. 1.0 = défaut Stellarium.
/// Plus la valeur est haute, plus les étoiles brillantes grossissent par rapport aux faibles.
pub const ECHELLE_RELATIVE_ETOILES: f32 = 1.0;

/// Luminosité des planètes sur tous les écrans sauf la carte Système Solaire. 1.0 = luminosité actuelle.
pub const FACTEUR_LUMINOSITE_PLANETES: f32 = 1.0;

/// Luminosité des satellites des planètes, indépendante de celle des planètes. 1.0 = luminosité actuelle.
pub const FACTEUR_LUMINOSITE_SATELLITES: f32 = 1.0;

/// Luminosité de la Lune sur les écrans autres que l'écran Lune. 1.0 = luminosité actuelle.
pub const FACTEUR_LUMINOSITE_LUNE_HORS_ECRAN_LUNE: f32 = 1.0;

/// Gain de lumière d'une planète, hors carte Système Solaire.
pub fn lumiere_planete(gain: f32) -> f32 {
    gain * FACTEUR_LUMINOSITE_PLANETES
}

/// Gain de lumière d'un satellite de planète.
pub fn lumiere_satellite(gain: f32) -> f32 {
    gain * FACTEUR_LUMINOSITE_SATELLITES
}

/// Gain de lumière de la Lune, sauf sur l'écran Lune.
pub fn lumiere_lune_hors_ecran_lune(gain: f32) -> f32 {
    gain * FACTEUR_LUMINOSITE_LUNE_HORS_ECRAN_LUNE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facteurs_a_un_conservent_le_gain() {
        assert_eq!(ECHELLE_ABSOLUE_ETOILES, 1.0);
        assert_eq!(ECHELLE_RELATIVE_ETOILES, 1.0);
        assert_eq!(FACTEUR_LUMINOSITE_PLANETES, 1.0);
        assert_eq!(FACTEUR_LUMINOSITE_SATELLITES, 1.0);
        assert_eq!(FACTEUR_LUMINOSITE_LUNE_HORS_ECRAN_LUNE, 1.0);
        assert_eq!(lumiere_planete(1.32), 1.32);
        assert_eq!(lumiere_satellite(1.32), 1.32);
        assert_eq!(lumiere_lune_hors_ecran_lune(1.48), 1.48);
    }
}
