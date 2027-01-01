// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-22        *
// ***************************************************
//! Système solaire en vue 3D GPU, à la date partagée.
//! Le Soleil est une source de lumière ; les étiquettes restent en egui.
//! Comètes MPC (noyau + queues) filtrées autour de la date d'observation.

#[cfg(test)]
use image::RgbaImage;
use std::collections::HashMap;
use std::f64::consts::FRAC_PI_2;

use crate::animation;
use crate::bodies::{self, Body};
use chrono::{Datelike, Local, Timelike};

use crate::comet_catalog::{self, CatalogStatus, CometElements, CometStore};
use crate::comet_ephemeris;
use crate::comet_render;
use crate::comet_view_window::CometViewWindow;
#[cfg(test)]
use crate::ephemeris::Orientation;
use crate::ephemeris::{self, Vec3};
use crate::panel::Panel;
use crate::planet_view_window::PlanetViewWindow;
use crate::solar_system_gpu::{
    CometInstance, GlobeDraw, LineStrip, SceneFrame, SolarSystemGpu, ecliptic_orientation,
    ortho_view_proj,
};
use crate::state::{self, Observation, Playback, YEAR_MAX, YEAR_MIN};
use crate::view_keys;

const HEADER_H: f32 = 148.0;
/// Seuil par défaut : n'afficher que les comètes avec m estimée ≤ cette valeur.
const COMET_MAG_LIMIT_DEFAULT: f32 = 12.0;
const COMET_MAG_LIMIT_MIN: f32 = 0.0;
/// Au-delà de 20 : H catalogue jusqu'à ~23 + pente n élevée (ex. n=16) à r ≤ 8 UA
/// → m ≈ H + 5 log₁₀(Δ) + 2.5 n log₁₀(r) peut atteindre ~64.
const COMET_MAG_LIMIT_MAX: f32 = 65.0;
/// Lignes max dans le popup de recherche (le filtre réduit déjà le catalogue).
const COMET_SEARCH_LIST_CAP: usize = 200;
const LABEL: egui::Color32 = egui::Color32::from_rgb(235, 235, 240);
const DIM: egui::Color32 = egui::Color32::from_rgb(180, 190, 205);
const SKY_GREEN: egui::Color32 = egui::Color32::from_rgb(40, 220, 80);
/// Gris de même luminosité que le cyan rgb(56, 196, 214), distinct du bleu acier des comètes.
const ORBIT: egui::Color32 = egui::Color32::from_rgb(168, 168, 168);
/// Bleu acier foncé : visible sur le fond d'étoiles, distinct du gris des planètes.
const COMET_ORBIT: egui::Color32 = egui::Color32::from_rgb(46, 58, 76);
const COMET_LABEL: egui::Color32 = egui::Color32::from_rgb(110, 155, 175);
const COMET_BANNER: egui::Color32 = egui::Color32::from_rgb(255, 220, 40);
const COMET_BANNER_TEXT: egui::Color32 = egui::Color32::from_rgb(20, 20, 10);
const RESET_ZOOM: &str = "Grossissement par défaut";

/// Champ en UA à zoom = 1 (Neptune ~30 UA + marge).
const FIELD_AU: f64 = 70.0;
const ZOOM_MIN: f64 = 0.5;
/// Quasi illimité : à 2e5 le champ ≈ 0,00035 UA (échelle satellite / proche orbite).
const ZOOM_MAX: f64 = 200_000.0;
const ORBIT_SAMPLES: usize = 288;
/// Échantillons de l'orbite lunaire sur une lunaison (même fenêtre que le suivi satellites).
const MOON_ORBIT_SAMPLES: usize = 180;
const MOON_ORBIT_HALF_DAYS: f64 = 13.65;
/// Centre de la Lune, en rayons terrestres affichés sur la carte.
const MOON_DISPLAY_DISTANCE_R: f64 = 2.0;
/// Plus dense + anomalie vraie (voir `comet_ephemeris::sample_orbit`) → arcs moins « cassés ».
const COMET_ORBIT_SAMPLES: usize = 720;
const DAYS_PER_YEAR: f64 = 365.25;

/// Taille d'affichage du Soleil à luminosité = 1 (halo inclus).
const SUN_DISPLAY_PX: f32 = 200.0;
const SUN_DISPLAY_MIN_PX: f32 = 90.0;
const SUN_DISPLAY_MAX_PX: f32 = 720.0;
/// Défaut du curseur « Luminosité Soleil ». 8 est le maximum du curseur.
const SUN_BRIGHTNESS_DEFAULT: f32 = 8.0;
/// Halo max, en fraction d'UA à l'écran, dès que l'orbite terrestre est assez large.
const SUN_HALO_MAX_AU: f32 = 0.28;
/// De loin, le Soleil reste une étoile brillante (ordre de la magnitude −5).
const SUN_STAR_HALO_PX: f32 = 16.0;
const SUN_STAR_CORE_PX: f32 = 3.4;
/// Comète assez brillante pour le sprite coma + queues. Au-delà : petit point.
const COMET_LUMINOUS_MAG: f64 = 5.0;
const SUN_BRIGHTNESS_MIN: f32 = 0.2;
const SUN_BRIGHTNESS_MAX: f32 = 8.0;

/// Résolution globe de base (loin / petit à l'écran). Conservée pour les tests du disque CPU.
#[cfg(test)]
const DISC_RASTER_MIN: usize = 64;
/// Plafond au zoom max : 1:1 avec le diamètre affiché (jusqu'à ~1024 px).
const DISC_RASTER_MAX: usize = 1024;
#[cfg(test)]
const DISC_BLUR: i32 = 2;
#[cfg(test)]
const RING_RGB: [f32; 3] = [230.0 / 255.0, 206.0 / 255.0, 150.0 / 255.0];

const PLANETS: [Body; 8] = [
    Body::Mercury,
    Body::Venus,
    Body::Earth,
    Body::Mars,
    Body::Jupiter,
    Body::Saturn,
    Body::Uranus,
    Body::Neptune,
];

/// Centre de rotation / ancrage de la vue (Soleil par défaut).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum OrbitFocus {
    #[default]
    Sun,
    Body(Body),
    Comet(String),
}

/// Tri de la liste de recherche de comètes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum CometSearchSort {
    #[default]
    Perihelion,
    Name,
}

struct CometSearchEntry {
    designation: String,
    label: String,
    tp_jd: f64,
    date_ymd: String,
}

pub struct SolarSystemPanel {
    zoom: f64,
    pan_x_au: f64,
    pan_y_au: f64,
    /// Rotation autour de +Z (rad).
    yaw: f64,
    /// −π/2 = vue du pôle Nord écliptique.
    pitch: f64,
    /// Objet autour duquel yaw/pitch orbitent (reste fixe à l'écran si pan = 0).
    orbit_focus: OrbitFocus,
    show_orbits: bool,
    show_comet_orbits: bool,
    show_comets: bool,
    /// Noms du Soleil et des planètes, à côté des objets.
    show_labels: bool,
    /// Noms des comètes, à côté des objets assez brillants.
    show_comet_labels: bool,
    /// Afficher aussi les périodiques (P/, nP/) — décoché = moins de trafic.
    show_periodic_comets: bool,
    /// N'afficher que les comètes avec magnitude estimée ≤ cette limite (plus petit = plus brillant).
    comet_mag_limit: f32,
    /// Curseur de luminosité du Soleil (1 = référence).
    sun_brightness: f32,
    orbits: HashMap<Body, Vec<[f64; 3]>>,
    orbits_day: Option<i64>,
    /// Directions géocentriques unitaires, écliptique J2000. Le rayon suit le zoom.
    moon_orbit_dirs: Vec<Vec3>,
    moon_orbit_day: Option<i64>,
    selected: Option<Body>,
    planet_view: PlanetViewWindow,
    catalog: CometStore,
    visible_comets: Vec<CometElements>,
    visible_day: Option<i64>,
    comet_orbits: HashMap<String, Vec<[f64; 3]>>,
    selected_comet: Option<CometElements>,
    comet_view: CometViewWindow,
    was_loading_comets: bool,
    /// Filtre texte (nom / désignation) pour aller au périhélie.
    comet_search_query: String,
    comet_search_sort: CometSearchSort,
    comet_search_cache: Vec<CometSearchEntry>,
    /// Clé du dernier rebuild : (query, sort, taille catalogue Ready).
    comet_search_cache_key: Option<(String, CometSearchSort, usize)>,
    render_state: Option<egui_wgpu::RenderState>,
    gpu: Option<SolarSystemGpu>,
    gpu_error: Option<String>,
    /// Orbites déjà converties. La rotation ne fait que changer la caméra.
    line_cache: Vec<LineStrip>,
    line_key: Option<LineCacheKey>,
    line_gen: u64,
}

#[derive(Clone, PartialEq)]
struct LineCacheKey {
    day: i64,
    /// Minute julienne : le foyer bouge pendant l'animation, pas pendant la rotation.
    minute: i64,
    show_orbits: bool,
    show_comet_orbits: bool,
    show_comets: bool,
    show_periodic: bool,
    mag_q: i32,
    focus: OrbitFocus,
    selected: Option<String>,
    /// L'orbite lunaire a un rayon d'écran : elle change avec le zoom et la vue.
    zoom_q: i64,
    px_per_au_q: i64,
}

impl SolarSystemPanel {
    pub fn new(catalog: CometStore, render_state: Option<egui_wgpu::RenderState>) -> Self {
        Self {
            zoom: 1.0,
            pan_x_au: 0.0,
            pan_y_au: 0.0,
            yaw: 0.0,
            pitch: -FRAC_PI_2,
            orbit_focus: OrbitFocus::Sun,
            show_orbits: true,
            show_comet_orbits: true,
            show_comets: true,
            show_labels: true,
            show_comet_labels: true,
            show_periodic_comets: false,
            comet_mag_limit: COMET_MAG_LIMIT_DEFAULT,
            sun_brightness: SUN_BRIGHTNESS_DEFAULT,
            orbits: HashMap::new(),
            orbits_day: None,
            moon_orbit_dirs: Vec::new(),
            moon_orbit_day: None,
            selected: None,
            planet_view: PlanetViewWindow::new(),
            catalog,
            visible_comets: Vec::new(),
            visible_day: None,
            comet_orbits: HashMap::new(),
            selected_comet: None,
            comet_view: CometViewWindow::new(),
            was_loading_comets: true,
            comet_search_query: String::new(),
            comet_search_sort: CometSearchSort::Perihelion,
            comet_search_cache: Vec::new(),
            comet_search_cache_key: None,
            render_state,
            gpu: None,
            gpu_error: None,
            line_cache: Vec::new(),
            line_key: None,
            line_gen: 0,
        }
    }

