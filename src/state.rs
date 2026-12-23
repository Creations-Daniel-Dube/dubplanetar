// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-05        *
// ***************************************************
//! Instant d'observation partagé par tous les panneaux.

use chrono::{DateTime, Datelike, Local, LocalResult, NaiveDate, TimeZone, Timelike, Utc};

use crate::bodies::Body;
use crate::star_info::StarInfoBubble;

/// Planète depuis laquelle on regarde. `Earth` est le réglage de départ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewpoint {
    Earth,
    Mercury,
    Venus,
    Mars,
    Jupiter,
    Saturn,
    Uranus,
    Neptune,
}

impl Viewpoint {
    pub const ALL: [Viewpoint; 8] = [
        Viewpoint::Earth,
        Viewpoint::Mercury,
        Viewpoint::Venus,
        Viewpoint::Mars,
        Viewpoint::Jupiter,
        Viewpoint::Saturn,
        Viewpoint::Uranus,
        Viewpoint::Neptune,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Viewpoint::Earth => "Terre",
            Viewpoint::Mercury => "Mercure",
            Viewpoint::Venus => "Vénus",
            Viewpoint::Mars => "Mars",
            Viewpoint::Jupiter => "Jupiter",
            Viewpoint::Saturn => "Saturne",
            Viewpoint::Uranus => "Uranus",
            Viewpoint::Neptune => "Neptune",
        }
    }

    /// Complément de « depuis … » : « la Terre », « Mars ».
    pub fn depuis(self) -> &'static str {
        match self {
            Viewpoint::Earth => "la Terre",
            other => other.label(),
        }
    }

    pub fn as_body(self) -> Body {
        match self {
            Viewpoint::Earth => Body::Earth,
            Viewpoint::Mercury => Body::Mercury,
            Viewpoint::Venus => Body::Venus,
            Viewpoint::Mars => Body::Mars,
            Viewpoint::Jupiter => Body::Jupiter,
            Viewpoint::Saturn => Body::Saturn,
            Viewpoint::Uranus => Body::Uranus,
            Viewpoint::Neptune => Body::Neptune,
        }
    }

    /// Case de la grille : la planète d'où l'on regarde est remplacée par la Terre.
    pub fn shown(self, place: Body) -> Body {
        if self.as_body() == place {
            Body::Earth
        } else {
            place
        }
    }
}

pub const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// Bornes du calendrier / animation (comètes historiques jusqu'à César ≈ −43).
pub const YEAR_MIN: i32 = -100;
pub const YEAR_MAX: i32 = 2500;

/// Sens de la lecture. `Stopped` laisse la date immobile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playback {
    Stopped,
    Forward,
    Backward,
}

/// Unité du saut d'animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepUnit {
    Seconds,
    Minutes,
    Hours,
    Days,
    Months,
    Years,
}

impl StepUnit {
    pub fn label(self) -> &'static str {
        match self {
            StepUnit::Seconds => "Secondes",
            StepUnit::Minutes => "Minutes",
            StepUnit::Hours => "Heures",
            StepUnit::Days => "Jours",
            StepUnit::Months => "Mois",
            StepUnit::Years => "Années",
        }
    }

    pub fn max_amount(self) -> i32 {
        match self {
            StepUnit::Seconds => 60,
            StepUnit::Minutes => 60,
            StepUnit::Hours => 24,
            StepUnit::Days => 365,
            StepUnit::Months => 12,
            StepUnit::Years => 10,
        }
    }
}

/// Étoile à repérer sur la page Lune (occultation depuis Éphémérides).
#[derive(Clone, Debug)]
pub struct LabeledStar {
    pub label: String,
    pub ra: f64,
    pub dec: f64,
    pub mag: f32,
    pub bv: Option<f32>,
}

