// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-31        *
// ***************************************************
//! Bulle d'info au survol d'un objet céleste.

use chrono::{DateTime, Datelike, Utc};

use crate::bodies::Body;
use crate::comet_catalog::CometElements;
use crate::comet_ephemeris;
use crate::ephemeris::{Appearance, SunApparent, Vec3};
use crate::sat_propagate::{self, SatFix};
use crate::satellites::Satellite;
use crate::star_catalog::{self, ProjectedStar};
use crate::state::Viewpoint;
use crate::vision;

const HIT_RADIUS_PX: f32 = 10.0;
const FILL: egui::Color32 = egui::Color32::from_rgb(18, 22, 32);
const EDGE: egui::Color32 = egui::Color32::from_rgb(70, 190, 110);
const LABEL: egui::Color32 = egui::Color32::from_rgb(220, 228, 236);
const MUTED: egui::Color32 = egui::Color32::from_rgb(160, 170, 185);
const SUN_COLOR: egui::Color32 = egui::Color32::from_rgb(255, 220, 80);
const COMET_COLOR: egui::Color32 = egui::Color32::from_rgb(180, 220, 255);
const SUN_MAG: f64 = -26.7;
const AU_KM: f64 = 149_597_870.7;

/// Contenu d'une bulle d'info, reconstruit à chaque survol.
#[derive(Clone, Debug)]
pub struct InfoBubble {
    pub title: String,
    pub lines: Vec<String>,
    pub swatch: Option<egui::Color32>,
    pub swatch_note: Option<String>,
    pub anchor: egui::Pos2,
}

impl InfoBubble {
    fn new(title: impl Into<String>, anchor: egui::Pos2) -> Self {
        Self {
            title: title.into(),
            lines: Vec::new(),
            swatch: None,
            swatch_note: None,
            anchor,
        }
    }

    fn line(&mut self, text: impl Into<String>) {
        self.lines.push(text.into());
    }
}

/// Position écran d'une étoile projetée.
pub fn star_screen_pos(
    star: &ProjectedStar,
    center: egui::Pos2,
    east_sign: f32,
    north_sign: f32,
    px_per_arcsec: f64,
) -> egui::Pos2 {
    let scale = px_per_arcsec as f32;
    center
        + egui::vec2(
            east_sign * star.east_arcsec as f32 * scale,
            north_sign * star.north_arcsec as f32 * scale,
        )
}

/// Étoile la plus proche du pointeur (à égalité : la plus brillante).
pub fn pick_star(
    pointer: egui::Pos2,
    stars: &[ProjectedStar],
    center: egui::Pos2,
    east_sign: f32,
    north_sign: f32,
    px_per_arcsec: f64,
    hit_radius_px: f32,
) -> Option<(usize, egui::Pos2)> {
    if px_per_arcsec <= 0.0 || stars.is_empty() {
        return None;
    }
    let mut best: Option<(usize, f32, f32, egui::Pos2)> = None;
    let hit2 = hit_radius_px * hit_radius_px;
    for (i, star) in stars.iter().enumerate() {
        let pos = star_screen_pos(star, center, east_sign, north_sign, px_per_arcsec);
        let d2 = pointer.distance_sq(pos);
        if d2 > hit2 {
            continue;
        }
        match best {
            None => best = Some((i, d2, star.mag, pos)),
            Some((_, bd2, bmag, _)) => {
                if d2 < bd2 - 1e-6 || ((d2 - bd2).abs() <= 1e-6 && star.mag < bmag) {
                    best = Some((i, d2, star.mag, pos));
                }
            }
        }
    }
    best.map(|(i, _, _, pos)| (i, pos))
}

/// Rayon de ramassage d'une étoile, au moins 10 points.
pub fn star_hit_radius(stars: &[ProjectedStar], fov_deg: f32) -> f32 {
    stars
        .iter()
        .map(|star| crate::star_draw::display_radius(star.mag, fov_deg))
        .fold(HIT_RADIUS_PX, f32::max)
}

/// Pointeur au survol, sauf pendant un glisser.
pub fn hover_pointer(response: &egui::Response) -> Option<egui::Pos2> {
    if response.dragged() {
        return None;
    }
    response.hover_pos()
}

pub fn hit_circle(pointer: egui::Pos2, center: egui::Pos2, radius: f32) -> bool {
    pointer.distance(center) <= radius.max(8.0)
}