    fn ensure_gpu(&mut self) {
        if self.gpu.is_some() || self.gpu_error.is_some() {
            return;
        }
        let Some(state) = self.render_state.clone() else {
            self.gpu_error = Some("Rendu GPU indisponible.".to_owned());
            return;
        };
        match SolarSystemGpu::new(state) {
            Ok(gpu) => self.gpu = Some(gpu),
            Err(err) => self.gpu_error = Some(err),
        }
    }
}

/// Le halo grossit avec la luminosité (racine pour rester lisible aux fortes valeurs).
fn sun_display_px(brightness: f32) -> f32 {
    (SUN_DISPLAY_PX * brightness.sqrt()).clamp(SUN_DISPLAY_MIN_PX, SUN_DISPLAY_MAX_PX)
}

/// Rayons écran du noyau et du halo, en pixels physiques.
///
/// De près, la taille suit le curseur. Dès que les orbites intérieures sont
/// lisibles, le halo reste dedans. De très loin, le Soleil garde l'éclat
/// d'une étoile de magnitude −5.
fn sun_screen_px(brightness: f32, px_per_au: f64, ppp: f32) -> (f32, f32) {
    let ppp = ppp.max(0.5);
    let close_diam = sun_display_px(brightness) * ppp;
    let close_halo = close_diam * 0.55;
    let close_core = close_diam * 0.10;
    let star_halo = SUN_STAR_HALO_PX * ppp * brightness.sqrt().clamp(0.7, 1.6);
    let star_core = SUN_STAR_CORE_PX * ppp;
    let orbit_halo = (px_per_au as f32) * ppp * SUN_HALO_MAX_AU;
    let capped = close_halo.min(orbit_halo.max(star_halo));
    let halo = capped.max(star_halo);
    let star = sun_star_amount(brightness, px_per_au, ppp);
    let disk_core = close_core.min(halo * 0.42).max(star_core.min(halo * 0.42));
    let star_core_px = (1.5 * ppp).min(halo * 0.18);
    let core = disk_core + (star_core_px - disk_core) * star;
    (core, halo)
}

/// 1 = étoile lointaine, 0 = disque de près. La transition s'étale sur plusieurs crans de molette.
fn sun_star_amount(brightness: f32, px_per_au: f64, ppp: f32) -> f32 {
    let ppp = ppp.max(0.5);
    let close_halo = sun_display_px(brightness) * ppp * 0.55;
    let orbit_halo = (px_per_au as f32) * ppp * SUN_HALO_MAX_AU;
    let ratio = orbit_halo / close_halo.max(1.0);
    let t = ((ratio - 0.42) / (1.45 - 0.42)).clamp(0.0, 1.0);
    let disk = t * t * (3.0 - 2.0 * t);
    1.0 - disk
}

/// Couleur de trait pour le GPU : RVB non prémultiplié, car le mélange multiplie déjà par l'alpha.
fn line_color(color: egui::Color32) -> [f32; 4] {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    [
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        f32::from(a) / 255.0,
    ]
}

/// Rayon d'un point de comète faible, en pixels. Visible, et plus petit si la magnitude baisse.
fn faint_comet_radius_px(mag: f64) -> f32 {
    let m = mag.clamp(COMET_LUMINOUS_MAG, 20.0);
    let t = ((20.0 - m) / (20.0 - COMET_LUMINOUS_MAG)) as f32;
    (2.1 + 2.4 * t).clamp(2.1, 4.5)
}

#[cfg(test)]
/// Direction L (surface → Soleil) en espace caméra.
///
/// Le signe de Y est choisi avec l'UV Y inversé à l'affichage pour que le
/// croissant regarde le Soleil à l'écran (tests `crescent_faces_*`).
fn light_dir_cam(pos_ecl: Vec3, cam: &Camera) -> Vec3 {
    let to_sun = (-pos_ecl).normalized();
    Vec3::new(
        to_sun.dot(cam.right),
        -to_sun.dot(cam.up),
        -to_sun.dot(cam.look),
    )
    .normalized()
}

struct Camera {
    right: Vec3,
    up: Vec3,
    look: Vec3,
}

impl Camera {
    /// `pitch = −π/2` : dessus (XY écliptique, depuis +Z). `yaw` tourne autour de +Z.
    /// `pitch = 0` : tranche de l'écliptique, nord (+Z) vers le haut de l'écran.
    fn from_angles(yaw: f64, pitch: f64) -> Self {
        let c = yaw.cos();
        let s = yaw.sin();
        // Angle 0 quand pitch = −π/2 → projection identité sur XY.
        let angle = pitch + FRAC_PI_2;
        let cp = angle.cos();
        let sp = angle.sin();
        // Base orthonormée droite : right × look = up.
        // pitch = −π/2 → cp=1,sp=0 : right/up = XY, look = −Z (vue depuis le nord).
        let right = Vec3::new(c, s, 0.0);
        let look = Vec3::new(-s * sp, c * sp, -cp);
        let up = Vec3::new(-s * cp, c * cp, sp);
        Self { right, up, look }
    }

    fn project(&self, p: Vec3) -> (f64, f64, f64) {
        (p.dot(self.right), p.dot(self.up), p.dot(self.look))
    }

    /// Projection relative au centre de rotation `focus` (écliptique UA).
    fn project_about(&self, p: Vec3, focus: Vec3) -> (f64, f64, f64) {
        self.project(p - focus)
    }
}

