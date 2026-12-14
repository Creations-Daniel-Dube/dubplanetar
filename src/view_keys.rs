// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-13        *
// ***************************************************
//! Touches maintenues pour zoomer, déplacer et tourner une vue.

/// Zoom multiplicatif par seconde de maintien (W / S).
const ZOOM_RATE: f64 = 0.85;
/// Déplacement à l'écran, en points par seconde (A / D), à zoom 1.
const PAN_PX_PER_SEC: f32 = 220.0;
/// Rotation de lacet, en radians par seconde (Q / E), à zoom 1.
const YAW_RAD_PER_SEC: f64 = 0.62;
/// Rotation de tangage, en radians par seconde (R / F), à zoom 1.
const PITCH_RAD_PER_SEC: f64 = 0.48;
/// Plancher : de très près, le mouvement reste possible.
const MOTION_SCALE_MIN: f32 = 0.16;
/// Évite un saut après une image trop longue.
const DT_MAX: f32 = 0.05;

const BLOCK_SALT: &str = "view-keys-blocked";

/// État des touches caméra pour l'image courante.
#[derive(Clone, Copy, Debug, Default)]
pub struct ViewKeys {
    pub dt: f32,
    pub zoom_in: bool,
    pub zoom_out: bool,
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub yaw_ccw: bool,
    pub yaw_cw: bool,
}

impl ViewKeys {
    pub fn any(self) -> bool {
        self.zoom_in
            || self.zoom_out
            || self.left
            || self.right
            || self.up
            || self.down
            || self.yaw_ccw
            || self.yaw_cw
    }

    /// Facteur de zoom : > 1 pour s'approcher.
    pub fn zoom_factor(self) -> f64 {
        let mut factor = 1.0;
        let step = ZOOM_RATE * f64::from(self.dt);
        if self.zoom_in {
            factor *= step.exp();
        }
        if self.zoom_out {
            factor *= (-step).exp();
        }
        factor
    }

    /// Déplacement caméra horizontal, en points écran.
    ///
    /// `x > 0` : la caméra va à gauche (même sens qu'un glisser souris vers la droite).
    /// Le pan vertical reste à la souris : R / F tournent la vue.
    pub fn pan_px(self) -> egui::Vec2 {
        self.pan_px_at(1.0)
    }

    /// Pan ralenti quand le zoom rapproche l'objet.
    pub fn pan_px_at(self, zoom: f64) -> egui::Vec2 {
        let step = PAN_PX_PER_SEC * self.dt * motion_scale(zoom);
        let mut delta = egui::Vec2::ZERO;
        if self.left {
            delta.x += step;
        }
        if self.right {
            delta.x -= step;
        }
        delta
    }

    /// Variation de lacet : E (horaire en vue polaire) augmente `yaw`.
    pub fn yaw_delta(self) -> f64 {
        self.yaw_delta_at(1.0)
    }

    pub fn yaw_delta_at(self, zoom: f64) -> f64 {
        let step = YAW_RAD_PER_SEC * f64::from(self.dt) * f64::from(motion_scale(zoom));
        let mut yaw = 0.0;
        if self.yaw_cw {
            yaw += step;
        }
        if self.yaw_ccw {
            yaw -= step;
        }
        yaw
    }

    /// Variation de tangage : R bascule vers le haut, comme un glisser droit vers le haut.
    pub fn pitch_delta(self) -> f64 {
        self.pitch_delta_at(1.0)
    }

    pub fn pitch_delta_at(self, zoom: f64) -> f64 {
        let step = PITCH_RAD_PER_SEC * f64::from(self.dt) * f64::from(motion_scale(zoom));
        let mut pitch = 0.0;
        if self.up {
            pitch += step;
        }
        if self.down {
            pitch -= step;
        }
        pitch
    }
}

/// Vitesse relative : 1 à zoom ≤ 1, puis 1/√zoom, sans descendre sous le plancher.
pub fn motion_scale(zoom: f64) -> f32 {
    let z = zoom.max(1.0);
    (1.0 / z.sqrt() as f32).clamp(MOTION_SCALE_MIN, 1.0)
}

