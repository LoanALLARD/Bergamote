//! L'écran « Redimensionner » : un cadre que l'on tire sur l'image pour la recadrer, et une
//! taille finale saisie en pixels. Tout le calcul est ici pour donner le même résultat, au pixel
//! près, sur les trois systèmes ; chaque application ne fait que dessiner et transmettre la souris.
//!
//! Les dimensions sont celles de l'image à l'endroit (orientation appliquée). Le cadre est exprimé
//! en fractions de l'image (0 à 1, origine en haut à gauche) : il ne dépend ni de la taille de
//! l'aperçu ni de celle de l'image, et s'applique tel quel à plusieurs images.

/// Proportions proposées pour le cadre, grand côté d'abord. Elles suivent le sens de l'image :
/// « 16:9 » donne 9:16 sur une photo en hauteur.
pub const RATIOS: [[u32; 2]; 4] = [[1, 1], [4, 3], [3, 2], [16, 9]];

/// Plus petit côté que l'on peut donner au cadre en le tirant, en pixels de l'image.
pub const MINIMUM_SIDE: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Frame {
    /// L'image entière.
    pub const FULL: Frame = Frame { x: 0.0, y: 0.0, width: 1.0, height: 1.0 };
}

/// Ce que l'on attrape dans le cadre : l'intérieur (déplacer), un coin ou un bord.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Move,
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

impl Handle {
    const ALL: [Handle; 9] = [
        Handle::Move,
        Handle::TopLeft,
        Handle::Top,
        Handle::TopRight,
        Handle::Right,
        Handle::BottomRight,
        Handle::Bottom,
        Handle::BottomLeft,
        Handle::Left,
    ];

    /// 0 déplacer, puis 1 à 8 dans le sens horaire depuis le coin en haut à gauche.
    pub fn code(self) -> i32 {
        Self::ALL.iter().position(|handle| *handle == self).unwrap_or(0) as i32
    }

    pub fn from_code(code: i32) -> Option<Self> {
        usize::try_from(code).ok().and_then(|index| Self::ALL.get(index).copied())
    }

    /// Bord déplacé sur chaque axe : -1 gauche ou haut, 1 droite ou bas, 0 aucun.
    fn edges(self) -> (i32, i32) {
        match self {
            Handle::Move => (0, 0),
            Handle::TopLeft => (-1, -1),
            Handle::Top => (0, -1),
            Handle::TopRight => (1, -1),
            Handle::Right => (1, 0),
            Handle::BottomRight => (1, 1),
            Handle::Bottom => (0, 1),
            Handle::BottomLeft => (-1, 1),
            Handle::Left => (-1, 0),
        }
    }

    fn from_edges(horizontal: i32, vertical: i32) -> Self {
        Self::ALL.into_iter().find(|handle| handle.edges() == (horizontal, vertical)).unwrap_or(Handle::Move)
    }
}

/// Le côté que l'utilisateur a saisi ; l'autre suit les proportions du cadre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Width,
    Height,
}

/// Les réglages de l'écran, appliqués à chaque image déposée.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edit {
    pub frame: Frame,
    /// Proportions imposées au cadre, ou `None` pour un cadre libre.
    pub ratio: Option<(u32, u32)>,
    pub side: Side,
    /// Taille saisie pour `side`, en pixels ; 0 : la taille du cadre.
    pub value: u32,
}

impl Edit {
    /// Rien n'est changé : l'image entière, à sa taille.
    pub const NONE: Edit = Edit { frame: Frame::FULL, ratio: None, side: Side::Width, value: 0 };
}

/// Ce qu'il faut faire d'une image : garder la zone `(x, y, crop_width, crop_height)`, puis la
/// ramener à `width` × `height`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub x: u32,
    pub y: u32,
    pub crop_width: u32,
    pub crop_height: u32,
    pub width: u32,
    pub height: u32,
}

impl Plan {
    /// Faux quand l'image sortirait telle quelle : il n'y a alors pas de fichier à créer.
    pub fn changes(&self, width: u32, height: u32) -> bool {
        (self.crop_width, self.crop_height) != (width, height) || (self.width, self.height) != (self.crop_width, self.crop_height)
    }

    /// Ajouté au nom du fichier produit : « photo (1920x1080).jpg ».
    pub fn suffix(&self) -> String {
        format!(" ({}x{})", self.width, self.height)
    }
}