impl Panel for SolarSystemPanel {
    fn id(&self) -> &'static str {
        "solar-system"
    }

    fn label(&self) -> &'static str {
        "Système Solaire"
    }

    fn ui(&mut self, ui: &mut egui::Ui, observation: &mut Observation) {
        let full = ui.available_rect_before_wrap();
        if full.width() < 200.0 || full.height() < 240.0 {
            return;
        }
        ui.allocate_rect(full, egui::Sense::hover());

        let content = animation::content_rect(full);
        let painter = ui.painter().clone();
        // Recherche avant le JD : un saut au périhélie doit cadrer la même frame.
        self.comet_search_ui(ui, full, observation);
        let jd = ephemeris::julian_day_utc(observation.when.with_timezone(&chrono::Utc));
        let day = jd.floor() as i64;
        paint_header(&painter, full, observation);

        let room = map_room(content);
        let response = ui.interact(
            room,
            ui.scope_id().with("solar-system-map"),
            egui::Sense::click_and_drag(),
        );

        magnify(ui, response.hovered(), &mut self.zoom);
        let side = f64::from(room.width().min(room.height()));
        let px_per_au = (side / FIELD_AU) * self.zoom;

        // Rotation : bouton droit.
        if response.hovered() && ui.input(|i| i.pointer.button_down(egui::PointerButton::Secondary))
        {
            let delta = ui.input(|i| i.pointer.delta());
            self.yaw += f64::from(delta.x) * 0.008;
            // Souris vers le haut (delta.y < 0) : on bascule du pôle nord vers la tranche.
            self.pitch = (self.pitch - f64::from(delta.y) * 0.008).clamp(-FRAC_PI_2, FRAC_PI_2);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if response.dragged_by(egui::PointerButton::Primary) && px_per_au > 0.0 {
            let delta = response.drag_delta();
            self.pan_x_au -= f64::from(delta.x) / px_per_au;
            self.pan_y_au += f64::from(delta.y) / px_per_au;
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }

        let keys = view_keys::read(ui);
        if keys.any() {
            view_keys::apply_zoom(keys, &mut self.zoom, ZOOM_MIN, ZOOM_MAX);
            let px_per_au = (side / FIELD_AU) * self.zoom;
            if px_per_au > 0.0 {
                let delta = keys.pan_px_at(self.zoom);
                self.pan_x_au -= f64::from(delta.x) / px_per_au;
                self.pan_y_au += f64::from(delta.y) / px_per_au;
            }
            self.yaw += keys.yaw_delta_at(self.zoom);
            self.pitch = (self.pitch + keys.pitch_delta_at(self.zoom)).clamp(-FRAC_PI_2, FRAC_PI_2);
        }
        let px_per_au = (side / FIELD_AU) * self.zoom;

        ui.put(
            egui::Rect::from_min_size(
                egui::pos2(full.left() + 16.0, full.top() + 86.0),
                egui::vec2(158.0, 22.0),
            ),
            egui::Checkbox::new(&mut self.show_comets, "Afficher les comètes"),
        );
        ui.put(
            egui::Rect::from_min_size(
                egui::pos2(full.left() + 180.0, full.top() + 86.0),
                egui::vec2(158.0, 22.0),
            ),
            egui::Checkbox::new(&mut self.show_orbits, "Orbites des planètes"),
        );
        ui.put(
            egui::Rect::from_min_size(
                egui::pos2(full.left() + 344.0, full.top() + 86.0),
                egui::vec2(152.0, 22.0),
            ),
            egui::Checkbox::new(&mut self.show_labels, "Étiquettes planètes"),
        );
        ui.add_enabled_ui(self.show_comets, |ui| {
            ui.put(
                egui::Rect::from_min_size(
                    egui::pos2(full.left() + 502.0, full.top() + 86.0),
                    egui::vec2(160.0, 22.0),
                ),
                egui::Checkbox::new(&mut self.show_comet_orbits, "Orbites des comètes"),
            );
            ui.put(
                egui::Rect::from_min_size(
                    egui::pos2(full.left() + 668.0, full.top() + 86.0),
                    egui::vec2(156.0, 22.0),
                ),
                egui::Checkbox::new(&mut self.show_comet_labels, "Étiquettes comètes"),
            );
            ui.put(
                egui::Rect::from_min_size(
                    egui::pos2(full.left() + 830.0, full.top() + 84.0),
                    egui::vec2(230.0, 26.0),
                ),
                egui::Slider::new(
                    &mut self.comet_mag_limit,
                    COMET_MAG_LIMIT_MIN..=COMET_MAG_LIMIT_MAX,
                )
                .text("Magnitude ≤")
                .fixed_decimals(0),
            );
            ui.put(
                egui::Rect::from_min_size(
                    egui::pos2(full.left() + 16.0, full.top() + 114.0),
                    egui::vec2(158.0, 22.0),
                ),
                egui::Checkbox::new(&mut self.show_periodic_comets, "Comète périodique"),
            );
        });
        if !self.show_comets
            || (!self.show_periodic_comets
                && self
                    .selected_comet
                    .as_ref()
                    .is_some_and(CometElements::is_periodic))
        {
            self.selected_comet = None;
        }
        if let Some(c) = &self.selected_comet {
            let too_faint = comet_ephemeris::predicted_magnitude(c, jd)
                .is_some_and(|m| m > f64::from(self.comet_mag_limit));
            if too_faint {
                self.selected_comet = None;
            }
        }
        let reset_rect = reset_zoom_rect(ui, full);
        ui.put(
            egui::Rect::from_min_size(
                egui::pos2(reset_rect.left() - 12.0 - 280.0, full.top() + 84.0),
                egui::vec2(280.0, 26.0),
            ),
            egui::Slider::new(
                &mut self.sun_brightness,
                SUN_BRIGHTNESS_MIN..=SUN_BRIGHTNESS_MAX,
            )
            .text("Luminosité Soleil"),
        );
        place_reset_button(
            ui,
            reset_rect,
            &mut self.zoom,
            &mut self.pan_x_au,
            &mut self.pan_y_au,
            &mut self.yaw,
            &mut self.pitch,
            &mut self.orbit_focus,
        );

        self.ensure_orbits(jd, day);
        self.ensure_moon_orbit(jd, day);
        let comet_status = self.sync_comets(jd, day, ui.ctx());

        let cam = Camera::from_angles(self.yaw, self.pitch);
        let size_scale = self.zoom.sqrt().clamp(0.7, 28.0);
        let focus = self.focus_ecliptic(jd, size_scale, px_per_au);
        let view = room.center();
        let pan_x = self.pan_x_au;
        let pan_y = self.pan_y_au;
        let to_screen = |x_cam: f64, y_cam: f64| -> egui::Pos2 {
            egui::pos2(
                view.x + ((x_cam - pan_x) * px_per_au) as f32,
                view.y - ((y_cam - pan_y) * px_per_au) as f32,
            )
        };

        let clip = painter.with_clip_rect(room);
        clip.rect_filled(room, 0.0, egui::Color32::BLACK);
        let right_eq = ephemeris::ecliptic_to_equatorial(cam.right);
        let up_eq = ephemeris::ecliptic_to_equatorial(cam.up);
        let look_eq = ephemeris::ecliptic_to_equatorial(cam.look);
        let mag_limit = f64::from(self.comet_mag_limit);
        let ppp = ui.ctx().pixels_per_point();
        let (sun_core_px, sun_halo_px) = sun_screen_px(self.sun_brightness, px_per_au, ppp);
        let sun_halo_pt = sun_halo_px / ppp.max(0.5);
        let rel = |p: Vec3| p - focus;

        let mut markers: Vec<Marker> = Vec::with_capacity(PLANETS.len() + 2);
        let (sx, sy, sz) = cam.project_about(Vec3::new(0.0, 0.0, 0.0), focus);
        markers.push(Marker {
            body: None,
            screen: to_screen(sx, sy),
            depth: sz,
            radius: sun_halo_pt,
        });
        for body in PLANETS {
            let pos = ephemeris::heliocentric_ecliptic(body, jd);
            let (x, y, z) = cam.project_about(pos, focus);
            let r = planet_visual_radius_px(body, size_scale);
            markers.push(Marker {
                body: Some(body),
                screen: to_screen(x, y),
                depth: z,
                radius: r,
            });
        }
        let earth_r_au = earth_display_radius_au(size_scale, px_per_au);
        let moon_pos = moon_display_pos(jd, earth_r_au);
        {
            let (x, y, z) = cam.project_about(moon_pos, focus);
            markers.push(Marker {
                body: Some(Body::Moon),
                screen: to_screen(x, y),
                depth: z,
                radius: moon_visual_radius_px(size_scale),
            });
        }

        let line_key = LineCacheKey {
            day,
            minute: (jd * 1440.0).round() as i64,
            show_orbits: self.show_orbits,
            show_comet_orbits: self.show_comet_orbits,
            show_comets: self.show_comets,
            show_periodic: self.show_periodic_comets,
            mag_q: (self.comet_mag_limit * 10.0).round() as i32,
            focus: self.orbit_focus.clone(),
            selected: self.selected_comet.as_ref().map(|c| c.designation.clone()),
            zoom_q: (self.zoom * 1_000.0).round() as i64,
            px_per_au_q: (px_per_au * 1_000.0).round() as i64,
        };
        if self.line_key.as_ref() != Some(&line_key) {
            let mut lines = Vec::new();
            if self.show_orbits {
                for body in PLANETS {
                    if let Some(pts) = self.orbits.get(&body) {
                        lines.push(LineStrip {
                            points: pts
                                .iter()
                                .map(|p| rel(Vec3::new(p[0], p[1], p[2])))
                                .collect(),
                            color: line_color(ORBIT),
                            close: true,
                        });
                    }
                }
                if !self.moon_orbit_dirs.is_empty() {
                    let earth = ephemeris::heliocentric_ecliptic(Body::Earth, jd);
                    let orbit_r = MOON_DISPLAY_DISTANCE_R * earth_r_au;
                    lines.push(LineStrip {
                        points: self
                            .moon_orbit_dirs
                            .iter()
                            .map(|dir| rel(earth + *dir * orbit_r))
                            .collect(),
                        color: line_color(ORBIT),
                        close: true,
                    });
                }
            }
            if self.show_comet_orbits && self.show_comets {
                for comet in &self.visible_comets {
                    if !self.comet_drawn(comet, jd, mag_limit) {
                        continue;
                    }
                    if let Some(pts) = self.comet_orbits.get(&comet.designation) {
                        lines.push(LineStrip {
                            points: pts
                                .iter()
                                .map(|p| rel(Vec3::new(p[0], p[1], p[2])))
                                .collect(),
                            color: line_color(COMET_ORBIT),
                            close: false,
                        });
                    }
                }
            }
            self.line_cache = lines;
            self.line_key = Some(line_key);
            self.line_gen = self.line_gen.wrapping_add(1);
        }

        let mut globes = Vec::new();
        for body in PLANETS {
            let pos = ephemeris::heliocentric_ecliptic(body, jd);
            let display_r = planet_visual_radius_px(body, size_scale);
            let extent = bodies::outer_radius(body.ring_zones()).max(1.0) as f32;
            let globe_r_px = display_r / extent;
            let orientation =
                ecliptic_orientation(ephemeris::map_disc_orientation(body, jd, pos, cam.look));
            let albedo = body.albedo();
            globes.push(GlobeDraw {
                body,
                center: rel(pos),
                radius_au: (globe_r_px / px_per_au as f32).max(1.0e-6),
                orientation,
                to_sun: (-pos).normalized(),
                lon_offset: body.texture_lon_offset() as f32,
                albedo: [
                    f32::from(albedo[0]) / 255.0,
                    f32::from(albedo[1]) / 255.0,
                    f32::from(albedo[2]) / 255.0,
                ],
            });
        }
        {
            let display_r = moon_visual_radius_px(size_scale);
            let orientation = ecliptic_orientation(ephemeris::map_disc_orientation(
                Body::Moon,
                jd,
                moon_pos,
                cam.look,
            ));
            let albedo = Body::Moon.albedo();
            globes.push(GlobeDraw {
                body: Body::Moon,
                center: rel(moon_pos),
                radius_au: (display_r / px_per_au as f32).max(1.0e-6),
                orientation,
                to_sun: (-moon_pos).normalized(),
                lon_offset: Body::Moon.texture_lon_offset() as f32,
                albedo: [
                    f32::from(albedo[0]) / 255.0,
                    f32::from(albedo[1]) / 255.0,
                    f32::from(albedo[2]) / 255.0,
                ],
            });
        }

        let mut comets = Vec::new();
        let mut faint = Vec::new();
        let mut comet_markers: Vec<CometMarker> = Vec::new();
        // Dessinées après l'image GPU, sinon la carte les recouvre.
        let mut comet_labels: Vec<(egui::Pos2, f32, String)> = Vec::new();
        if self.show_comets {
            for comet in &self.visible_comets {
                if !self.comet_drawn(comet, jd, mag_limit) {
                    continue;
                }
                let pos = comet_ephemeris::heliocentric_ecliptic(comet, jd);
                let (x, y, z) = cam.project_about(pos, focus);
                let screen = to_screen(x, y);
                let mag = comet_ephemeris::predicted_magnitude(comet, jd);
                let style = comet_render::style_from_magnitude(mag, size_scale);
                let dir = comet_render::anti_sun_cam(pos, cam.right, cam.up);
                let to_sun = (-pos).normalized();
                let sun_dir = [to_sun.dot(cam.right) as f32, to_sun.dot(cam.up) as f32];
                let mag_v = mag.unwrap_or(12.0);
                let luminous = mag_v <= COMET_LUMINOUS_MAG;
                if luminous
                    && let (Some(tier), Some((tx, ty))) = (comet_render::sprite_tier_of(style), dir)
                {
                    let (width, height) = comet_render::billboard_size_px(style);
                    let layer = (tier * comet_render::N_VARIANTS
                        + comet_render::variant_for(&comet.designation))
                        as f32;
                    comets.push(CometInstance {
                        pos: {
                            let p = rel(pos);
                            [p.x as f32, p.y as f32, p.z as f32]
                        },
                        tail: [tx, ty],
                        size: [width * ppp, height * ppp],
                        layer_alpha: [layer, style.alpha],
                        sun_dir: {
                            let len = (sun_dir[0] * sun_dir[0] + sun_dir[1] * sun_dir[1]).sqrt();
                            if len < 1.0e-4 {
                                [1.0, 0.0]
                            } else {
                                [sun_dir[0] / len, sun_dir[1] / len]
                            }
                        },
                    });
                } else {
                    let r = faint_comet_radius_px(mag_v);
                    let fade = ((14.0 - mag_v) / 10.0).clamp(0.55, 1.0) as f32;
                    let p = rel(pos);
                    faint.push((p, r * ppp, [0.78, 0.92, 0.86, fade]));
                }
                if self.show_comet_labels && style.show_label && mag.is_some() {
                    comet_labels.push((screen, style.hit_radius, comet.label().to_owned()));
                }
                comet_markers.push(CometMarker {
                    designation: comet.designation.clone(),
                    screen,
                    depth: z,
                    radius: style.hit_radius,
                });
            }
        }

        self.ensure_gpu();
        let mut render_err = None;
        if let Some(gpu_scene) = self.gpu.as_mut() {
            let half_fov = (70.0_f32.to_radians() * 0.5).tan();
            let focal_px = (room.height() * ppp * 0.5) / half_fov;
            let scene = SceneFrame {
                width_px: (room.width() * ppp).round().max(1.0) as u32,
                height_px: (room.height() * ppp).round().max(1.0) as u32,
                view_proj: ortho_view_proj(
                    cam.right,
                    cam.up,
                    cam.look,
                    pan_x,
                    pan_y,
                    px_per_au,
                    room.width(),
                    room.height(),
                    ppp,
                ),
                sky_right: right_eq,
                sky_up: up_eq,
                sky_look: look_eq,
                focal_px,
                sun_center: rel(Vec3::new(0.0, 0.0, 0.0)),
                sun_radius_au: (sun_core_px / (px_per_au as f32 * ppp.max(0.5))).max(1.0e-5),
                sun_halo_px: {
                    let star = sun_star_amount(self.sun_brightness, px_per_au, ppp);
                    sun_halo_px * (1.0 + 1.3 * star)
                },
                sun_star: sun_star_amount(self.sun_brightness, px_per_au, ppp),
                lines_gen: self.line_gen,
                sun_brightness: self.sun_brightness,
                to_camera: (-cam.look).normalized(),
                globes,
                lines: Vec::new(),
                comets,
                markers: faint,
            };
            let lines = std::mem::take(&mut self.line_cache);
            let mut scene = scene;
            scene.lines = lines;
            match gpu_scene.render(&scene) {
                Ok(tex) => {
                    clip.image(
                        tex,
                        room,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                }
                Err(err) => render_err = Some(err),
            }
            self.line_cache = scene.lines;
        }
        if let Some(err) = render_err {
            self.gpu_error = Some(err);
        }
        if let Some(err) = &self.gpu_error {
            clip.text(
                room.center(),
                egui::Align2::CENTER_CENTER,
                err,
                egui::FontId::proportional(16.0),
                egui::Color32::from_rgb(255, 196, 64),
            );
        }
        if self.show_labels {
            for m in &markers {
                if let Some(body) = m.body {
                    clip.text(
                        m.screen + egui::vec2(m.radius + 4.0, -4.0),
                        egui::Align2::LEFT_CENTER,
                        body.name_fr(),
                        egui::FontId::proportional(12.0),
                        LABEL,
                    );
                } else {
                    clip.text(
                        m.screen + egui::vec2(sun_halo_pt * 0.45 + 4.0, -6.0),
                        egui::Align2::LEFT_CENTER,
                        "Soleil",
                        egui::FontId::proportional(13.0),
                        LABEL,
                    );
                }
            }
        }
        if self.show_comet_labels {
            for (screen, radius, name) in &comet_labels {
                clip.text(
                    *screen + egui::vec2(*radius + 4.0, -4.0),
                    egui::Align2::LEFT_CENTER,
                    name,
                    egui::FontId::proportional(11.0),
                    COMET_LABEL,
                );
            }
        }

        match &comet_status {
            CatalogStatus::Loading => paint_comet_banner(&painter, full, None),
            CatalogStatus::Failed(err) => paint_comet_banner(&painter, full, Some(err)),
            CatalogStatus::Ready(_) => {}
        }

        // Double-clic / clic : sélection → centre + centre de rotation.
        if response.double_clicked_by(egui::PointerButton::Primary) {
            if let Some(pos) = response.interact_pointer_pos() {
                if let Some(desig) = hit_comet(pos, &comet_markers) {
                    if let Some(comet) = self
                        .visible_comets
                        .iter()
                        .find(|c| c.designation == desig)
                        .cloned()
                    {
                        self.focus_on_comet(comet);
                    }
                } else if let Some(body) = hit_planet(pos, &markers) {
                    self.focus_on_body(body, body != Body::Earth);
                } else if hit_sun(pos, &markers) {
                    self.focus_on_sun();
                }
            }
        } else if response.clicked_by(egui::PointerButton::Primary) {
            if let Some(pos) = response.interact_pointer_pos() {
                if let Some(desig) = hit_comet(pos, &comet_markers) {
                    if let Some(comet) = self
                        .visible_comets
                        .iter()
                        .find(|c| c.designation == desig)
                        .cloned()
                    {
                        self.focus_on_comet(comet);
                    }
                } else if let Some(body) = hit_planet(pos, &markers) {
                    if body != Body::Earth {
                        self.focus_on_body(body, true);
                    }
                }
            }
        }

        if !response.dragged()
            && !ui.input(|i| i.pointer.button_down(egui::PointerButton::Secondary))
        {
            if let Some(pointer) = response.hover_pos() {
                let half_fov = (70.0_f32.to_radians() * 0.5).tan();
                let focal_px = (room.height() * ppp * 0.5) / half_fov;
                let bubble = if let Some(desig) = hit_comet(pointer, &comet_markers) {
                    self.visible_comets
                        .iter()
                        .find(|c| c.designation == desig)
                        .map(|comet| {
                            crate::star_info::from_comet(
                                comet,
                                jd,
                                crate::bodies::Body::Earth,
                                pointer,
                            )
                        })
                } else if let Some(body) = hit_planet(pointer, &markers) {
                    Some(crate::star_info::from_body(
                        body,
                        jd,
                        crate::state::Viewpoint::Earth,
                        pointer,
                        false,
                    ))
                } else if hit_sun(pointer, &markers) {
                    let sun = ephemeris::sun_apparent_from(jd, crate::state::Viewpoint::Earth);
                    Some(crate::star_info::from_sun(&sun, None, pointer))
                } else {
                    crate::star_info::hover_solar_star(
                        pointer, room, right_eq, up_eq, look_eq, focal_px, ppp,
                    )
                };
                if let Some(bubble) = bubble {
                    crate::star_info::show_hover(ui, &bubble);
                }
            }
        }

        paint_scale(&clip, room, px_per_au);
        animation::bar(ui, observation, full);
        self.planet_view
            .ui(ui.ctx(), observation, &mut self.selected);
        self.comet_view
            .ui(ui.ctx(), observation, &mut self.selected_comet);
    }
}

struct Marker {
    body: Option<Body>,
    screen: egui::Pos2,
    depth: f64,
    radius: f32,
}

struct CometMarker {
    designation: String,
    screen: egui::Pos2,
    depth: f64,
    radius: f32,
}

impl SolarSystemPanel {
    fn catalog_ready_len(&self) -> Option<usize> {
        let Ok(guard) = self.catalog.lock() else {
            return None;
        };
        match &*guard {
            CatalogStatus::Ready(all) => Some(all.len()),
            _ => None,
        }
    }

    fn refresh_comet_search_cache(&mut self) {
        let Ok(guard) = self.catalog.lock() else {
            self.comet_search_cache.clear();
            self.comet_search_cache_key = None;
            return;
        };
        let CatalogStatus::Ready(all) = &*guard else {
            self.comet_search_cache.clear();
            self.comet_search_cache_key = None;
            return;
        };
        let key = (
            self.comet_search_query.clone(),
            self.comet_search_sort,
            all.len(),
        );
        if self.comet_search_cache_key.as_ref() == Some(&key) {
            return;
        }

        let q = self.comet_search_query.trim().to_ascii_lowercase();
        let mut entries: Vec<CometSearchEntry> = all
            .iter()
            .filter(|c| !comet_catalog::is_soho_catalog_object(c))
            .filter(|c| perihelion_in_app_range(c.tp_jd))
            .filter(|c| {
                if q.is_empty() {
                    return true;
                }
                c.label().to_ascii_lowercase().contains(&q)
                    || c.designation.to_ascii_lowercase().contains(&q)
            })
            .map(|c| CometSearchEntry {
                designation: c.designation.clone(),
                label: c.label().to_owned(),
                tp_jd: c.tp_jd,
                date_ymd: format_jd_ymd(c.tp_jd),
            })
            .collect();

        match self.comet_search_sort {
            CometSearchSort::Name => {
                entries.sort_by(|a, b| {
                    a.label
                        .cmp(&b.label)
                        .then_with(|| a.designation.cmp(&b.designation))
                });
            }
            CometSearchSort::Perihelion => {
                entries.sort_by(|a, b| {
                    b.tp_jd
                        .partial_cmp(&a.tp_jd)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| a.label.cmp(&b.label))
                });
            }
        }

        self.comet_search_cache = entries;
        self.comet_search_cache_key = Some(key);
    }

    /// Haut-centre : filtre + tri + liste pour placer l'horloge au périhélie.
    fn comet_search_ui(
        &mut self,
        ui: &mut egui::Ui,
        full: egui::Rect,
        observation: &mut Observation,
    ) {
        let catalog_ready = self.catalog_ready_len().is_some();
        let width = 520.0_f32.min(full.width() - 40.0).max(280.0);
        let rect = egui::Rect::from_min_size(
            egui::pos2(full.center().x - width * 0.5, full.top() + 36.0),
            egui::vec2(width, 28.0),
        );

        let mut jump: Option<(f64, String)> = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.add_enabled_ui(catalog_ready, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Comète").color(LABEL).size(14.0));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.comet_search_query)
                            .desired_width(160.0)
                            .hint_text("Rechercher…")
                            .id_salt("comet-search-query"),
                    );
                    ui.selectable_value(&mut self.comet_search_sort, CometSearchSort::Name, "Nom");
                    ui.selectable_value(
                        &mut self.comet_search_sort,
                        CometSearchSort::Perihelion,
                        "Périhélie",
                    );

                    self.refresh_comet_search_cache();
                    let total = self.comet_search_cache.len();
                    let rows: Vec<(String, String, f64)> = self
                        .comet_search_cache
                        .iter()
                        .take(COMET_SEARCH_LIST_CAP)
                        .map(|e| {
                            (
                                format!("{}   :   {}", e.label, e.date_ymd),
                                e.designation.clone(),
                                e.tp_jd,
                            )
                        })
                        .collect();
                    let selected_text = if total == 0 {
                        "Aucune".to_owned()
                    } else {
                        format!("Choisir… ({total})")
                    };
                    egui::ComboBox::from_id_salt("comet-search-pick")
                        .selected_text(selected_text)
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(300.0)
                                .show(ui, |ui| {
                                    for (row, designation, tp_jd) in &rows {
                                        if ui
                                            .selectable_label(false, row)
                                            .on_hover_text(designation)
                                            .clicked()
                                        {
                                            jump = Some((*tp_jd, designation.clone()));
                                        }
                                    }
                                    if total > COMET_SEARCH_LIST_CAP {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "… {} autres — affinez la recherche",
                                                total - COMET_SEARCH_LIST_CAP
                                            ))
                                            .color(DIM)
                                            .size(12.0),
                                        );
                                    }
                                });
                        });
                });
            });
        });

        if let Some((tp_jd, designation)) = jump {
            jump_observation_to_perihelion(observation, tp_jd);
            if let Some(comet) = self.find_catalog_comet(&designation) {
                self.ensure_comet_visible(&comet, tp_jd);
                self.focus_on_comet(comet);
            }
        }
    }

    /// Cases + curseur magnitude : la comète choisie doit pouvoir être dessinée.
    fn ensure_comet_visible(&mut self, comet: &CometElements, jd: f64) {
        self.show_comets = true;
        if comet.is_periodic() {
            self.show_periodic_comets = true;
        }
        if let Some(m) = comet_ephemeris::predicted_magnitude(comet, jd) {
            let needed = m.ceil().clamp(
                f64::from(COMET_MAG_LIMIT_MIN),
                f64::from(COMET_MAG_LIMIT_MAX),
            ) as f32;
            if self.comet_mag_limit < needed {
                self.comet_mag_limit = needed;
            }
        }
    }

    fn find_catalog_comet(&self, designation: &str) -> Option<CometElements> {
        let Ok(guard) = self.catalog.lock() else {
            return None;
        };
        match &*guard {
            CatalogStatus::Ready(all) => all.iter().find(|c| c.designation == designation).cloned(),
            _ => None,
        }
    }

    fn focus_ecliptic(&self, jd: f64, size_scale: f64, px_per_au: f64) -> Vec3 {
        match &self.orbit_focus {
            OrbitFocus::Sun => Vec3::new(0.0, 0.0, 0.0),
            OrbitFocus::Body(Body::Moon) => {
                moon_display_pos(jd, earth_display_radius_au(size_scale, px_per_au))
            }
            OrbitFocus::Body(body) => ephemeris::heliocentric_ecliptic(*body, jd),
            OrbitFocus::Comet(desig) => {
                if let Some(c) = self
                    .selected_comet
                    .as_ref()
                    .filter(|c| c.designation == *desig)
                {
                    return comet_ephemeris::heliocentric_ecliptic(c, jd);
                }
                self.visible_comets
                    .iter()
                    .find(|c| c.designation == *desig)
                    .map(|c| comet_ephemeris::heliocentric_ecliptic(c, jd))
                    .unwrap_or_else(|| Vec3::new(0.0, 0.0, 0.0))
            }
        }
    }

    fn focus_on_sun(&mut self) {
        self.orbit_focus = OrbitFocus::Sun;
        self.pan_x_au = 0.0;
        self.pan_y_au = 0.0;
    }

    fn focus_on_body(&mut self, body: Body, open_detail: bool) {
        self.orbit_focus = OrbitFocus::Body(body);
        self.pan_x_au = 0.0;
        self.pan_y_au = 0.0;
        if open_detail {
            self.selected = Some(body);
            self.selected_comet = None;
        }
    }

    fn focus_on_comet(&mut self, comet: CometElements) {
        self.orbit_focus = OrbitFocus::Comet(comet.designation.clone());
        self.pan_x_au = 0.0;
        self.pan_y_au = 0.0;
        self.selected_comet = Some(comet);
        self.selected = None;
    }

    /// Périodiques (si case cochée) + magnitude estimée ≤ limite du curseur.
    /// La comète sélectionnée (recherche / clic) reste toujours dessinable.
    fn comet_drawn(&self, comet: &CometElements, jd: f64, mag_limit: f64) -> bool {
        if self
            .selected_comet
            .as_ref()
            .is_some_and(|s| s.designation == comet.designation)
        {
            return true;
        }
        if !self.show_periodic_comets && comet.is_periodic() {
            return false;
        }
        match comet_ephemeris::predicted_magnitude(comet, jd) {
            Some(m) => m <= mag_limit,
            None => false,
        }
    }

    /// Si la sélection est hors filtre carte (fenêtre / r), on la réinjecte
    /// pour qu'elle reste peinte et focusable.
    fn ensure_selected_comet_on_map(&mut self) {
        let Some(sel) = self.selected_comet.clone() else {
            return;
        };
        if !self
            .visible_comets
            .iter()
            .any(|c| c.designation == sel.designation)
        {
            self.visible_comets.push(sel.clone());
        }
        if !self.comet_orbits.contains_key(&sel.designation) {
            self.comet_orbits.insert(
                sel.designation.clone(),
                comet_ephemeris::sample_orbit(&sel, COMET_ORBIT_SAMPLES),
            );
        }
    }

    fn sync_comets(&mut self, jd: f64, day: i64, ctx: &egui::Context) -> CatalogStatus {
        let Ok(guard) = self.catalog.lock() else {
            return CatalogStatus::Failed("verrou catalogue".into());
        };
        let loading = matches!(*guard, CatalogStatus::Loading);
        if loading {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        } else if self.was_loading_comets {
            ctx.request_repaint();
        }
        self.was_loading_comets = loading;

        let status = match &*guard {
            CatalogStatus::Loading => CatalogStatus::Loading,
            CatalogStatus::Failed(err) => CatalogStatus::Failed(err.clone()),
            CatalogStatus::Ready(all) => {
                if self.visible_day != Some(day) {
                    self.visible_comets = comet_ephemeris::filter_visible(all, jd);
                    self.comet_orbits.clear();
                    for c in &self.visible_comets {
                        self.comet_orbits.insert(
                            c.designation.clone(),
                            comet_ephemeris::sample_orbit(c, COMET_ORBIT_SAMPLES),
                        );
                    }
                    self.visible_day = Some(day);
                    self.line_key = None;
                }
                CatalogStatus::Ready(Vec::new())
            }
        };
        drop(guard);
        if matches!(status, CatalogStatus::Ready(_)) {
            self.ensure_selected_comet_on_map();
        }
        status
    }

    fn ensure_orbits(&mut self, jd: f64, day: i64) {
        if self.orbits_day == Some(day) && self.orbits.len() == PLANETS.len() {
            return;
        }
        self.orbits.clear();
        for body in PLANETS {
            self.orbits.insert(body, sample_orbit(body, jd));
        }
        self.orbits_day = Some(day);
    }

    fn ensure_moon_orbit(&mut self, jd: f64, day: i64) {
        if self.moon_orbit_day == Some(day) && self.moon_orbit_dirs.len() == MOON_ORBIT_SAMPLES {
            return;
        }
        self.moon_orbit_dirs = sample_moon_orbit_dirs(jd);
        self.moon_orbit_day = Some(day);
        self.line_key = None;
    }
}

