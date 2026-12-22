//! Géométrie du camembert : la part 0 est centrée en haut, puis sens horaire.

use std::f64::consts::PI;

/// Part sous le point `(x, y)`, exprimé par rapport au centre avec l'axe y vers le haut ;
/// `None` dans le trou central ou hors du disque.
pub fn slice_at(x: f64, y: f64, count: usize, inner_radius: f64, outer_radius: f64) -> Option<usize> {
    let distance = x.hypot(y);
    if count == 0 || distance < inner_radius || distance > outer_radius {
        return None;
    }
    let mut angle = x.atan2(y); // 0 en haut, positif vers la droite
    if angle < 0.0 {
        angle += 2.0 * PI;
    }
    let width = 2.0 * PI / count as f64;
    Some(((angle + width / 2.0) / width) as usize % count)
}

/// Angle du milieu de la part, en radians depuis le haut, sens horaire.
pub fn center_angle(index: usize, count: usize) -> f64 {
    index as f64 * 2.0 * PI / count.max(1) as f64
}

/// Largeur minimale d'une option du sous-anneau : un douzième de tour.
pub const MINIMUM_OPTION_WIDTH: f64 = PI / 6.0;

/// Largeur angulaire d'une option. Le sous-anneau couvre au moins la part qui l'ouvre : en
/// sortant de la part vers l'extérieur, on tombe toujours sur une option.
pub fn option_width(count: usize, options: usize) -> f64 {
    let options = options.max(1) as f64;
    let slice = 2.0 * PI / count.max(1) as f64;
    (slice / options).max(MINIMUM_OPTION_WIDTH).min(2.0 * PI / options)
}

/// Angle du milieu d'une option : les options sont réparties de part et d'autre du milieu de
/// leur part, dans le sens horaire.
pub fn option_center_angle(parent: usize, count: usize, option: usize, options: usize) -> f64 {
    center_angle(parent, count) + (option as f64 - (options.max(1) as f64 - 1.0) / 2.0) * option_width(count, options)
}

/// Ce que vise le curseur : une part, et éventuellement une de ses options.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hit {
    pub slice: Option<usize>,
    pub option: Option<usize>,
}

/// Part et option sous le point `(x, y)` (repère centré, y vers le haut). `expanded` est la part
/// dont le sous-anneau est ouvert, avec son nombre d'options : entre `outer_radius` et
/// `sub_outer_radius`, le curseur vise l'une d'elles, ou rien s'il sort de leur arc.
pub fn hit(x: f64, y: f64, count: usize, inner_radius: f64, outer_radius: f64, sub_outer_radius: f64, expanded: Option<(usize, usize)>) -> Hit {
    let distance = x.hypot(y);
    if distance <= outer_radius {
        return Hit { slice: slice_at(x, y, count, inner_radius, outer_radius), option: None };
    }
    let Some((parent, options)) = expanded else { return Hit::default() };
    if distance > sub_outer_radius || options == 0 || parent >= count {
        return Hit::default();
    }
    // Écart au milieu de la part, ramené entre -π et π.
    let mut offset = x.atan2(y) - center_angle(parent, count);
    offset -= (offset / (2.0 * PI)).round() * 2.0 * PI;
    let position = offset / option_width(count, options) + options as f64 / 2.0;
    if position < 0.0 || position > options as f64 {
        return Hit::default();
    }
    Hit { slice: Some(parent), option: Some((position as usize).min(options - 1)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_geometry() {
        let hit = |x: f64, y: f64| slice_at(x, y, 4, 50.0, 150.0);
        assert_eq!(hit(0.0, 100.0), Some(0)); // en haut
        assert_eq!(hit(100.0, 0.0), Some(1)); // à droite
        assert_eq!(hit(0.0, -100.0), Some(2)); // en bas
        assert_eq!(hit(-100.0, 0.0), Some(3)); // à gauche
        assert_eq!(hit(10.0, 10.0), None); // trou central
        assert_eq!(hit(200.0, 0.0), None); // hors du disque
        assert_eq!(slice_at(-1.0, 100.0, 8, 50.0, 150.0), Some(0));
    }

    #[test]
    fn center_angles_round_trip() {
        for count in 1..=8 {
            for index in 0..count {
                let angle = center_angle(index, count);
                let (x, y) = (angle.sin() * 100.0, angle.cos() * 100.0);
                assert_eq!(slice_at(x, y, count, 50.0, 150.0), Some(index));
            }
        }
    }

    #[test]
    fn options_cover_their_slice() {
        // Huit parts : chaque option garde sa largeur minimale.
        assert!((option_width(8, 5) - MINIMUM_OPTION_WIDTH).abs() < 1e-9);
        // Deux parts de 180° : les options s'élargissent pour couvrir toute la part.
        assert!((option_width(2, 3) - PI / 3.0).abs() < 1e-9);
        // Jamais plus d'un tour en tout.
        assert!((option_width(1, 3) * 3.0 - 2.0 * PI).abs() < 1e-9);
        assert!((option_width(8, 20) * 20.0 - 2.0 * PI).abs() < 1e-9);
    }

    #[test]
    fn hit_finds_slices_and_options() {
        let at = |angle: f64, radius: f64, expanded| hit(angle.sin() * radius, angle.cos() * radius, 4, 50.0, 150.0, 210.0, expanded);
        // Dans l'anneau : la part, sans option, que le sous-anneau soit ouvert ou non.
        assert_eq!(at(0.0, 100.0, None), Hit { slice: Some(0), option: None });
        assert_eq!(at(PI / 2.0, 100.0, Some((0, 3))), Hit { slice: Some(1), option: None });
        // Au-delà de l'anneau, rien sans sous-anneau ouvert.
        assert_eq!(at(0.0, 180.0, None), Hit::default());
        // Trois options sur la part du haut (90°, donc 30° chacune) : -30°, 0°, +30°.
        let top = Some((0, 3));
        assert_eq!(at(0.0, 180.0, top), Hit { slice: Some(0), option: Some(1) });
        assert_eq!(at(-0.5, 180.0, top), Hit { slice: Some(0), option: Some(0) });
        assert_eq!(at(0.5, 180.0, top), Hit { slice: Some(0), option: Some(2) });
        // Hors de l'arc des options, ou au-delà du sous-anneau : rien.
        assert_eq!(at(1.0, 180.0, top), Hit::default());
        assert_eq!(at(0.0, 220.0, top), Hit::default());
        // La part de gauche (270°) : son arc passe par le raccord entre -π et π.
        let left = Some((3, 3));
        assert_eq!(at(-PI / 2.0, 180.0, left), Hit { slice: Some(3), option: Some(1) });
        assert_eq!(at(-PI / 2.0 - 0.5, 180.0, left), Hit { slice: Some(3), option: Some(0) });
        // Le milieu de chaque option retombe sur elle.
        for count in 1..=8 {
            for parent in 0..count {
                for options in 1..=6 {
                    for option in 0..options {
                        let angle = option_center_angle(parent, count, option, options);
                        let found = hit(angle.sin() * 180.0, angle.cos() * 180.0, count, 50.0, 150.0, 210.0, Some((parent, options)));
                        assert_eq!(found, Hit { slice: Some(parent), option: Some(option) }, "{count} {parent} {options} {option}");
                    }
                }
            }
        }
    }
}