/// Étoile de champ sous le pointeur.
pub fn hover_star(
    pointer: egui::Pos2,
    stars: &[ProjectedStar],
    center: egui::Pos2,
    east_sign: f32,
    north_sign: f32,
    px_per_arcsec: f64,
    fov_deg: f32,
) -> Option<InfoBubble> {
    let hit_radius = star_hit_radius(stars, fov_deg);
    let (idx, pos) = pick_star(
        pointer,
        stars,
        center,
        east_sign,
        north_sign,
        px_per_arcsec,
        hit_radius,
    )?;
    Some(from_star(&stars[idx], pos))
}

pub fn from_star(star: &ProjectedStar, anchor: egui::Pos2) -> InfoBubble {
    from_star_parts(&star.name, star.mag, star.bv, anchor)
}

pub fn from_star_parts(
    name: &str,
    mag: f32,
    bv: Option<f32>,
    anchor: egui::Pos2,
) -> InfoBubble {
    let mut bubble = InfoBubble::new(name, anchor);
    bubble.line(format!("Magnitude  {mag:.1}"));
    bubble.swatch = Some(star_catalog::color_for_bv(bv));
    bubble.swatch_note = Some(match bv {
        Some(bv) => format!("B−V = {bv:.2}"),
        None => "B−V = —".to_string(),
    });
    bubble
}

pub fn from_body(
    body: Body,
    jd: f64,
    viewpoint: Viewpoint,
    anchor: egui::Pos2,
    satellites_hint: bool,
) -> InfoBubble {
    if viewpoint.as_body() == body {
        return from_observer_body(body, anchor);
    }
    let app = if body == Body::Moon {
        crate::ephemeris::appearance(Body::Moon, jd)
    } else {
        crate::ephemeris::appearance_from(body, viewpoint, jd)
    };
    from_appearance(body, jd, &app, anchor, satellites_hint)
}

fn from_observer_body(body: Body, anchor: egui::Pos2) -> InfoBubble {
    let mut bubble = InfoBubble::new(body.name_fr(), anchor);
    let [r, g, b] = body.albedo();
    bubble.swatch = Some(egui::Color32::from_rgb(r, g, b));
    let (eq, _) = body.radii_km();
    bubble.line(format!("Rayon équatorial  {} km", fr_num(eq, 1)));
    bubble.line("Point de vue de l'observateur");
    bubble
}

pub fn from_appearance(
    body: Body,
    jd: f64,
    app: &Appearance,
    anchor: egui::Pos2,
    satellites_hint: bool,
) -> InfoBubble {
    if body == Body::Moon {
        return from_moon(jd, app, anchor);
    }
    let mut bubble = InfoBubble::new(body.name_fr(), anchor);
    let mag = vision::body_magnitude(body, jd, app);
    bubble.line(format!("Magnitude  {}", fr_num(mag, 1)));
    let [r, g, b] = body.albedo();
    bubble.swatch = Some(egui::Color32::from_rgb(r, g, b));
    bubble.line(format!("Distance  {} UA", fr_num(app.distance_au, 3)));
    bubble.line(format!(
        "Diamètre  {}\"",
        fr_num(app.eq_diameter_arcsec, 1)
    ));
    bubble.line(format!(
        "Éclairée  {} %",
        (app.illuminated * 100.0).round() as i32
    ));
    bubble.line(format!(
        "Phase  {}°",
        fr_num(app.phase_angle_rad.to_degrees(), 1)
    ));
    bubble.line(format!(
        "Latitude sous l'observateur  {}°",
        fr_num(app.sub_observer_lat_rad.to_degrees(), 1)
    ));
    bubble.line(format!(
        "Axe du pôle  {}°",
        fr_num(wrap_degrees(app.pole_pa_rad.to_degrees()), 1)
    ));
    bubble.line(format!(
        "Limbe éclairé  {}°",
        fr_num(wrap_degrees(app.bright_limb_pa_rad.to_degrees()), 1)
    ));
    if satellites_hint {
        bubble.line("Double-clic : satellites");
    }
    bubble
}