#[cfg(test)]
/// Disque billboard : Lambert vers le Soleil + texture + anneaux si présents.
#[cfg(test)]
fn render_map_disc(
    body: Body,
    light_cam: Vec3,
    cam: &Camera,
    orientation: &Orientation,
    map: Option<&RgbaImage>,
    raster_side: usize,
) -> egui::ColorImage {
    let zones = body.ring_zones();
    let extent = bodies::outer_radius(zones).max(1.0);
    // `raster_side` = diamètre cible du disque complet (globe + anneaux).
    let side = raster_side.clamp(DISC_RASTER_MIN, DISC_RASTER_MAX);
    let pad = DISC_BLUR as usize * 2 + 2;
    let full = side + pad * 2;
    let mut rgb = vec![0.0_f32; full * full * 3];
    let mut alpha = vec![0.0_f32; full * full];
    let cx = (full as f32 - 1.0) * 0.5;
    let cy = cx;
    // Demi-côté = extent rayons ; le globe a le rayon 1.
    let r_px = side as f32 * 0.5 - 0.5;
    let globe_r = (r_px / extent as f32).max(1.0);
    let albedo = body.albedo();
    let lon_off = body.texture_lon_offset();
    let lx = light_cam.x as f32;
    let ly = light_cam.y as f32;
    let lz = light_cam.z as f32;
    let toward_cam = Vec3::new(-cam.look.x, -cam.look.y, -cam.look.z);

    // Normale du plan des anneaux (pôle IAU) en espace caméra.
    let pole_ecl = ephemeris::equatorial_to_ecliptic(orientation.z_axis);
    let pnx = pole_ecl.dot(cam.right) as f32;
    let pny = (-pole_ecl.dot(cam.up)) as f32;
    let pnz = pole_ecl.dot(toward_cam) as f32;
    let pole_len = (pnx * pnx + pny * pny + pnz * pnz).sqrt().max(1e-6);
    let (pnx, pny, pnz) = (pnx / pole_len, pny / pole_len, pnz / pole_len);
    // Éclairage de face (incidence Soleil / plan). Abs : les deux faces restent
    // lisibles ; l'ombre portée crée le vrai contraste jour / nuit.
    let ring_face = (pnz.signum() * (pnx * lx + pny * ly + pnz * lz))
        .abs()
        .clamp(0.0, 1.0);

    for y in 0..full {
        for x in 0..full {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let rr = (dx * dx + dy * dy).sqrt();
            if rr > r_px + 1.5 {
                continue;
            }
            // Coordonnées en rayons équatoriaux (globe = 1).
            let sx = dx / globe_r;
            let sy = -dy / globe_r;
            let s2 = sx * sx + sy * sy;
            let i = y * full + x;
            let o = i * 3;

            if s2 <= 1.0 {
                let sz = (1.0 - s2).sqrt();
                let ndotl = (sx * lx + sy * ly + sz * lz).clamp(-1.0, 1.0);
                let lit = (0.08 + 0.92 * ndotl.max(0.0)).clamp(0.0, 1.0);
                let edge = sz.clamp(0.0, 1.0);
                let a = {
                    let t = (edge / 0.18).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                };
                let n_ecl = cam.right * f64::from(sx)
                    + cam.up * f64::from(-sy)
                    + toward_cam * f64::from(sz);
                let [ar, ag, ab] = match map {
                    Some(tex) => sample_map_texture(tex, orientation, n_ecl, lon_off),
                    None => [
                        f32::from(albedo[0]) / 255.0,
                        f32::from(albedo[1]) / 255.0,
                        f32::from(albedo[2]) / 255.0,
                    ],
                };
                rgb[o] = ar * lit;
                rgb[o + 1] = ag * lit;
                rgb[o + 2] = ab * lit;
                alpha[i] = a;
                continue;
            }

            if zones.is_empty() {
                continue;
            }
            // Intersection rayon orthographique ↔ plan des anneaux.
            let (rho, ring_z, ring_a) = if pnz.abs() < 1e-3 {
                // Presque par la tranche : fine ligne dans le plan projeté.
                let dist = (pnx * sx + pny * sy).abs();
                if dist > 0.08 {
                    continue;
                }
                let rho = (sx * sx + sy * sy).sqrt();
                // Point 3D ≈ projection sur le plan (pour l'ombre portée).
                let n_dot = pnx * sx + pny * sy;
                let rz = -n_dot * pnz;
                (rho, rz, 0.85)
            } else {
                let z = -(pnx * sx + pny * sy) / pnz;
                let rho = (sx * sx + sy * sy + z * z).sqrt();
                (rho, z, 0.92)
            };
            let Some(zone) = zones
                .iter()
                .find(|z| z.brightness > 0.0 && rho >= z.inner as f32 && rho < z.outer as f32)
            else {
                continue;
            };
            let b = zone.brightness as f32;
            // Ombre de la planète sur les anneaux → secteur nuit, comme le globe.
            let lit = if ring_point_in_shadow(sx, sy, ring_z, lx, ly, lz) {
                0.08 * b
            } else {
                (0.08 + 0.92 * ring_face) * b
            }
            .clamp(0.0, 1.0);
            rgb[o] = RING_RGB[0] * lit;
            rgb[o + 1] = RING_RGB[1] * lit;
            rgb[o + 2] = RING_RGB[2] * lit;
            alpha[i] = ring_a * (0.55 + 0.45 * b);
        }
    }

    box_blur_plane(&mut rgb, full, full, DISC_BLUR, 3);
    box_blur_mono(&mut alpha, full, full, DISC_BLUR);

    let mut rgba = Vec::with_capacity(full * full * 4);
    for i in 0..full * full {
        let a = (alpha[i] * 255.0).round().clamp(0.0, 255.0) as u8;
        let o = i * 3;
        rgba.push((rgb[o] * 255.0).round().clamp(0.0, 255.0) as u8);
        rgba.push((rgb[o + 1] * 255.0).round().clamp(0.0, 255.0) as u8);
        rgba.push((rgb[o + 2] * 255.0).round().clamp(0.0, 255.0) as u8);
        rgba.push(a);
    }
    egui::ColorImage::from_rgba_unmultiplied([full, full], &rgba)
}

