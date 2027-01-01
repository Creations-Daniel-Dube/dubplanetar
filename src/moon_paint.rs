// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-31        *
// ***************************************************
//! Dessin des satellites d'une planète, partagé par la fenêtre satellites et l'oculaire.

use std::sync::Arc;

use image::{Rgba, RgbaImage};

use crate::bodies::{self, Body};
use crate::disk::{self, DiskInput};
use crate::parametres_visuels;
use crate::satellites::{MAG_LIMIT, Satellite};
use crate::star_draw::{self, StarSprites};
use crate::telescope_optics;
use crate::vision;

/// Limite et lumière de l'oculaire. Absent : dessin de la fenêtre satellites.
#[derive(Clone, Copy)]
pub struct TelescopeSight {
    pub limiting_mag: f64,
    pub light_gain: f64,
    /// Facteur d'affichage, le même que pour les étoiles du champ.
    pub brightness: f32,
    /// Pupille de sortie, pour la luminosité de surface des disques résolus.
    pub exit_pupil_mm: f64,
}

/// Éclat d'un disque de lune dans la fenêtre satellites, calé comme au télescope
/// sur la pupille de l'œil. La Lune reste plus claire que la Terre.
fn chart_moon_light(moon: &Satellite) -> f32 {
    if moon.name == "Lune" {
        parametres_visuels::lumiere_lune_hors_ecran_lune(
            telescope_optics::planet_layer_gain(moon.magnitude, telescope_optics::EYE_PUPIL_MM)
                .max(vision::NORMAL_MOON_LIGHT),
        )
    } else {
        parametres_visuels::lumiere_satellite(telescope_optics::disk_layer_gain(
            false,
            telescope_optics::disk_display_light(moon.magnitude, telescope_optics::EYE_PUPIL_MM),
        ))
    }
}

fn opacite_corps(moon: &Satellite) -> f32 {
    if moon.name == "Lune" {
        parametres_visuels::FACTEUR_LUMINOSITE_LUNE_HORS_ECRAN_LUNE
    } else {
        parametres_visuels::FACTEUR_LUMINOSITE_SATELLITES
    }
}

fn lumiere_corps(moon: &Satellite, gain: f32) -> f32 {
    if moon.name == "Lune" {
        parametres_visuels::lumiere_lune_hors_ecran_lune(gain)
    } else {
        parametres_visuels::lumiere_satellite(gain)
    }
}

/// 1 à la magnitude 5, 0 au-delà de 16. L'étirement en puissance garde
/// Ganymède clair et un satellite de magnitude 15 à peine visible.
pub(crate) fn point_gain(magnitude: f64) -> f64 {
    if magnitude > MAG_LIMIT {
        return 0.0;
    }
    let flux = 10_f64.powf(-0.4 * (magnitude - 5.0));
    flux.powf(0.3).clamp(0.0, 1.0)
}

struct MoonMap {
    stem: &'static str,
    stamp: Option<(u64, u64)>,
    image: Option<Arc<RgbaImage>>,
}

struct MoonTex {
    name: String,
    radius_px: i32,
    gain_q: i32,
    light_q: i32,
    eyepiece: bool,
    minute: i64,
    stamp: Option<(u64, u64)>,
    texture: egui::TextureHandle,
}

/// Cartes et disques des lunes, réutilisés d'une image à l'autre.
pub struct MoonPainter {
    maps: Vec<MoonMap>,
    textures: Vec<MoonTex>,
}

impl MoonPainter {
    pub fn new() -> Self {
        Self {
            maps: Vec::new(),
            textures: Vec::new(),
        }
    }

    pub fn paint_shadow(
        painter: &egui::Painter,
        center: egui::Pos2,
        sign: f32,
        scale: f64,
        shadow: &crate::satellites::Shadow,
    ) {
        let diameter = shadow.diameter_arcsec * scale;
        if diameter < 1.2 {
            return;
        }
        let at = place(center, sign, scale, shadow.east_arcsec, shadow.north_arcsec);
        painter.circle_filled(
            at,
            (diameter as f32 * 0.5).max(1.2),
            egui::Color32::from_black_alpha(170),
        );
    }