/// Zone gardée dans une image et taille finale, ou `None` pour une image vide. Avec des
/// proportions imposées, la zone les respecte dans chaque image, même si elle n'a pas la forme de
/// celle de l'aperçu. On n'agrandit jamais : la taille saisie est ramenée à celle de la zone.
pub fn plan(width: u32, height: u32, edit: &Edit) -> Option<Plan> {
    if width == 0 || height == 0 {
        return None;
    }
    let (x, y, crop_width, crop_height) = match edit.ratio {
        Some(ratio) => fitted(width, height, edit.frame, ratio),
        None => pixels(width, height, edit.frame),
    };
    let (width, height) = output_size(crop_width, crop_height, edit.side, edit.value);
    Some(Plan { x, y, crop_width, crop_height, width, height })
}

/// Taille finale d'une zone : `value` pixels sur `side` (0 : la taille de la zone), l'autre côté
/// en proportion, sans jamais dépasser la zone.
pub fn output_size(crop_width: u32, crop_height: u32, side: Side, value: u32) -> (u32, u32) {
    if value == 0 || crop_width == 0 || crop_height == 0 {
        return (crop_width, crop_height);
    }
    let other = |value: u32, along: u32, across: u32| ((f64::from(across) * f64::from(value) / f64::from(along)).round() as u32).clamp(1, across);
    match side {
        Side::Width => {
            let width = value.min(crop_width);
            (width, other(width, crop_width, crop_height))
        }
        Side::Height => {
            let height = value.min(crop_height);
            (other(height, crop_height, crop_width), height)
        }
    }
}

/// Le plus grand cadre centré aux proportions données (l'image entière si elle les a déjà).
pub fn ratio_frame(width: u32, height: u32, ratio: (u32, u32)) -> Frame {
    match crop(width, height, ratio.0, ratio.1) {
        Some(area) => fractions(width, height, area),
        None => Frame::FULL,
    }
}

/// Ce qui se trouve sous le pointeur `(x, y)`, en fractions de l'image : une poignée, l'intérieur
/// du cadre, ou rien. `tolerance_x` et `tolerance_y` : distance à laquelle un bord s'attrape.
pub fn handle_at(frame: Frame, x: f64, y: f64, tolerance_x: f64, tolerance_y: f64) -> Option<Handle> {
    let (right, bottom) = (frame.x + frame.width, frame.y + frame.height);
    let outside = |value: f64, low: f64, high: f64, tolerance: f64| !(value >= low - tolerance && value <= high + tolerance);
    if outside(x, frame.x, right, tolerance_x) || outside(y, frame.y, bottom, tolerance_y) {
        return None;
    }
    // Petit cadre : les deux bords sont à portée, on prend le plus proche.
    let edge = |value: f64, low: f64, high: f64, tolerance: f64| {
        let (to_low, to_high) = ((value - low).abs(), (value - high).abs());
        if to_low <= tolerance && to_low <= to_high {
            -1
        } else if to_high <= tolerance {
            1
        } else {
            0
        }
    };
    Some(Handle::from_edges(edge(x, frame.x, right, tolerance_x), edge(y, frame.y, bottom, tolerance_y)))
}