#[cfg(test)]
/// Ombre cylindrique du globe (rayon 1) sur un point d'anneau, espace caméra/lumière.
#[cfg(test)]
fn ring_point_in_shadow(px: f32, py: f32, pz: f32, lx: f32, ly: f32, lz: f32) -> bool {
    // Rayon point → Soleil : P + t L. Intersection avec la sphère unité.
    let a = lx * lx + ly * ly + lz * lz;
    if a < 1e-12 {
        return false;
    }
    let b = 2.0 * (px * lx + py * ly + pz * lz);
    let c = px * px + py * py + pz * pz - 1.0;
    let disc = b * b - 4.0 * a * c;
    if disc <= 0.0 {
        return false;
    }
    let t_far = (-b + disc.sqrt()) / (2.0 * a);
    t_far > 1e-3
}

#[cfg(test)]
fn sample_map_texture(
    tex: &RgbaImage,
    orientation: &Orientation,
    n_ecl: Vec3,
    lon_offset_turns: f64,
) -> [f32; 3] {
    let n_eq = ephemeris::ecliptic_to_equatorial(n_ecl.normalized());
    let bx = n_eq.dot(orientation.x_axis);
    let by = n_eq.dot(orientation.y_axis);
    let bz = n_eq.dot(orientation.z_axis);
    let lon = by.atan2(bx);
    let lat = bz.atan2(bx.hypot(by));
    let u = (lon / std::f64::consts::TAU + lon_offset_turns).rem_euclid(1.0);
    let v = (std::f64::consts::FRAC_PI_2 - lat) / std::f64::consts::PI;
    let [r, g, b] = bilinear_rgb(tex, u, v);
    [r / 255.0, g / 255.0, b / 255.0]
}