/// Quand vrai, les panneaux ignorent les touches : la fenêtre Emplacement les prend.
pub fn set_blocked(ctx: &egui::Context, blocked: bool) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique(BLOCK_SALT), blocked));
}

fn blocked(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(egui::Id::unique(BLOCK_SALT)))
        .unwrap_or(false)
}

/// Lit les touches de la vue courante. Vide pendant une saisie, ou si bloqué.
pub fn read(ui: &egui::Ui) -> ViewKeys {
    if blocked(ui.ctx()) {
        return ViewKeys::default();
    }
    read_keys(ui)
}

/// Même lecture, sans le blocage Emplacement (carte de la fenêtre ouverte).
pub fn read_unblocked(ui: &egui::Ui) -> ViewKeys {
    read_keys(ui)
}

fn read_keys(ui: &egui::Ui) -> ViewKeys {
    // Un bouton ou une case peut garder le focus : seules les saisies retiennent les lettres.
    if ui.ctx().text_edit_focused() {
        return ViewKeys::default();
    }
    let dt = ui.input(|i| i.stable_dt).clamp(0.0, DT_MAX);
    let keys = ui.input(|i| ViewKeys {
        dt,
        zoom_in: i.key_down(egui::Key::W),
        zoom_out: i.key_down(egui::Key::S),
        left: i.key_down(egui::Key::A),
        right: i.key_down(egui::Key::D),
        up: i.key_down(egui::Key::R),
        down: i.key_down(egui::Key::F),
        yaw_ccw: i.key_down(egui::Key::Q),
        yaw_cw: i.key_down(egui::Key::E),
    });
    if keys.any() {
        ui.ctx().request_repaint();
    }
    keys
}

/// Applique le zoom clavier dans `[min, max]`.
pub fn apply_zoom(keys: ViewKeys, zoom: &mut f64, min: f64, max: f64) -> bool {
    let factor = keys.zoom_factor();
    if (factor - 1.0).abs() <= 1.0e-6 {
        return false;
    }
    let before = *zoom;
    *zoom = (*zoom * factor).clamp(min, max);
    (*zoom - before).abs() > 1.0e-9
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_in_grows_and_zoom_out_shrinks() {
        let mut keys = ViewKeys {
            dt: 0.05,
            zoom_in: true,
            ..ViewKeys::default()
        };
        assert!(keys.zoom_factor() > 1.0);
        keys.zoom_in = false;
        keys.zoom_out = true;
        assert!(keys.zoom_factor() < 1.0);
    }

    #[test]
    fn pan_left_matches_a_rightward_drag() {
        let keys = ViewKeys {
            dt: 0.05,
            left: true,
            ..ViewKeys::default()
        };
        assert!(keys.pan_px().x > 0.0);
        assert_eq!(keys.pan_px().y, 0.0);
    }

    #[test]
    fn clockwise_yaw_is_positive() {
        let keys = ViewKeys {
            dt: 0.05,
            yaw_cw: true,
            ..ViewKeys::default()
        };
        assert!(keys.yaw_delta() > 0.0);
    }

    #[test]
    fn pitch_up_is_positive_and_does_not_pan() {
        let keys = ViewKeys {
            dt: 0.05,
            up: true,
            ..ViewKeys::default()
        };
        assert!(keys.pitch_delta() > 0.0);
        assert_eq!(keys.pan_px(), egui::Vec2::ZERO);
    }

    #[test]
    fn close_zoom_slows_pan_and_rotation() {
        assert!((motion_scale(1.0) - 1.0).abs() < 1.0e-5);
        assert!(motion_scale(4.0) < motion_scale(1.0));
        assert!(motion_scale(100.0) >= MOTION_SCALE_MIN);
        let keys = ViewKeys {
            dt: 0.05,
            left: true,
            yaw_cw: true,
            up: true,
            ..ViewKeys::default()
        };
        assert!(keys.pan_px_at(8.0).x < keys.pan_px_at(1.0).x);
        assert!(keys.yaw_delta_at(8.0) < keys.yaw_delta_at(1.0));
        assert!(keys.pitch_delta_at(8.0) < keys.pitch_delta_at(1.0));
    }
}