fn from_moon(jd: f64, app: &Appearance, anchor: egui::Pos2) -> InfoBubble {
    let mut bubble = InfoBubble::new("Lune", anchor);
    let mag = vision::body_magnitude(Body::Moon, jd, app);
    bubble.line(format!("Magnitude  {}", fr_num(mag, 1)));
    let [r, g, b] = Body::Moon.albedo();
    bubble.swatch = Some(egui::Color32::from_rgb(r, g, b));
    let km = app.distance_au * AU_KM;
    bubble.line(format!("Distance  {} km", fr_num(km, 0)));
    bubble.line(format!(
        "Diamètre  {}′",
        fr_num(app.eq_diameter_arcsec / 60.0, 1)
    ));
    bubble.line(format!(
        "Éclairée  {} %",
        (app.illuminated * 100.0).round() as i32
    ));
    let (phase, _) = crate::capture_sky::moon_phase_label(jd);
    bubble.line(format!(
        "Phase  {phase}  ·  {}°",
        fr_num(app.phase_angle_rad.to_degrees(), 1)
    ));
    bubble.line(format!(
        "Latitude sub-terrestre  {}°",
        fr_num(app.sub_observer_lat_rad.to_degrees(), 1)
    ));
    bubble
}

pub fn from_sun(
    sun: &SunApparent,
    filter_label: Option<&str>,
    anchor: egui::Pos2,
) -> InfoBubble {
    let mut bubble = InfoBubble::new("Soleil", anchor);
    bubble.line(format!("Magnitude  {}", fr_num(SUN_MAG, 1)));
    bubble.swatch = Some(SUN_COLOR);
    bubble.line(format!("Distance  {} UA", fr_num(sun.distance_au, 4)));
    bubble.line(format!(
        "Diamètre  {}′",
        fr_num(sun.eq_diameter_arcsec / 60.0, 1)
    ));
    bubble.line("Disque entier, sans phase");
    if let Some(filter) = filter_label {
        bubble.line(format!("Filtre  {filter}"));
    }
    bubble
}

pub fn from_comet(
    comet: &CometElements,
    jd: f64,
    observer: Body,
    anchor: egui::Pos2,
) -> InfoBubble {
    let mut bubble = InfoBubble::new(comet.label().to_string(), anchor);
    if comet.label() != comet.designation {
        bubble.line(format!("Désignation  {}", comet.designation));
    }
    match comet_ephemeris::predicted_magnitude_from(comet, jd, observer) {
        Some(mag) => bubble.line(format!("Magnitude estimée  {}", fr_num(mag, 1))),
        None => bubble.line("Magnitude estimée  —"),
    }
    bubble.swatch = Some(COMET_COLOR);
    let r = comet_ephemeris::heliocentric_distance(comet, jd);
    let delta = comet_ephemeris::distance_from(comet, jd, observer);
    bubble.line(format!("r  {} UA", fr_num(r, 3)));
    bubble.line(format!("Δ  {} UA", fr_num(delta, 3)));
    bubble.line(format!("H  {}   n  {}", fr_num(comet.h_mag, 1), fr_num(comet.slope, 1)));
    bubble
}

pub fn from_natural_moon(moon: &Satellite, planet: Body, anchor: egui::Pos2) -> InfoBubble {
    let mut bubble = InfoBubble::new(moon.name, anchor);
    bubble.line(format!("Autour de  {}", planet.name_fr()));
    bubble.line(format!("Magnitude  {}", fr_num(moon.magnitude, 1)));
    bubble.swatch = Some(egui::Color32::from_rgb(
        moon.color[0],
        moon.color[1],
        moon.color[2],
    ));
    bubble.line(format!(
        "Diamètre  {}\"",
        fr_num(moon.diameter_arcsec, 2)
    ));
    if moon.name == "Lune" || (moon.illuminated - 1.0).abs() > 0.01 {
        bubble.line(format!(
            "Éclairée  {} %",
            (moon.illuminated * 100.0).round() as i32
        ));
    }
    bubble
}

pub fn from_sat_fix(fix: &SatFix, when: DateTime<Utc>, anchor: egui::Pos2) -> InfoBubble {
    let mut bubble = InfoBubble::new(fix.name.clone(), anchor);
    bubble.line(format!("{}  ·  NORAD {}", fix.kind, fix.norad_id));
    bubble.line(format!(
        "Altitude  {:.0} km  ·  i {:.1}°",
        fix.alt_km, fix.inclination_deg
    ));
    let age = sat_propagate::epoch_age_days(fix.epoch, when);
    bubble.line(format!(
        "Époque  {:04}-{:02}-{:02}  ·  âge {:.1} j",
        fix.epoch.year(),
        fix.epoch.month(),
        fix.epoch.day(),
        age
    ));
    bubble
}