pub struct Observation {
    pub when: DateTime<Local>,
    /// Si vrai, le nord céleste est affiché vers le bas (comme dans un télescope).
    pub north_down: bool,
    pub playback: Playback,
    pub step_amount: i32,
    pub step_unit: StepUnit,
    /// Instant où le prochain pas est dû. `None` quand la lecture est arrêtée.
    pub next_step: Option<std::time::Instant>,
    /// La vue visible attend encore le disque de l'instant courant.
    pub waiting_for_image: bool,
    /// Origine des vues Planètes et Soleil. La Lune reste géocentrique.
    pub viewpoint: Viewpoint,
    /// Trait bleu de l'axe du pôle. Décoché : aucun trait.
    pub show_pole_axis: bool,
    /// Étoiles faibles (8 < mag ≤ 12) sur les vues à champ étroit. Coché par défaut.
    pub show_faint_stars: bool,
    /// Demande de bascule vers un panneau (`Panel::id`) au prochain frame.
    pub pending_panel: Option<&'static str>,
    /// Étoile occultée à étiqueter sur la page Lune.
    pub labeled_star: Option<LabeledStar>,
    /// Bulle d'info au clic sur une étoile de champ (vues 2D).
    pub star_info: Option<StarInfoBubble>,
}

impl Observation {
    pub fn new() -> Self {
        Self {
            when: truncate_minute(Local::now()),
            north_down: false,
            playback: Playback::Stopped,
            step_amount: 1,
            step_unit: StepUnit::Days,
            next_step: None,
            waiting_for_image: false,
            viewpoint: Viewpoint::Earth,
            show_pole_axis: false,
            show_faint_stars: true,
            pending_panel: None,
            labeled_star: None,
            star_info: None,
        }
    }
}

pub fn truncate_minute(when: DateTime<Local>) -> DateTime<Local> {
    when.with_second(0)
        .and_then(|t| t.with_nanosecond(0))
        .unwrap_or(when)
}

pub fn truncate_second(when: DateTime<Local>) -> DateTime<Local> {
    when.with_nanosecond(0).unwrap_or(when)
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let Some(start) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return 30;
    };
    let Some(next) = NaiveDate::from_ymd_opt(next_year, next_month, 1) else {
        return 30;
    };
    (next - start).num_days().max(1) as u32
}

/// Reconstruit l'instant local. Un jour impossible (31 février) est ramené au dernier jour du mois.
pub fn with_civil(
    current: DateTime<Local>,
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
) -> DateTime<Local> {
    let month = month.clamp(1, 12);
    let hour = hour.min(23);
    let minute = minute.min(59);
    let day = day.clamp(1, days_in_month(year, month));
    let Some(date) = NaiveDate::from_ymd_opt(year, month, day) else {
        return current;
    };
    let Some(naive) = date.and_hms_opt(hour, minute, 0) else {
        return current;
    };
    match Local.from_local_datetime(&naive) {
        LocalResult::Single(dt) => dt,
        LocalResult::Ambiguous(earliest, _) => earliest,
        LocalResult::None => current,
    }
}

pub fn format_civil(when: DateTime<impl TimeZone>) -> String {
    format!(
        "{} {} {}, {:02} h {:02}",
        when.day(),
        MONTHS[when.month0() as usize],
        when.year(),
        when.hour(),
        when.minute()
    )
}

pub fn format_local(when: DateTime<Local>) -> String {
    format_civil(when)
}

pub fn format_utc(when: DateTime<Local>) -> String {
    format_civil(when.with_timezone(&Utc))
}

/// Comme `format_local`, avec les secondes (animation d'éclipse).
pub fn format_local_hms(when: DateTime<Local>) -> String {
    format_civil_hms(when)
}

pub fn format_utc_hms(when: DateTime<Local>) -> String {
    format_civil_hms(when.with_timezone(&Utc))
}

fn format_civil_hms(when: DateTime<impl TimeZone>) -> String {
    format!(
        "{} {} {}, {:02} h {:02} min {:02} s",
        when.day(),
        MONTHS[when.month0() as usize],
        when.year(),
        when.hour(),
        when.minute(),
        when.second()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_observed_planet_is_replaced_by_earth() {
        assert_eq!(Viewpoint::Mars.shown(Body::Mars), Body::Earth);
        assert_eq!(Viewpoint::Mars.shown(Body::Venus), Body::Venus);
        assert_eq!(Viewpoint::Earth.shown(Body::Mars), Body::Mars);
        assert_eq!(Viewpoint::Venus.shown(Body::Venus), Body::Earth);
        assert_eq!(Viewpoint::Neptune.shown(Body::Jupiter), Body::Jupiter);
    }
}