/// Le cadre après avoir tiré `handle` de `(dx, dy)` (en fractions de l'image) depuis `start`, le
/// cadre au début du geste. Il reste dans l'image, ne descend pas sous `MINIMUM_SIDE` et, avec
/// des proportions imposées, les garde : un coin se tire depuis le coin opposé, un bord depuis le
/// bord opposé en restant centré sur l'autre axe.
pub fn drag(width: u32, height: u32, start: Frame, handle: Handle, dx: f64, dy: f64, ratio: Option<(u32, u32)>) -> Frame {
    if width == 0 || height == 0 {
        return start;
    }
    let (x, y, kept_width, kept_height) = pixels(width, height, start);
    let (image_width, image_height) = (i64::from(width), i64::from(height));
    let (left, top, w, h) = (i64::from(x), i64::from(y), i64::from(kept_width), i64::from(kept_height));
    let (right, bottom) = (left + w, top + h);
    let dx = (dx * f64::from(width)).round() as i64;
    let dy = (dy * f64::from(height)).round() as i64;
    let (minimum_width, minimum_height) = (i64::from(MINIMUM_SIDE).min(w), i64::from(MINIMUM_SIDE).min(h));
    let (horizontal, vertical) = handle.edges();

    let area = match (handle, ratio) {
        (Handle::Move, _) => ((left + dx).clamp(0, image_width - w), (top + dy).clamp(0, image_height - h), w, h),
        (_, None) => {
            let (mut l, mut t, mut r, mut b) = (left, top, right, bottom);
            match horizontal {
                -1 => l = (left + dx).clamp(0, right - minimum_width),
                1 => r = (right + dx).clamp(left + minimum_width, image_width),
                _ => {}
            }
            match vertical {
                -1 => t = (top + dy).clamp(0, bottom - minimum_height),
                1 => b = (bottom + dy).clamp(top + minimum_height, image_height),
                _ => {}
            }
            (l, t, r - l, b - t)
        }
        (_, Some(ratio)) => {
            let ratio = oriented(width, height, ratio);
            let (center_x, center_y) = ((left + right) as f64 / 2.0, (top + bottom) as f64 / 2.0);
            // Place disponible depuis le point fixe, et taille demandée par le pointeur.
            let room = |edge: i32, low: i64, high: i64, center: f64, limit: i64| match edge {
                -1 => high as f64,
                1 => (limit - low) as f64,
                _ => 2.0 * center.min(limit as f64 - center),
            };
            let (room_width, room_height) = (room(horizontal, left, right, center_x, image_width), room(vertical, top, bottom, center_y, image_height));
            let wanted_width = (w + i64::from(horizontal) * dx) as f64;
            let wanted_height = (h + i64::from(vertical) * dy) as f64;
            // Un coin suit le plus grand des deux mouvements du pointeur.
            let wanted = match (horizontal, vertical) {
                (0, _) => wanted_height * ratio,
                (_, 0) => wanted_width,
                _ if (dx.abs() as f64) >= dy.abs() as f64 * ratio => wanted_width,
                _ => wanted_height * ratio,
            };
            let floor = (minimum_width as f64).max(minimum_height as f64 * ratio);
            let limit = room_width.min(room_height * ratio);
            let (new_width, new_height) = snapped(wanted.max(floor).min(limit), ratio, room_width.floor() as u32, room_height.floor() as u32);
            let (new_width, new_height) = (i64::from(new_width), i64::from(new_height));
            let place = |edge: i32, low: i64, high: i64, center: f64, size: i64, limit: i64| match edge {
                -1 => high - size,
                1 => low,
                _ => ((center - size as f64 / 2.0).round() as i64).clamp(0, (limit - size).max(0)),
            };
            (
                place(horizontal, left, right, center_x, new_width, image_width),
                place(vertical, top, bottom, center_y, new_height, image_height),
                new_width,
                new_height,
            )
        }
    };
    fractions(width, height, (area.0.max(0) as u32, area.1.max(0) as u32, area.2.max(1) as u32, area.3.max(1) as u32))
}

/// Zone conservée par un recadrage centré : `(x, y, largeur, hauteur)`, ou `None` si l'image a
/// déjà ces proportions. Les proportions suivent le sens de l'image : « 16:9 » donne 9:16 pour
/// une photo en hauteur.
pub fn crop(width: u32, height: u32, ratio_width: u32, ratio_height: u32) -> Option<(u32, u32, u32, u32)> {
    if width == 0 || height == 0 || ratio_width == 0 || ratio_height == 0 {
        return None;
    }
    let (long, short) = (u64::from(ratio_width.max(ratio_height)), u64::from(ratio_width.min(ratio_height)));
    let (across, down) = if width >= height { (long, short) } else { (short, long) };
    let (width, height) = (u64::from(width), u64::from(height));
    // Division arrondie au plus proche.
    let scaled = |value: u64, numerator: u64, denominator: u64| ((value * numerator + denominator / 2) / denominator).max(1);
    let (kept_width, kept_height) = if width * down > height * across {
        (scaled(height, across, down).min(width), height)
    } else {
        (width, scaled(width, down, across).min(height))
    };
    if kept_width == width && kept_height == height {
        return None;
    }
    Some((((width - kept_width) / 2) as u32, ((height - kept_height) / 2) as u32, kept_width as u32, kept_height as u32))
}

/// Le cadre en pixels d'une image : `(x, y, largeur, hauteur)`, toujours dans l'image.
pub fn pixels(width: u32, height: u32, frame: Frame) -> (u32, u32, u32, u32) {
    let side = |size: f64, limit: u32| ((size * f64::from(limit)).round() as u32).clamp(1, limit.max(1));
    let (kept_width, kept_height) = (side(frame.width, width), side(frame.height, height));
    let origin = |position: f64, limit: u32, kept: u32| ((position * f64::from(limit)).round() as u32).min(limit.saturating_sub(kept));
    (origin(frame.x, width, kept_width), origin(frame.y, height, kept_height), kept_width, kept_height)
}