pub fn with_horizontal(mut bubble: InfoBubble, az_deg: f64, alt_deg: f64) -> InfoBubble {
    bubble.line(format!(
        "Azimut  {}°   Hauteur  {}°",
        fr_num(az_deg, 1),
        fr_num(alt_deg, 1)
    ));
    bubble
}

/// Étoile HYG du fond Système Solaire, même projection que le shader GPU.
pub fn hover_solar_star(
    pointer: egui::Pos2,
    room: egui::Rect,
    sky_right: Vec3,
    sky_up: Vec3,
    sky_look: Vec3,
    focal_px: f32,
    ppp: f32,
) -> Option<InfoBubble> {
    let ppp = ppp.max(0.5);
    let half_w = room.width() * ppp * 0.5;
    let half_h = room.height() * ppp * 0.5;
    let fov = crate::star_draw::fov_for_magnification(1.0);
    let mut best: Option<(f32, f32, InfoBubble)> = None;
    for star in star_catalog::stars() {
        if star.mag > 8.0 {
            continue;
        }
        let Some(rc) = crate::star_draw::compute_rc_mag(star.mag, fov) else {
            continue;
        };
        let dir = star_catalog::ra_dec_unit(star.ra, star.dec);
        let depth = dir.dot(sky_look);
        if depth <= 1.0e-5 {
            continue;
        }
        let x = dir.dot(sky_right) / depth;
        let y = dir.dot(sky_up) / depth;
        let px = (x as f32) * focal_px;
        let py = (y as f32) * focal_px;
        let size = rc.radius.max(0.6);
        if px.abs() > half_w + size || py.abs() > half_h + size {
            continue;
        }
        let screen = egui::pos2(
            room.center().x + px / ppp,
            room.center().y - py / ppp,
        );
        let hit = size.max(HIT_RADIUS_PX) / ppp.max(0.5);
        let dist = pointer.distance(screen);
        if dist > hit {
            continue;
        }
        let bubble = from_star_parts(&star.display_name(), star.mag, star.bv, screen);
        match &best {
            None => best = Some((dist, star.mag, bubble)),
            Some((bd, bmag, _)) => {
                if dist < *bd - 1e-3 || ((dist - *bd).abs() <= 1e-3 && star.mag < *bmag) {
                    best = Some((dist, star.mag, bubble));
                }
            }
        }
    }
    best.map(|(_, _, bubble)| bubble)
}

/// Affiche la bulle au survol, sans bouton de fermeture.
pub fn show_hover(ui: &egui::Ui, bubble: &InfoBubble) {
    let popup_id = ui.make_persistent_id("object-info-hover");
    egui::Area::new(popup_id)
        .order(egui::Order::Foreground)
        .fixed_pos(bubble.anchor + egui::vec2(12.0, -8.0))
        .pivot(egui::Align2::LEFT_BOTTOM)
        .constrain(true)
        .interactable(false)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style())
                .fill(FILL)
                .stroke(egui::Stroke::new(1.0, EDGE))
                .corner_radius(8.0)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.set_min_width(160.0);
                    ui.label(
                        egui::RichText::new(&bubble.title)
                            .size(15.0)
                            .color(LABEL)
                            .strong(),
                    );
                    ui.add_space(4.0);
                    for line in &bubble.lines {
                        ui.label(egui::RichText::new(line).size(13.0).color(LABEL));
                    }
                    if let Some(color) = bubble.swatch {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Couleur").size(13.0).color(LABEL));
                            let (rect, _) =
                                ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                            ui.painter().rect_filled(rect, 3.0, color);
                            ui.painter().rect_stroke(
                                rect,
                                3.0,
                                egui::Stroke::new(1.0, MUTED),
                                egui::StrokeKind::Outside,
                            );
                            if let Some(note) = &bubble.swatch_note {
                                ui.label(egui::RichText::new(note).size(13.0).color(MUTED));
                            }
                        });
                    }
                });
        });
}

pub fn fr_num(value: f64, digits: usize) -> String {
    format!("{:.*}", digits, value).replace('.', ",")
}

fn wrap_degrees(mut degrees: f64) -> f64 {
    degrees %= 360.0;
    if degrees < 0.0 {
        degrees += 360.0;
    }
    degrees
}