#[cfg(test)]
fn bilinear_rgb(tex: &RgbaImage, u: f64, v: f64) -> [f32; 3] {
    let w = tex.width() as f64;
    let h = tex.height() as f64;
    if w < 1.0 || h < 1.0 {
        return [0.0, 0.0, 0.0];
    }
    let x = u.rem_euclid(1.0) * w - 0.5;
    let y = v.clamp(0.0, 1.0) * h - 0.5;
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let tx = (x - f64::from(x0)).clamp(0.0, 1.0) as f32;
    let ty = (y - f64::from(y0)).clamp(0.0, 1.0) as f32;
    let c00 = texel_rgb(tex, x0, y0);
    let c10 = texel_rgb(tex, x0 + 1, y0);
    let c01 = texel_rgb(tex, x0, y0 + 1);
    let c11 = texel_rgb(tex, x0 + 1, y0 + 1);
    let top = [
        c00[0] + (c10[0] - c00[0]) * tx,
        c00[1] + (c10[1] - c00[1]) * tx,
        c00[2] + (c10[2] - c00[2]) * tx,
    ];
    let bot = [
        c01[0] + (c11[0] - c01[0]) * tx,
        c01[1] + (c11[1] - c01[1]) * tx,
        c01[2] + (c11[2] - c01[2]) * tx,
    ];
    [
        top[0] + (bot[0] - top[0]) * ty,
        top[1] + (bot[1] - top[1]) * ty,
        top[2] + (bot[2] - top[2]) * ty,
    ]
}

#[cfg(test)]
fn texel_rgb(tex: &RgbaImage, x: i32, y: i32) -> [f32; 3] {
    let w = tex.width() as i32;
    let h = tex.height() as i32;
    if w <= 0 || h <= 0 {
        return [0.0, 0.0, 0.0];
    }
    let xx = x.rem_euclid(w) as u32;
    let yy = y.clamp(0, h - 1) as u32;
    let p = tex.get_pixel(xx, yy).0;
    [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])]
}

#[cfg(test)]
fn box_blur_plane(buf: &mut [f32], w: usize, h: usize, radius: i32, channels: usize) {
    if radius <= 0 {
        return;
    }
    let mut tmp = buf.to_vec();
    for _ in 0..2 {
        // Horizontal.
        for y in 0..h {
            for c in 0..channels {
                let mut sum = 0.0;
                let mut n = 0i32;
                for x in 0..w {
                    let x0 = x as i32 - radius;
                    let x1 = x as i32 + radius;
                    if x == 0 {
                        sum = 0.0;
                        n = 0;
                        for k in x0..=x1 {
                            if k >= 0 && k < w as i32 {
                                sum += buf[(y * w + k as usize) * channels + c];
                                n += 1;
                            }
                        }
                    } else {
                        let leave = x0 - 1;
                        let enter = x1;
                        if leave >= 0 && leave < w as i32 {
                            sum -= buf[(y * w + leave as usize) * channels + c];
                            n -= 1;
                        }
                        if enter >= 0 && enter < w as i32 {
                            sum += buf[(y * w + enter as usize) * channels + c];
                            n += 1;
                        }
                    }
                    tmp[(y * w + x) * channels + c] = sum / n.max(1) as f32;
                }
            }
        }
        buf.copy_from_slice(&tmp);
        // Vertical.
        for x in 0..w {
            for c in 0..channels {
                let mut sum = 0.0;
                let mut n = 0i32;
                for y in 0..h {
                    let y0 = y as i32 - radius;
                    let y1 = y as i32 + radius;
                    if y == 0 {
                        sum = 0.0;
                        n = 0;
                        for k in y0..=y1 {
                            if k >= 0 && k < h as i32 {
                                sum += buf[(k as usize * w + x) * channels + c];
                                n += 1;
                            }
                        }
                    } else {
                        let leave = y0 - 1;
                        let enter = y1;
                        if leave >= 0 && leave < h as i32 {
                            sum -= buf[(leave as usize * w + x) * channels + c];
                            n -= 1;
                        }
                        if enter >= 0 && enter < h as i32 {
                            sum += buf[(enter as usize * w + x) * channels + c];
                            n += 1;
                        }
                    }
                    tmp[(y * w + x) * channels + c] = sum / n.max(1) as f32;
                }
            }
        }
        buf.copy_from_slice(&tmp);
    }
}

#[cfg(test)]
fn box_blur_mono(buf: &mut [f32], w: usize, h: usize, radius: i32) {
    box_blur_plane(buf, w, h, radius, 1);
}

