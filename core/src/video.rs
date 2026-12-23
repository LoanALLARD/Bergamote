//! La compression des vidéos : taille et débits de la vidéo produite, selon le niveau choisi. Le
//! calcul est ici pour donner le même résultat sur les trois systèmes ; l'encodage revient à
//! chaque application (AVFoundation, Media Foundation, FFmpeg), toujours en H.264 et AAC dans un
//! fichier MP4, que tout sait lire.

/// Ce que l'application a lu dans la vidéo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    /// Dimensions de l'image à l'endroit, une fois la rotation appliquée.
    pub width: u32,
    pub height: u32,
    /// Images par seconde ; 0 si inconnu.
    pub frame_rate: f64,
    /// Durée en secondes ; 0 si inconnue.
    pub duration: f64,
    /// Taille du fichier en octets ; 0 si inconnue.
    pub size: u64,
    pub has_audio: bool,
}

/// Les niveaux de « Compresser », les mêmes que pour les images.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Light,
    Medium,
    Strong,
}

impl Level {
    /// D'après l'identifiant du choix (`light`, `medium`, `strong`).
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "light" => Some(Level::Light),
            "medium" => Some(Level::Medium),
            "strong" => Some(Level::Strong),
            _ => None,
        }
    }

    /// Plus grand côté en pixels, bits par pixel et par image, débit du son.
    fn settings(self) -> (u32, f64, u32) {
        match self {
            Level::Light => (1920, 0.100, 160_000),
            Level::Medium => (1280, 0.090, 128_000),
            Level::Strong => (854, 0.080, 96_000),
        }
    }
}

/// La vidéo à produire. Débits en bits par seconde ; `audio_bitrate` est nul sans piste sonore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub width: u32,
    pub height: u32,
    pub video_bitrate: u32,
    pub audio_bitrate: u32,
}

/// Débit au-dessous duquel même une petite image se dégrade.
const MINIMUM_VIDEO_BITRATE: f64 = 200_000.0;

/// On ne réencode que si le fichier doit perdre au moins un dixième de sa taille.
const WORTHWHILE: f64 = 0.9;

/// Taille et débits pour ce niveau, ou `None` s'il n'y a rien à gagner (vidéo déjà assez
/// compressée, ou vide). On n'agrandit jamais l'image.
pub fn plan(source: &Source, level: Level) -> Option<Plan> {
    if source.width == 0 || source.height == 0 {
        return None;
    }
    let (max_side, bits_per_pixel, audio_bitrate) = level.settings();
    let scale = (f64::from(max_side) / f64::from(source.width.max(source.height))).min(1.0);
    // Le H.264 veut des dimensions paires, au plus celles de l'original.
    let side = |value: u32| (((f64::from(value) * scale / 2.0).round() as u32) * 2).min(value & !1).max(2);
    let (width, height) = (side(source.width), side(source.height));

    let frame_rate = if source.frame_rate.is_finite() && source.frame_rate > 0.0 { source.frame_rate.clamp(1.0, 120.0) } else { 30.0 };
    // Au-delà de 30 images par seconde, elles se ressemblent davantage : il en faut moins pour chacune.
    let effective_rate = if frame_rate > 30.0 { 30.0 * (frame_rate / 30.0).sqrt() } else { frame_rate };
    let video_bitrate = (f64::from(width) * f64::from(height) * effective_rate * bits_per_pixel).max(MINIMUM_VIDEO_BITRATE).round() as u32;
    let audio_bitrate = if source.has_audio { audio_bitrate } else { 0 };

    if source.duration > 0.0 && source.size > 0 {
        let current = source.size as f64 * 8.0 / source.duration;
        if f64::from(video_bitrate + audio_bitrate) > current * WORTHWHILE {
            return None;
        }
    }
    Some(Plan { width, height, video_bitrate, audio_bitrate })
}

/// Le fichier produit vaut-il la peine d'être gardé ? Un encodeur ne tient pas toujours le débit
/// demandé : sans cette règle, une vidéo déjà compressée le serait encore un peu à chaque fois.
pub fn is_worthwhile(before: u64, after: u64) -> bool {
    after > 0 && after as f64 <= before as f64 * WORTHWHILE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une minute filmée au téléphone : 17 Mbit/s en 1080p, 45 en 4K.
    fn phone(width: u32, height: u32, frame_rate: f64, megabits: f64) -> Source {
        Source { width, height, frame_rate, duration: 60.0, size: (megabits * 1e6 / 8.0 * 60.0) as u64, has_audio: true }
    }

    #[test]
    fn levels_reduce_size_and_bitrate() {
        let source = phone(3840, 2160, 30.0, 45.0);
        assert_eq!(plan(&source, Level::Light), Some(Plan { width: 1920, height: 1080, video_bitrate: 6_220_800, audio_bitrate: 160_000 }));
        assert_eq!(plan(&source, Level::Medium), Some(Plan { width: 1280, height: 720, video_bitrate: 2_488_320, audio_bitrate: 128_000 }));
        assert_eq!(plan(&source, Level::Strong), Some(Plan { width: 854, height: 480, video_bitrate: 983_808, audio_bitrate: 96_000 }));
        for level in ["light", "medium", "strong"] {
            assert!(Level::from_id(level).is_some());
        }
        assert_eq!(Level::from_id("50%"), None);
    }

    #[test]
    fn portrait_videos_keep_their_shape_with_even_sides() {
        let portrait = plan(&phone(1080, 1920, 30.0, 17.0), Level::Strong).unwrap();
        assert_eq!((portrait.width, portrait.height), (480, 854));
        // Jamais agrandie, toujours paire.
        let small = plan(&phone(641, 361, 30.0, 17.0), Level::Light).unwrap();
        assert_eq!((small.width, small.height), (640, 360));
        let thin = plan(&phone(4000, 3, 30.0, 17.0), Level::Medium).unwrap();
        assert_eq!((thin.width, thin.height), (1280, 2));
    }

    #[test]
    fn fast_videos_get_more_but_not_twice_as_much() {
        let at = |rate| plan(&phone(1920, 1080, rate, 40.0), Level::Medium).unwrap().video_bitrate;
        assert!(at(60.0) > at(30.0) && f64::from(at(60.0)) < f64::from(at(30.0)) * 1.5);
        assert!(at(24.0) < at(30.0));
        // Cadence inconnue : 30 images par seconde.
        assert_eq!(at(0.0), at(30.0));
        assert_eq!(at(f64::NAN), at(30.0));
    }

    #[test]
    fn a_small_gain_is_not_kept() {
        assert!(is_worthwhile(1_000_000, 900_000));
        assert!(!is_worthwhile(1_000_000, 900_001));
        assert!(!is_worthwhile(1_000_000, 1_200_000));
        assert!(!is_worthwhile(1_000_000, 0), "fichier vide");
    }

    #[test]
    fn nothing_to_gain_means_no_file() {
        // Déjà légère : 2 Mbit/s en 1080p.
        let light = phone(1920, 1080, 30.0, 2.0);
        assert_eq!(plan(&light, Level::Light), None);
        assert_eq!(plan(&light, Level::Medium), None);
        assert!(plan(&light, Level::Strong).is_some());
        assert_eq!(plan(&Source { width: 0, ..light }, Level::Strong), None);
        // Durée ou taille inconnue : on essaie, l'application comparera les fichiers.
        assert!(plan(&Source { duration: 0.0, ..light }, Level::Medium).is_some());
        let silent = plan(&Source { has_audio: false, ..phone(1920, 1080, 30.0, 17.0) }, Level::Medium).unwrap();
        assert_eq!(silent.audio_bitrate, 0);
    }
}