    pub fn paint_moon(
        &mut self,
        painter: &egui::Painter,
        ctx: &egui::Context,
        center: egui::Pos2,
        sign: f32,
        scale: f64,
        ppp: f64,
        minute: i64,
        moon: &Satellite,
        show_name: bool,
        label_color: egui::Color32,
        sight: Option<TelescopeSight>,
        sprites: Option<&StarSprites>,
        fov_deg: f32,
        chart_view: bool,
    ) {
        if moon.hidden {
            return;
        }
        let at = place(center, sign, scale, moon.east_arcsec, moon.north_arcsec);
        let diameter_px = moon.diameter_arcsec * scale * ppp;
        if let Some(sight) = sight {
            if diameter_px >= 3.0 {
                let Some(alpha) = telescope_optics::resolved_moon_alpha(
                    moon.magnitude as f32,
                    sight.light_gain,
                    sight.limiting_mag,
                    sight.brightness,
                ) else {
                    return;
                };
                let gain = f64::from(alpha) / 255.0;
                let radius_px = (diameter_px * 0.5).round().max(2.0) as i32;
                let gain_q = (gain * 40.0).round() as i32;
                let moon_light = lumiere_corps(
                    moon,
                    telescope_optics::disk_layer_gain(
                        false,
                        telescope_optics::disk_display_light(moon.magnitude, sight.exit_pupil_mm),
                    ) * telescope_optics::exit_pupil_tone(sight.exit_pupil_mm),
                );
                let texture =
                    self.moon_disk(ctx, moon, minute, radius_px, gain_q, gain, moon_light, true);
                let ppp_f = ppp as f32;
                let size = texture.size();
                let display = egui::vec2(size[0] as f32 / ppp_f, size[1] as f32 / ppp_f);
                painter.image(
                    texture.id(),
                    egui::Rect::from_center_size(at, display),
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            } else if let Some(sprites) = sprites {
                let [r, g, b] = moon.color;
                // Même portrait qu'une étoile de même magnitude.
                let aperture_mm = (telescope_optics::EYE_PUPIL_MM
                    * sight.light_gain.max(1.0).sqrt()) as f32;
                star_draw::paint_point_eyepiece(
                    sprites,
                    painter,
                    at,
                    moon.magnitude as f32,
                    egui::Color32::from_rgb(r, g, b),
                    sight.limiting_mag,
                    fov_deg,
                    opacite_corps(moon),
                    aperture_mm,
                );
            }
        } else {
            let gain = if chart_view {
                1.0
            } else {
                point_gain(moon.magnitude)
            };
            if gain <= 0.0 {
                return;
            }
            let diameter_pts = (moon.diameter_arcsec * scale) as f32;
            if diameter_pts >= telescope_optics::DISK_VISIBLE_PTS {
                let radius_px = (diameter_px * 0.5).round().max(2.0) as i32;
                let gain_q = (gain * 40.0).round() as i32;
                let light = if chart_view {
                    chart_moon_light(moon)
                } else if moon.name == "Lune" {
                    parametres_visuels::lumiere_lune_hors_ecran_lune(vision::NORMAL_MOON_LIGHT)
                } else {
                    parametres_visuels::lumiere_satellite(vision::NORMAL_PLANET_LIGHT)
                };
                let texture =
                    self.moon_disk(ctx, moon, minute, radius_px, gain_q, gain, light, false);
                let ppp_f = ppp as f32;
                let size = texture.size();
                let display = egui::vec2(size[0] as f32 / ppp_f, size[1] as f32 / ppp_f);
                painter.image(
                    texture.id(),
                    egui::Rect::from_center_size(at, display),
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            } else if let Some(sprites) = sprites {
                let [r, g, b] = moon.color;
                if chart_view {
                    crate::star_draw::paint_point_eyepiece(
                        sprites,
                        painter,
                        at,
                        moon.magnitude as f32,
                        egui::Color32::from_rgb(r, g, b),
                        MAG_LIMIT,
                        fov_deg,
                        opacite_corps(moon),
                        telescope_optics::DEFAULT_APERTURE_MM as f32,
                    );
                } else {
                    crate::star_draw::paint_point(
                        sprites,
                        painter,
                        at,
                        moon.magnitude as f32,
                        egui::Color32::from_rgb(r, g, b),
                        MAG_LIMIT,
                        fov_deg,
                        opacite_corps(moon),
                    );
                }
            }
        }
        if !show_name {
            return;
        }
        let diameter_pts = (moon.diameter_arcsec * scale) as f32;
        let radius = if diameter_pts >= telescope_optics::DISK_VISIBLE_PTS {
            diameter_pts * 0.5
        } else {
            star_draw::display_radius(moon.magnitude as f32, fov_deg).max(1.2)
        };
        painter.text(
            egui::pos2(at.x, at.y + radius + 3.0),
            egui::Align2::CENTER_TOP,
            moon.name,
            egui::FontId::proportional(12.0),
            label_color,
        );
    }

    fn moon_map(&mut self, stem: &'static str) -> (Option<(u64, u64)>, Option<Arc<RgbaImage>>) {
        let stamp = bodies::texture_stamp_stem(stem);
        if let Some(found) = self.maps.iter().find(|m| m.stem == stem) {
            if found.stamp == stamp {
                return (found.stamp, found.image.clone());
            }
        }
        let image = stamp
            .and_then(|_| bodies::load_texture_stem(stem))
            .map(Arc::new);
        if let Some(found) = self.maps.iter_mut().find(|m| m.stem == stem) {
            found.stamp = stamp;
            found.image = image.clone();
        } else {
            self.maps.push(MoonMap {
                stem,
                stamp,
                image: image.clone(),
            });
        }
        (stamp, image)
    }

    fn moon_disk(
        &mut self,
        ctx: &egui::Context,
        moon: &Satellite,
        minute: i64,
        radius_px: i32,
        gain_q: i32,
        gain: f64,
        light: f32,
        eyepiece: bool,
    ) -> egui::TextureHandle {
        let light_q = (light * 200.0).round() as i32;
        let (stamp, map) = match moon.texture_stem {
            Some(stem) => self.moon_map(stem),
            None => (None, None),
        };
        if let Some(found) = self.textures.iter().find(|tex| {
            tex.name == moon.name
                && tex.radius_px == radius_px
                && tex.gain_q == gain_q
                && tex.light_q == light_q
                && tex.eyepiece == eyepiece
                && tex.minute == minute
                && tex.stamp == stamp
        }) {
            return found.texture.clone();
        }
        let lunar = moon.name == "Lune";
        let image = disk::render_disk(
            &DiskInput {
                orientation: &moon.orientation,
                flattening: if lunar { Body::Moon.flattening() } else { 0.0 },
                albedo: moon.color,
                texture: map.as_deref(),
                lon_offset_turns: if lunar {
                    Body::Moon.texture_lon_offset()
                } else {
                    0.0
                },
                bump: None,
                rings: &[],
                draw_axis: false,
                look: if lunar {
                    disk::look_for(Body::Moon, minute as f64 / 1_440.0, moon.illuminated)
                } else {
                    disk::look_airless()
                },
            },
            f64::from(radius_px),
            if lunar { 256 } else { 96 },
        );
        let tinted = tint_disk(&image, gain);
        let mut color = egui::ColorImage::from_rgba_unmultiplied(
            [tinted.width() as usize, tinted.height() as usize],
            tinted.as_raw(),
        );
        vision::scale_disk(&mut color, light);
        if let Some(found) = self.textures.iter_mut().find(|tex| tex.name == moon.name) {
            found.texture.set(color, egui::TextureOptions::LINEAR);
            found.radius_px = radius_px;
            found.gain_q = gain_q;
            found.light_q = light_q;
            found.eyepiece = eyepiece;
            found.minute = minute;
            found.stamp = stamp;
            return found.texture.clone();
        }
        let texture = ctx.load_texture(
            format!("sat-{}", moon.name),
            color,
            egui::TextureOptions::LINEAR,
        );
        self.textures.push(MoonTex {
            name: moon.name.to_owned(),
            radius_px,
            gain_q,
            light_q,
            eyepiece,
            minute,
            stamp,
            texture: texture.clone(),
        });
        texture
    }
}

pub fn place(center: egui::Pos2, sign: f32, scale: f64, east: f64, north: f64) -> egui::Pos2 {
    center
        + egui::vec2(
            sign * east as f32 * scale as f32,
            sign * north as f32 * scale as f32,
        )
}

fn tint_disk(src: &RgbaImage, gain: f64) -> RgbaImage {
    let mut dst = src.clone();
    for px in dst.pixels_mut() {
        if px[3] == 0 {
            continue;
        }
        *px = Rgba([
            (f64::from(px[0]) * gain).round().clamp(0.0, 255.0) as u8,
            (f64::from(px[1]) * gain).round().clamp(0.0, 255.0) as u8,
            (f64::from(px[2]) * gain).round().clamp(0.0, 255.0) as u8,
            px[3],
        ]);
    }
    dst
}