fn planet_visual_radius_px(body: Body, size_scale: f64) -> f32 {
    // Telluriques : vrai ratio entre elles (réf. Terre), réduites vs Jupiter
    // pour le cadrage d'ouverture. Géantes : bases figées (carte non linéaire).
    // La Lune suit le rayon terrestre déjà affiché, pour garder le ratio même
    // quand la Terre touche un plancher ou un plafond de pixels.
    if body == Body::Moon {
        return moon_visual_radius_px(size_scale);
    }
    const EARTH_BASE_PX: f32 = 5.0;
    let base = match body {
        Body::Mercury | Body::Venus | Body::Earth | Body::Mars => {
            let earth_eq = Body::Earth.radii_km().0;
            let eq = body.radii_km().0;
            EARTH_BASE_PX * (eq / earth_eq) as f32
        }
        Body::Jupiter => 18.0,
        Body::Saturn => 16.0,
        Body::Uranus => 12.0,
        Body::Neptune => 11.5,
        Body::Moon => unreachable!("rayon lunaire traité plus haut"),
    };
    // Plancher bas : un clamp à 5 px écrasait Mercure/Mars au zoom initial.
    let globe = (base * size_scale as f32).clamp(1.5, 400.0);
    // Inclure les anneaux dans le rayon d'affichage (globe inchangé dans la texture).
    let extent = bodies::outer_radius(body.ring_zones()).max(1.0) as f32;
    // Diamètre max ≈ DISC_RASTER_MAX pour rester net (pas d'upscale flou).
    (globe * extent).clamp(1.5, (DISC_RASTER_MAX as f32) * 0.5)
}

fn moon_radius_ratio() -> f64 {
    Body::Moon.radii_km().0 / Body::Earth.radii_km().0
}

fn moon_visual_radius_px(size_scale: f64) -> f32 {
    planet_visual_radius_px(Body::Earth, size_scale) * moon_radius_ratio() as f32
}

fn earth_display_radius_au(size_scale: f64, px_per_au: f64) -> f64 {
    f64::from(planet_visual_radius_px(Body::Earth, size_scale)) / px_per_au.max(1.0e-12)
}

/// Direction géocentrique de la Lune, écliptique J2000.
fn moon_geocentric_ecliptic(jd: f64) -> Vec3 {
    ephemeris::equatorial_to_ecliptic(ephemeris::moon_geocentric_j2000(jd))
}

/// Position affichée : direction réelle, centre à `2 R` du centre de la Terre.
fn moon_display_pos(jd: f64, earth_radius_au: f64) -> Vec3 {
    let earth = ephemeris::heliocentric_ecliptic(Body::Earth, jd);
    let dir = moon_geocentric_ecliptic(jd).normalized();
    earth + dir * (MOON_DISPLAY_DISTANCE_R * earth_radius_au)
}

fn sample_moon_orbit_dirs(jd: f64) -> Vec<Vec3> {
    (0..MOON_ORBIT_SAMPLES)
        .map(|i| {
            let t = jd - MOON_ORBIT_HALF_DAYS
                + (2.0 * MOON_ORBIT_HALF_DAYS) * (i as f64) / (MOON_ORBIT_SAMPLES as f64);
            moon_geocentric_ecliptic(t).normalized()
        })
        .collect()
}

fn hit_sun(pointer: egui::Pos2, markers: &[Marker]) -> bool {
    markers
        .iter()
        .any(|m| m.body.is_none() && pointer.distance(m.screen) <= m.radius.max(14.0) + 6.0)
}

fn hit_planet(pointer: egui::Pos2, markers: &[Marker]) -> Option<Body> {
    // Au zoom d'ouverture, la zone de clic de la Lune recouvre la Terre.
    // Le disque terrestre garde la priorité.
    if let Some(earth) = markers.iter().find(|m| m.body == Some(Body::Earth))
        && pointer.distance(earth.screen) <= earth.radius
    {
        return Some(Body::Earth);
    }
    let mut best: Option<(Body, f32, f64)> = None;
    for m in markers {
        let Some(body) = m.body else {
            continue;
        };
        let d = pointer.distance(m.screen);
        let hit_r = m.radius.max(10.0) + 4.0;
        if d <= hit_r {
            let closer = best.is_none_or(|(_, _, depth)| m.depth <= depth);
            if closer {
                best = Some((body, d, m.depth));
            }
        }
    }
    best.map(|(b, _, _)| b)
}

fn hit_comet(pointer: egui::Pos2, markers: &[CometMarker]) -> Option<String> {
    let mut best: Option<(String, f32, f64)> = None;
    for m in markers {
        let d = pointer.distance(m.screen);
        let hit_r = m.radius.max(12.0) + 6.0;
        if d <= hit_r {
            let closer = best.as_ref().is_none_or(|(_, _, depth)| m.depth <= *depth);
            if closer {
                best = Some((m.designation.clone(), d, m.depth));
            }
        }
    }
    best.map(|(id, _, _)| id)
}

fn paint_comet_banner(painter: &egui::Painter, full: egui::Rect, error: Option<&str>) {
    let text = match error {
        None => "Traitement des comètes en cours...".to_owned(),
        Some(err) => {
            // Message court : le détail technique ne tient pas dans le bandeau.
            let short = if err.contains("limite MPC") {
                "limite MPC 12 h — cache manquant".to_owned()
            } else if err.contains("délai") {
                "délai réseau dépassé".to_owned()
            } else if err.contains("HTTP") || err.contains("téléchargement") {
                "téléchargement MPC impossible".to_owned()
            } else {
                let cut = err.chars().take(42).collect::<String>();
                if err.chars().count() > 42 {
                    format!("{cut}…")
                } else {
                    cut
                }
            };
            format!("Comètes : {short}")
        }
    };
    let (fill, ink) = if error.is_some() {
        (
            egui::Color32::from_rgb(180, 60, 40),
            egui::Color32::from_rgb(255, 240, 230),
        )
    } else {
        (COMET_BANNER, COMET_BANNER_TEXT)
    };
    let font = egui::FontId::proportional(14.0);
    let galley = painter.layout_no_wrap(text, font, ink);
    let pad = egui::vec2(14.0, 8.0);
    let size = galley.size() + pad * 2.0;
    let rect = egui::Rect::from_min_size(
        egui::pos2(full.right() - 16.0 - size.x, full.top() + 12.0),
        size,
    );
    painter.rect_filled(rect, 4.0, fill);
    painter.galley(
        egui::pos2(rect.left() + pad.x, rect.top() + pad.y),
        galley,
        ink,
    );
}

fn sample_orbit(body: Body, jd: f64) -> Vec<[f64; 3]> {
    let period_days = sidereal_period_years(body) * DAYS_PER_YEAR;
    let half = period_days * 0.5;
    let mut pts = Vec::with_capacity(ORBIT_SAMPLES + 1);
    for i in 0..=ORBIT_SAMPLES {
        let t = jd - half + period_days * (i as f64) / (ORBIT_SAMPLES as f64);
        let p = ephemeris::heliocentric_ecliptic(body, t);
        pts.push([p.x, p.y, p.z]);
    }
    pts
}

fn sidereal_period_years(body: Body) -> f64 {
    match body {
        Body::Mercury => 0.240_846_7,
        Body::Venus => 0.615_197_26,
        Body::Earth => 1.000_017_4,
        Body::Mars => 1.880_847_6,
        Body::Jupiter => 11.862_615,
        Body::Saturn => 29.447_498,
        Body::Uranus => 84.016_846,
        Body::Neptune => 164.791_32,
        Body::Moon => 0.074_8,
    }
}

fn magnify(ui: &egui::Ui, hovered: bool, zoom: &mut f64) {
    if !hovered {
        return;
    }
    let wheel = ui.input(|i| i.zoom_delta());
    if (wheel - 1.0).abs() > 0.001 {
        *zoom = (*zoom * f64::from(wheel)).clamp(ZOOM_MIN, ZOOM_MAX);
    }
    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
    if scroll.abs() > 0.0 {
        let factor = (1.0 + f64::from(scroll) * 0.001_2).clamp(0.75, 1.3);
        *zoom = (*zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
    }
}

fn reset_zoom_rect(ui: &egui::Ui, full: egui::Rect) -> egui::Rect {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(RESET_ZOOM.to_owned(), font, egui::Color32::WHITE);
    let pad = ui.spacing().button_padding;
    let size = galley.size() + pad * 2.0;
    egui::Rect::from_min_size(
        egui::pos2(full.right() - 16.0 - size.x, full.top() + 86.0),
        egui::vec2(size.x, size.y.max(22.0)),
    )
}

fn place_reset_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    zoom: &mut f64,
    pan_x: &mut f64,
    pan_y: &mut f64,
    yaw: &mut f64,
    pitch: &mut f64,
    orbit_focus: &mut OrbitFocus,
) {
    let enabled = (*zoom - 1.0).abs() > 1.0e-3
        || pan_x.abs() > 1.0e-6
        || pan_y.abs() > 1.0e-6
        || yaw.abs() > 1.0e-6
        || (*pitch + FRAC_PI_2).abs() > 1.0e-6
        || *orbit_focus != OrbitFocus::Sun;
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            if ui
                .add_sized(rect.size(), egui::Button::new(RESET_ZOOM))
                .clicked()
            {
                *zoom = 1.0;
                *pan_x = 0.0;
                *pan_y = 0.0;
                *yaw = 0.0;
                *pitch = -FRAC_PI_2;
                *orbit_focus = OrbitFocus::Sun;
            }
        });
    });
}

fn map_room(full: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(full.left() + 12.0, full.top() + HEADER_H),
        egui::pos2(full.right() - 12.0, full.bottom() - 8.0),
    )
}

fn format_jd_ymd(jd: f64) -> String {
    match ephemeris::datetime_utc_from_jd(jd) {
        Some(dt) => format!("{}-{:02}-{:02}", dt.year(), dt.month(), dt.day()),
        None => format!("JD {jd:.1}"),
    }
}

/// Périhélie dans la plage du calendrier / animation (YEAR_MIN…YEAR_MAX).
fn perihelion_in_app_range(tp_jd: f64) -> bool {
    match ephemeris::datetime_utc_from_jd(tp_jd) {
        Some(dt) => (YEAR_MIN..=YEAR_MAX).contains(&dt.year()),
        None => false,
    }
}

/// Place l'horloge au périhélie (minute locale) et arrête l'animation.
fn jump_observation_to_perihelion(observation: &mut Observation, tp_jd: f64) {
    let Some(utc) = ephemeris::datetime_utc_from_jd(tp_jd) else {
        return;
    };
    let local = utc.with_timezone(&Local);
    let year = local.year();
    if !(YEAR_MIN..=YEAR_MAX).contains(&year) {
        return;
    }
    observation.when = state::truncate_minute(state::with_civil(
        local,
        year,
        local.month(),
        local.day(),
        local.hour(),
        local.minute(),
    ));
    observation.playback = Playback::Stopped;
}