fn fractions(width: u32, height: u32, (x, y, kept_width, kept_height): (u32, u32, u32, u32)) -> Frame {
    let (width, height) = (f64::from(width), f64::from(height));
    Frame { x: f64::from(x) / width, y: f64::from(y) / height, width: f64::from(kept_width) / width, height: f64::from(kept_height) / height }
}

/// Largeur divisée par hauteur, dans le sens de l'image.
fn oriented(width: u32, height: u32, ratio: (u32, u32)) -> f64 {
    let (long, short) = (f64::from(ratio.0.max(ratio.1).max(1)), f64::from(ratio.0.min(ratio.1).max(1)));
    if width >= height {
        long / short
    } else {
        short / long
    }
}

/// Largeur et hauteur entières aux proportions `ratio`, dans la place disponible.
fn snapped(width: f64, ratio: f64, room_width: u32, room_height: u32) -> (u32, u32) {
    let (room_width, room_height) = (room_width.max(1), room_height.max(1));
    let mut width = (width.round() as u32).clamp(1, room_width);
    let mut height = ((f64::from(width) / ratio).round() as u32).max(1);
    if height > room_height {
        height = room_height;
        width = ((f64::from(height) * ratio).round() as u32).clamp(1, room_width);
    }
    (width, height)
}

/// Le cadre en pixels d'une image, ramené aux proportions imposées : il couvre le cadre demandé,
/// sans sortir de l'image. Pour l'image de l'aperçu, le cadre a déjà ces proportions et ne bouge
/// pas ; pour une image d'une autre forme, il est élargi autour du même centre.
fn fitted(width: u32, height: u32, frame: Frame, ratio: (u32, u32)) -> (u32, u32, u32, u32) {
    let (x, y, kept_width, kept_height) = pixels(width, height, frame);
    let ratio = oriented(width, height, ratio);
    let (w, h) = (f64::from(kept_width), f64::from(kept_height));
    // Déjà aux proportions, à l'arrondi d'un pixel près.
    if ((h * ratio).round() - w).abs() <= 1.0 || ((w / ratio).round() - h).abs() <= 1.0 {
        return (x, y, kept_width, kept_height);
    }
    let covering = w.max(h * ratio);
    let scale = (f64::from(width) / covering).min(f64::from(height) * ratio / covering).min(1.0);
    let (new_width, new_height) = snapped(covering * scale, ratio, width, height);
    let place = |origin: u32, kept: u32, size: u32, limit: u32| {
        let center = f64::from(origin) + f64::from(kept) / 2.0;
        ((center - f64::from(size) / 2.0).round().max(0.0) as u32).min(limit - size)
    };
    (place(x, kept_width, new_width, width), place(y, kept_height, new_height, height), new_width, new_height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32, area: (u32, u32, u32, u32)) -> Frame {
        fractions(width, height, area)
    }

    #[test]
    fn cropping_is_centred_and_follows_the_orientation() {
        assert_eq!(crop(4000, 3000, 1, 1), Some((500, 0, 3000, 3000)));
        assert_eq!(crop(4000, 3000, 16, 9), Some((0, 375, 4000, 2250)));
        // Une photo en hauteur garde son sens.
        assert_eq!(crop(3000, 4000, 16, 9), Some((375, 0, 2250, 4000)));
        assert_eq!(crop(3000, 4000, 9, 16), Some((375, 0, 2250, 4000)));
        // Trop large pour du 4:3 : on rogne les côtés.
        assert_eq!(crop(1920, 1080, 4, 3), Some((240, 0, 1440, 1080)));
        assert_eq!(crop(1000, 1000, 3, 2), Some((0, 166, 1000, 667)));
        // Déjà aux bonnes proportions.
        assert_eq!(crop(4000, 3000, 4, 3), None);
        assert_eq!(crop(1000, 1000, 1, 1), None);
        assert_eq!(crop(0, 10, 1, 1), None);
    }

    #[test]
    fn the_frame_maps_to_pixels_inside_the_image() {
        assert_eq!(pixels(4000, 3000, Frame::FULL), (0, 0, 4000, 3000));
        assert_eq!(pixels(4000, 3000, Frame { x: 0.125, y: 0.0, width: 0.75, height: 1.0 }), (500, 0, 3000, 3000));
        // Un cadre qui déborde est ramené dans l'image ; il garde au moins un pixel.
        assert_eq!(pixels(100, 100, Frame { x: 0.9, y: -0.5, width: 0.5, height: 0.0 }), (50, 0, 50, 1));
        assert_eq!(pixels(100, 100, Frame { x: f64::NAN, y: 0.0, width: f64::NAN, height: 2.0 }), (0, 0, 1, 100));
        assert_eq!(ratio_frame(4000, 3000, (1, 1)), Frame { x: 0.125, y: 0.0, width: 0.75, height: 1.0 });
        assert_eq!(ratio_frame(4000, 3000, (4, 3)), Frame::FULL);
    }

    #[test]
    fn the_size_follows_the_frame_and_never_enlarges() {
        assert_eq!(output_size(4000, 3000, Side::Width, 1920), (1920, 1440));
        assert_eq!(output_size(4000, 3000, Side::Height, 1080), (1440, 1080));
        assert_eq!(output_size(4000, 3000, Side::Width, 0), (4000, 3000));
        // Plus grand que le cadre : la taille du cadre.
        assert_eq!(output_size(800, 600, Side::Width, 1920), (800, 600));
        assert_eq!(output_size(800, 600, Side::Height, 601), (800, 600));
        assert_eq!(output_size(1001, 3, Side::Width, 100), (100, 1));
    }

    #[test]
    fn plans_crop_then_resize() {
        let whole = plan(4000, 3000, &Edit::NONE).unwrap();
        assert_eq!(whole, Plan { x: 0, y: 0, crop_width: 4000, crop_height: 3000, width: 4000, height: 3000 });
        assert!(!whole.changes(4000, 3000));
        assert_eq!(plan(0, 3000, &Edit::NONE), None);

        let resized = plan(4000, 3000, &Edit { value: 1920, ..Edit::NONE }).unwrap();
        assert_eq!((resized.width, resized.height), (1920, 1440));
        assert!(resized.changes(4000, 3000));
        assert_eq!(resized.suffix(), " (1920x1440)");
        // Une image déjà plus petite que la taille demandée ne change pas.
        assert!(!plan(800, 600, &Edit { value: 1920, ..Edit::NONE }).unwrap().changes(800, 600));

        let square = Edit { frame: ratio_frame(4000, 3000, (1, 1)), ratio: Some((1, 1)), side: Side::Height, value: 1000 };
        assert_eq!(plan(4000, 3000, &square).unwrap(), Plan { x: 500, y: 0, crop_width: 3000, crop_height: 3000, width: 1000, height: 1000 });
        // Les mêmes réglages sur une photo en hauteur : toujours un carré, le plus grand possible.
        assert_eq!(plan(3000, 4000, &square).unwrap(), Plan { x: 0, y: 500, crop_width: 3000, crop_height: 3000, width: 1000, height: 1000 });
        // Et « 16:9 » y devient 9:16.
        let wide = Edit { frame: ratio_frame(4000, 3000, (16, 9)), ratio: Some((16, 9)), ..Edit::NONE };
        assert_eq!(plan(4000, 3000, &wide).unwrap().suffix(), " (4000x2250)");
        assert_eq!(plan(3000, 4000, &wide).unwrap(), Plan { x: 375, y: 0, crop_width: 2250, crop_height: 4000, width: 2250, height: 4000 });
        // Cadre libre : les mêmes fractions de chaque image.
        let left_half = Edit { frame: Frame { x: 0.0, y: 0.0, width: 0.5, height: 1.0 }, ..Edit::NONE };
        assert_eq!(plan(3000, 4000, &left_half).unwrap().suffix(), " (1500x4000)");
    }

    #[test]
    fn handles_are_found_under_the_pointer() {
        let area = Frame { x: 0.2, y: 0.2, width: 0.6, height: 0.4 };
        let at = |x, y| handle_at(area, x, y, 0.03, 0.03);
        assert_eq!(at(0.5, 0.4), Some(Handle::Move));
        assert_eq!(at(0.21, 0.19), Some(Handle::TopLeft));
        assert_eq!(at(0.5, 0.22), Some(Handle::Top));
        assert_eq!(at(0.82, 0.2), Some(Handle::TopRight));
        assert_eq!(at(0.79, 0.4), Some(Handle::Right));
        assert_eq!(at(0.8, 0.6), Some(Handle::BottomRight));
        assert_eq!(at(0.5, 0.62), Some(Handle::Bottom));
        assert_eq!(at(0.2, 0.61), Some(Handle::BottomLeft));
        assert_eq!(at(0.18, 0.4), Some(Handle::Left));
        assert_eq!(at(0.1, 0.4), None);
        assert_eq!(at(0.5, 0.7), None);
        // Cadre minuscule : le bord le plus proche l'emporte.
        let tiny = Frame { x: 0.5, y: 0.5, width: 0.02, height: 0.02 };
        assert_eq!(handle_at(tiny, 0.519, 0.501, 0.03, 0.03), Some(Handle::TopRight));
        for handle in Handle::ALL {
            assert_eq!(Handle::from_code(handle.code()), Some(handle));
        }
        assert_eq!(Handle::from_code(9), None);
        assert_eq!(Handle::from_code(-1), None);
    }

    #[test]
    fn dragging_a_free_frame() {
        let start = frame(1000, 800, (100, 100, 600, 400));
        let moved = |handle, dx, dy| pixels(1000, 800, drag(1000, 800, start, handle, dx, dy, None));
        assert_eq!(moved(Handle::Move, 0.1, -0.05), (200, 60, 600, 400));
        // Le cadre ne sort pas de l'image.
        assert_eq!(moved(Handle::Move, 2.0, -2.0), (400, 0, 600, 400));
        assert_eq!(moved(Handle::BottomRight, 0.1, 0.1), (100, 100, 700, 480));
        assert_eq!(moved(Handle::BottomRight, 1.0, 1.0), (100, 100, 900, 700));
        assert_eq!(moved(Handle::TopLeft, -0.05, 0.05), (50, 140, 650, 360));
        assert_eq!(moved(Handle::Left, 0.2, 0.3), (300, 100, 400, 400));
        assert_eq!(moved(Handle::Top, 0.2, -1.0), (100, 0, 600, 500));
        // Un bord ne traverse pas le bord opposé : il s'arrête à la taille minimale.
        assert_eq!(moved(Handle::Right, -1.0, 0.0), (100, 100, 16, 400));
        assert_eq!(moved(Handle::Top, 0.0, 1.0), (100, 484, 600, 16));
        // Image minuscule : pas de taille minimale impossible.
        let small = drag(8, 8, Frame::FULL, Handle::Right, -1.0, 0.0, None);
        assert_eq!(pixels(8, 8, small), (0, 0, 8, 8));
        assert_eq!(drag(0, 8, Frame::FULL, Handle::Right, -1.0, 0.0, None), Frame::FULL);
    }

    #[test]
    fn dragging_a_frame_with_fixed_proportions() {
        // Carré de 400 dans une image 1000 × 800.
        let start = frame(1000, 800, (100, 100, 400, 400));
        let moved = |handle, dx, dy| pixels(1000, 800, drag(1000, 800, start, handle, dx, dy, Some((1, 1))));
        // Un coin : le coin opposé ne bouge pas, le plus grand des deux mouvements l'emporte.
        assert_eq!(moved(Handle::BottomRight, -0.1, 0.0), (100, 100, 300, 300));
        assert_eq!(moved(Handle::BottomRight, 0.1, 0.0), (100, 100, 500, 500));
        assert_eq!(moved(Handle::BottomRight, 0.0, 0.25), (100, 100, 600, 600));
        assert_eq!(moved(Handle::TopLeft, 0.05, 0.05), (150, 150, 350, 350));
        // Limité par le bord de l'image le plus proche.
        assert_eq!(moved(Handle::BottomRight, 1.0, 1.0), (100, 100, 700, 700));
        assert_eq!(moved(Handle::TopLeft, -1.0, -1.0), (0, 0, 500, 500));
        // Un bord : l'autre axe grandit autour de son milieu.
        assert_eq!(moved(Handle::Right, 0.1, 0.0), (100, 50, 500, 500));
        assert_eq!(moved(Handle::Bottom, 0.0, -0.125), (150, 100, 300, 300));
        assert_eq!(moved(Handle::Right, 1.0, 0.0), (100, 0, 600, 600));
        assert_eq!(moved(Handle::Left, 1.0, 0.0), (484, 292, 16, 16));
        assert_eq!(moved(Handle::Move, 1.0, 1.0), (600, 400, 400, 400));

        // 16:9 dans une photo en hauteur : le cadre est en 9:16.
        let tall = ratio_frame(900, 1600, (16, 9));
        assert_eq!(tall, Frame::FULL);
        let smaller = drag(900, 1600, tall, Handle::BottomRight, -0.5, 0.0, Some((16, 9)));
        assert_eq!(pixels(900, 1600, smaller), (0, 0, 450, 800));
    }
}