fn paint_header(painter: &egui::Painter, full: egui::Rect, observation: &Observation) {
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 12.0),
        egui::Align2::LEFT_TOP,
        "Système Solaire (pas à l'échelle)",
        egui::FontId::proportional(22.0),
        SKY_GREEN,
    );
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 42.0),
        egui::Align2::LEFT_TOP,
        format!("{}  ·  heure locale", state::format_local(observation.when)),
        egui::FontId::proportional(16.0),
        LABEL,
    );
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 64.0),
        egui::Align2::LEFT_TOP,
        "Vue 3D. Molette ou W/S = zoom · Droit ou Q/E/R/F = rotation (autour de la sélection) · Gauche ou A/D = pan · Clic = centrer / détail · Reset = Soleil.",
        egui::FontId::proportional(14.0),
        DIM,
    );
}

fn paint_scale(painter: &egui::Painter, room: egui::Rect, px_per_au: f64) {
    if px_per_au <= 0.0 {
        return;
    }
    let candidates = [0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0];
    let target = 80.0;
    let mut best = 1.0;
    let mut best_err = f64::MAX;
    for &au in &candidates {
        let px = au * px_per_au;
        let err = (px - target).abs();
        if err < best_err {
            best_err = err;
            best = au;
        }
    }
    let len = (best * px_per_au) as f32;
    let y = room.bottom() - 18.0;
    let x0 = room.left() + 16.0;
    let x1 = x0 + len;
    let stroke = egui::Stroke::new(1.5, DIM);
    painter.line_segment([egui::pos2(x0, y), egui::pos2(x1, y)], stroke);
    painter.line_segment([egui::pos2(x0, y - 4.0), egui::pos2(x0, y + 4.0)], stroke);
    painter.line_segment([egui::pos2(x1, y - 4.0), egui::pos2(x1, y + 4.0)], stroke);
    let label = if best >= 1.0 {
        format!("{best:.0} UA")
    } else {
        format!("{best} UA")
    };
    painter.text(
        egui::pos2((x0 + x1) * 0.5, y - 8.0),
        egui::Align2::CENTER_BOTTOM,
        label,
        egui::FontId::proportional(12.0),
        DIM,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luma_at(img: &egui::ColorImage, x: usize, y: usize) -> i32 {
        let p = img.pixels[y * img.width() + x];
        (i32::from(p.r()) + i32::from(p.g()) + i32::from(p.b())) / 3
    }

    fn blank_orientation(pos: Vec3) -> Orientation {
        Orientation {
            x_axis: Vec3::new(1.0, 0.0, 0.0),
            y_axis: Vec3::new(0.0, 1.0, 0.0),
            z_axis: Vec3::new(0.0, 0.0, 1.0),
            to_observer: Vec3::new(0.0, 0.0, 1.0),
            to_sun: (-pos).normalized(),
        }
    }

    #[test]
    fn crescent_faces_the_sun_horizontally() {
        // Planète à gauche (−X) : droite du disque (= vers le Soleil) éclairée.
        let cam = Camera::from_angles(0.0, -FRAC_PI_2);
        let pos = Vec3::new(-1.0, 0.0, 0.0);
        let img = render_map_disc(
            Body::Mars,
            light_dir_cam(pos, &cam),
            &cam,
            &blank_orientation(pos),
            None,
            96,
        );
        let cx = img.width() / 2;
        let cy = img.height() / 2;
        let d = (img.width() as f32 * 0.28).round() as usize;
        let toward = luma_at(&img, cx + d, cy);
        let away = luma_at(&img, cx - d, cy);
        assert!(
            toward > away + 40,
            "horizontal: Soleil {toward} vs nuit {away}"
        );
    }

    #[test]
    fn crescent_faces_the_sun_vertically() {
        // Planète au-dessus (+Y) : avec light_dir_cam Y inversé, le haut
        // texture est clair ; l'UV Y à l'affichage le place vers le Soleil.
        let cam = Camera::from_angles(0.0, -FRAC_PI_2);
        let pos = Vec3::new(0.0, 1.0, 0.0);
        let img = render_map_disc(
            Body::Mars,
            light_dir_cam(pos, &cam),
            &cam,
            &blank_orientation(pos),
            None,
            96,
        );
        let cx = img.width() / 2;
        let cy = img.height() / 2;
        let d = (img.width() as f32 * 0.28).round() as usize;
        let toward = luma_at(&img, cx, cy - d); // haut texture
        let away = luma_at(&img, cx, cy + d);
        assert!(
            toward > away + 40,
            "vertical: Soleil {toward} vs nuit {away}"
        );
    }

    #[test]
    fn saturn_rings_cast_planet_shadow() {
        // Soleil à droite : anneau B éclairé à droite, ombre portée à gauche.
        let cam = Camera::from_angles(0.0, -FRAC_PI_2);
        let pos = Vec3::new(-1.0, 0.0, 0.0);
        // Quasi face-on + légère inclinaison (N·L > 0) sans faire sortir ρ de B.
        let z = Vec3::new(0.22, 0.0, 0.975_5).normalized();
        let x = Vec3::new(0.0, 1.0, 0.0);
        let y = z.cross(x).normalized();
        let orientation = Orientation {
            x_axis: x,
            y_axis: y,
            z_axis: z,
            to_observer: Vec3::new(0.0, 0.0, 1.0),
            to_sun: (-pos).normalized(),
        };
        let img = render_map_disc(
            Body::Saturn,
            light_dir_cam(pos, &cam),
            &cam,
            &orientation,
            None,
            256,
        );
        let cx = img.width() / 2;
        let cy = img.height() / 2;
        let extent = bodies::outer_radius(Body::Saturn.ring_zones());
        let globe_r = (256.0_f32 * 0.5 - 0.5) / extent as f32;
        let d = (1.70 * globe_r).round() as usize;
        let day = luma_at(&img, cx + d, cy);
        let night = luma_at(&img, cx - d, cy);
        assert!(
            day > night + 25,
            "anneaux: jour {day} vs ombre {night} (d={d})"
        );
    }

    #[test]
    fn far_sun_stays_inside_inner_orbits() {
        // Vue large : le Soleil reste une étoile brillante, pas un disque géant.
        let (far_core, far_halo) = sun_screen_px(1.3, 10.0, 1.0);
        assert!(
            far_core >= 1.2 && far_core <= 2.2,
            "noyau d'étoile : {far_core}"
        );
        assert!(
            far_halo >= 14.0 && far_halo <= 22.0,
            "halo étoile : {far_halo}"
        );
        // Orbites intérieures lisibles : le halo reste dans l'orbite terrestre.
        let (_mid_core, mid_halo) = sun_screen_px(1.3, 90.0, 1.0);
        assert!(mid_halo < 90.0 * SUN_HALO_MAX_AU + 0.01, "halo {mid_halo}");
        let (close_core, close_halo) = sun_screen_px(1.3, 2_000.0, 1.0);
        let close_diam = sun_display_px(1.3);
        assert!((close_halo - close_diam * 0.55).abs() < 0.01);
        assert!((close_core - close_diam * 0.10).abs() < 0.01);
        assert!(sun_star_amount(1.3, 10.0, 1.0) > 0.95);
        assert!(sun_star_amount(1.3, 2_000.0, 1.0) < 0.05);
        let mid = sun_star_amount(1.3, 400.0, 1.0);
        assert!(mid > 0.15 && mid < 0.85, "transition trop brusque : {mid}");
    }

    #[test]
    fn faint_comet_points_shrink_with_magnitude() {
        let brightish = faint_comet_radius_px(6.0);
        let faint = faint_comet_radius_px(14.0);
        assert!(brightish <= 4.5 && brightish >= 2.1);
        assert!(faint < brightish);
        assert!(faint_comet_radius_px(20.0) >= 2.0);
    }

    #[test]
    fn comet_orbits_stay_visible_and_distinct_from_planet_orbits() {
        let planet = line_color(ORBIT);
        let comet = line_color(COMET_ORBIT);
        let luma = |c: [f32; 4]| (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) * c[3];
        assert!(
            comet[3] > 0.9,
            "orbite de comète trop transparente : {}",
            comet[3]
        );
        assert!(
            luma(comet) > 0.16,
            "orbite de comète trop sombre : {}",
            luma(comet)
        );
        assert!(
            (planet[0] - planet[1]).abs() < 0.01 && (planet[1] - planet[2]).abs() < 0.01,
            "orbite planète pas grise"
        );
        assert!(
            (luma(planet) - 0.657).abs() < 0.01,
            "orbite planète pas à la luminosité du cyan : {}",
            luma(planet)
        );
        assert!(
            luma(comet) < luma(planet) * 0.55,
            "orbite de comète pas assez foncée : {} / {}",
            luma(comet),
            luma(planet)
        );
    }

    #[test]
    fn moon_display_matches_earth_scale_and_two_radii() {
        let size_scale = 1.0;
        let earth_r = planet_visual_radius_px(Body::Earth, size_scale);
        let moon_r = moon_visual_radius_px(size_scale);
        let ratio = moon_radius_ratio();
        assert!(
            (f64::from(moon_r) / f64::from(earth_r) - ratio).abs() < 1.0e-5,
            "rayon Lune {moon_r} / Terre {earth_r}, ratio attendu {ratio}"
        );

        // Plancher de la Terre : le ratio lunaire reste celui des rayons réels.
        let tiny = planet_visual_radius_px(Body::Earth, 0.01);
        let moon_tiny = moon_visual_radius_px(0.01);
        assert!((f64::from(moon_tiny) / f64::from(tiny) - ratio).abs() < 1.0e-5);

        let px_per_au = 12.0;
        let earth_r_au = earth_display_radius_au(size_scale, px_per_au);
        let jd = 2_460_000.5;
        let earth = ephemeris::heliocentric_ecliptic(Body::Earth, jd);
        let moon = moon_display_pos(jd, earth_r_au);
        let dist = (moon - earth).length();
        assert!(
            (dist - MOON_DISPLAY_DISTANCE_R * earth_r_au).abs() < 1.0e-12,
            "distance {dist}, attendu {}",
            MOON_DISPLAY_DISTANCE_R * earth_r_au
        );
        let dir = moon_geocentric_ecliptic(jd).normalized();
        let placed = (moon - earth).normalized();
        assert!(
            (placed - dir).length() < 1.0e-9,
            "la Lune n'est pas dans la direction géocentrique réelle"
        );
    }
}
