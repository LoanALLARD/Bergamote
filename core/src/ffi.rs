//! Interface C du cœur, décrite dans `include/bergamote_core.h`.
//!
//! Conventions : les chaînes sont en UTF-8 ; une chaîne renvoyée par le cœur se libère avec
//! `bgm_string_free`, un tampon d'octets avec `bgm_bytes_free`. Les structures riches (catalogue)
//! passent en JSON pour garder une interface petite et stable.
//!
//! # Safety
//!
//! Contrat commun à toutes les fonctions `unsafe` de ce module : chaque pointeur reçu est soit
//! NULL (traité comme une absence de valeur), soit valide pour la durée de l'appel ; les chaînes
//! sont terminées par un zéro ; un détecteur ou un tampon n'est libéré qu'une fois, par la
//! fonction `*_free` correspondante, et n'est plus utilisé ensuite.
#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, CStr, CString};
use std::path::Path;
use std::ptr;

use serde::Deserialize;

use crate::catalog::{self, Input, Platform};
use crate::detector::{Decision, Detector, Sample, WheelKind};
use crate::i18n::{self, Language};
use crate::{geometry, naming, sizing, sound, summary, update, video};

fn to_c(text: String) -> *mut c_char {
    CString::new(text).map_or(ptr::null_mut(), CString::into_raw)
}

unsafe fn from_c<'a>(text: *const c_char) -> Option<&'a str> {
    if text.is_null() {
        None
    } else {
        CStr::from_ptr(text).to_str().ok()
    }
}

fn kind_from(value: u8) -> Option<WheelKind> {
    match value {
        1 => Some(WheelKind::Conversion),
        2 => Some(WheelKind::Tools),
        _ => None,
    }
}

fn kind_code(kind: Option<WheelKind>) -> u8 {
    match kind {
        None => 0,
        Some(WheelKind::Conversion) => 1,
        Some(WheelKind::Tools) => 2,
    }
}

#[no_mangle]
pub extern "C" fn bgm_core_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

#[no_mangle]
pub unsafe extern "C" fn bgm_string_free(text: *mut c_char) {
    if !text.is_null() {
        drop(CString::from_raw(text));
    }
}

// MARK: Langue

fn language_code(language: Language) -> *const c_char {
    match language {
        Language::French => c"fr".as_ptr(),
        Language::English => c"en".as_ptr(),
    }
}

/// Change la langue courante (`fr`, `en`, ou un code régional comme `fr-CA`). Renvoie faux, sans
/// rien changer, pour une langue que le cœur ne propose pas.
#[no_mangle]
pub unsafe extern "C" fn bgm_set_language(code: *const c_char) -> bool {
    match from_c(code).and_then(Language::from_code) {
        Some(language) => {
            i18n::set_current(language);
            true
        }
        None => false,
    }
}

/// Code de la langue courante : `fr` ou `en`. Chaîne statique, à ne pas libérer.
#[no_mangle]
pub extern "C" fn bgm_language() -> *const c_char {
    language_code(i18n::current())
}

/// Langue à utiliser d'après le réglage (`system`, `fr`, `en`) et la langue du système
/// (`fr-FR`, `en_US.UTF-8`…). Chaîne statique, à ne pas libérer.
#[no_mangle]
pub unsafe extern "C" fn bgm_resolve_language(preference: *const c_char, system_locale: *const c_char) -> *const c_char {
    language_code(i18n::resolve(from_c(preference).unwrap_or(""), from_c(system_locale).unwrap_or("")))
}

/// Texte partagé (réglages, menus, erreurs) dans la langue courante ; NULL si la clé n'existe pas.
#[no_mangle]
pub unsafe extern "C" fn bgm_text(key: *const c_char) -> *mut c_char {
    from_c(key).and_then(|key| i18n::text(i18n::current(), key)).map_or(ptr::null_mut(), |text| to_c(text.to_owned()))
}

// MARK: Geste

#[no_mangle]
pub extern "C" fn bgm_detector_new() -> *mut Detector {
    Box::into_raw(Box::new(Detector::default()))
}

#[no_mangle]
pub unsafe extern "C" fn bgm_detector_free(detector: *mut Detector) {
    if !detector.is_null() {
        drop(Box::from_raw(detector));
    }
}

#[no_mangle]
pub unsafe extern "C" fn bgm_detector_clear_bindings(detector: *mut Detector) {
    if let Some(detector) = detector.as_mut() {
        detector.clear_bindings();
    }
}

/// `kind` : 1 conversion, 2 outils. Renvoie faux si `kind` est inconnu.
#[no_mangle]
pub unsafe extern "C" fn bgm_detector_set_binding(detector: *mut Detector, modifiers: u32, kind: u8) -> bool {
    match (detector.as_mut(), kind_from(kind)) {
        (Some(detector), Some(kind)) => {
            detector.set_binding(modifiers, kind);
            true
        }
        _ => false,
    }
}

/// Renvoie 0 rien, 1 ouvrir la conversion, 2 ouvrir les outils, 3 fermer.
#[no_mangle]
pub unsafe extern "C" fn bgm_detector_update(detector: *mut Detector, is_mouse_down: bool, drag_generation: i64, modifiers: u32) -> i32 {
    let Some(detector) = detector.as_mut() else { return 0 };
    match detector.update(Sample { is_mouse_down, drag_generation, modifiers }) {
        Decision::None => 0,
        Decision::Show(kind) => i32::from(kind_code(Some(kind))),
        Decision::Hide => 3,
    }
}

/// 0 aucun, 1 conversion, 2 outils.
#[no_mangle]
pub unsafe extern "C" fn bgm_detector_visible(detector: *const Detector) -> u8 {
    detector.as_ref().map_or(0, |d| kind_code(d.visible()))
}

#[no_mangle]
pub unsafe extern "C" fn bgm_detector_dismiss(detector: *mut Detector) {
    if let Some(detector) = detector.as_mut() {
        detector.dismiss();
    }
}

// MARK: Géométrie

/// Part sous le point (repère centré, y vers le haut), ou -1.
#[no_mangle]
pub extern "C" fn bgm_slice_at(x: f64, y: f64, count: i32, inner_radius: f64, outer_radius: f64) -> i32 {
    let count = usize::try_from(count).unwrap_or(0);
    geometry::slice_at(x, y, count, inner_radius, outer_radius).map_or(-1, |index| index as i32)
}

#[no_mangle]
pub extern "C" fn bgm_center_angle(index: i32, count: i32) -> f64 {
    geometry::center_angle(usize::try_from(index).unwrap_or(0), usize::try_from(count).unwrap_or(0))
}

/// Part et option sous le point, quand le sous-anneau de la part `expanded` (-1 : aucun) propose
/// `option_count` choix. Renvoie `(part + 1) * 256 + (option + 1)` : 0 hors de tout, 256 × (part + 1)
/// sur une part sans option visée.
#[no_mangle]
pub extern "C" fn bgm_wheel_hit(
    x: f64,
    y: f64,
    count: i32,
    inner_radius: f64,
    outer_radius: f64,
    sub_outer_radius: f64,
    expanded: i32,
    option_count: i32,
) -> i32 {
    let count = usize::try_from(count).unwrap_or(0);
    let expanded = usize::try_from(expanded).ok().zip(usize::try_from(option_count).ok());
    let hit = geometry::hit(x, y, count, inner_radius, outer_radius, sub_outer_radius, expanded);
    let code = |index: Option<usize>| index.map_or(0, |i| i as i32 + 1);
    code(hit.slice) * 256 + code(hit.option)
}

/// Largeur angulaire d'une option du sous-anneau, en radians.
#[no_mangle]
pub extern "C" fn bgm_option_width(count: i32, option_count: i32) -> f64 {
    geometry::option_width(usize::try_from(count).unwrap_or(0), usize::try_from(option_count).unwrap_or(0))
}

/// Angle du milieu d'une option, en radians depuis le haut, sens horaire.
#[no_mangle]
pub extern "C" fn bgm_option_center_angle(parent: i32, count: i32, option: i32, option_count: i32) -> f64 {
    let index = |value: i32| usize::try_from(value).unwrap_or(0);
    geometry::option_center_angle(index(parent), index(count), index(option), index(option_count))
}

// MARK: Écran « Redimensionner »

/// Un cadre : quatre réels `x, y, largeur, hauteur`, en fractions de l'image.
unsafe fn frame_from(values: *const f64) -> Option<sizing::Frame> {
    if values.is_null() {
        return None;
    }
    let values = std::slice::from_raw_parts(values, 4);
    Some(sizing::Frame { x: values[0], y: values[1], width: values[2], height: values[3] })
}

unsafe fn write_frame(frame: sizing::Frame, out: *mut f64) {
    if !out.is_null() {
        std::slice::from_raw_parts_mut(out, 4).copy_from_slice(&[frame.x, frame.y, frame.width, frame.height]);
    }
}

/// Proportions imposées au cadre ; 0 : cadre libre.
fn ratio_from(width: u32, height: u32) -> Option<(u32, u32)> {
    (width > 0 && height > 0).then_some((width, height))
}

/// Proportions proposées pour le cadre : `[[1,1],[4,3],[3,2],[16,9]]`.
#[no_mangle]
pub extern "C" fn bgm_frame_ratios() -> *mut c_char {
    serde_json::to_string(&sizing::RATIOS).map_or(ptr::null_mut(), to_c)
}

/// Écrit dans `out_frame` le plus grand cadre centré aux proportions données.
#[no_mangle]
pub unsafe extern "C" fn bgm_ratio_frame(width: u32, height: u32, ratio_width: u32, ratio_height: u32, out_frame: *mut f64) {
    let frame = ratio_from(ratio_width, ratio_height).map_or(sizing::Frame::FULL, |ratio| sizing::ratio_frame(width, height, ratio));
    write_frame(frame, out_frame);
}

/// Ce qui se trouve sous le pointeur (fractions de l'image) : 0 l'intérieur du cadre, 1 à 8 une
/// poignée (sens horaire depuis le coin en haut à gauche), -1 rien.
#[no_mangle]
pub unsafe extern "C" fn bgm_frame_handle_at(frame: *const f64, x: f64, y: f64, tolerance_x: f64, tolerance_y: f64) -> i32 {
    frame_from(frame).and_then(|frame| sizing::handle_at(frame, x, y, tolerance_x, tolerance_y)).map_or(-1, sizing::Handle::code)
}

/// Écrit dans `out_frame` le cadre après avoir tiré `handle` de `(dx, dy)` depuis `frame`, le
/// cadre au début du geste. Faux, sans rien écrire, si un argument est invalide.
#[no_mangle]
pub unsafe extern "C" fn bgm_frame_drag(
    width: u32,
    height: u32,
    frame: *const f64,
    handle: i32,
    dx: f64,
    dy: f64,
    ratio_width: u32,
    ratio_height: u32,
    out_frame: *mut f64,
) -> bool {
    let (Some(frame), Some(handle)) = (frame_from(frame), sizing::Handle::from_code(handle)) else { return false };
    write_frame(sizing::drag(width, height, frame, handle, dx, dy, ratio_from(ratio_width, ratio_height)), out_frame);
    true
}

/// Ce que les réglages font d'une image : écrit dans `out` six entiers, la zone gardée
/// `x, y, largeur, hauteur` puis la taille finale `largeur, hauteur`. `side` : 0 la largeur est
/// saisie, 1 la hauteur ; `value` : taille saisie, 0 pour celle du cadre. Renvoie faux quand
/// l'image sortirait telle quelle (ou qu'un argument est invalide) : pas de fichier à créer.
#[no_mangle]
pub unsafe extern "C" fn bgm_edit_plan(
    width: u32,
    height: u32,
    frame: *const f64,
    ratio_width: u32,
    ratio_height: u32,
    side: u8,
    value: u32,
    out: *mut u32,
) -> bool {
    let Some(frame) = frame_from(frame) else { return false };
    let side = if side == 1 { sizing::Side::Height } else { sizing::Side::Width };
    let edit = sizing::Edit { frame, ratio: ratio_from(ratio_width, ratio_height), side, value };
    let Some(plan) = sizing::plan(width, height, &edit) else { return false };
    if !out.is_null() {
        std::slice::from_raw_parts_mut(out, 6).copy_from_slice(&[plan.x, plan.y, plan.crop_width, plan.crop_height, plan.width, plan.height]);
    }
    plan.changes(width, height)
}

/// Ajouté au nom d'une image redimensionnée : « (1920x1080) ».
#[no_mangle]
pub extern "C" fn bgm_size_suffix(width: u32, height: u32) -> *mut c_char {
    to_c(sizing::Plan { x: 0, y: 0, crop_width: width, crop_height: height, width, height }.suffix())
}

// MARK: Catalogue

#[derive(Deserialize)]
struct CatalogRequest {
    kind: u8,
    #[serde(default)]
    inputs: Vec<Input>,
    /// Vrai quand les types sont encore inconnus : actions courantes.
    #[serde(default)]
    common: bool,
    #[serde(flatten)]
    platform: Platform,
}

/// Requête JSON : `{"kind":1,"inputs":[{"category":"image","format":"png"}],"writable":["png"],
/// "readable":null,"capabilities":null,"common":false}`. Réponse : tableau JSON d'actions, titres
/// dans la langue courante, ou NULL si la requête est invalide.
#[no_mangle]
pub unsafe extern "C" fn bgm_catalog(request_json: *const c_char) -> *mut c_char {
    let Some(request) = from_c(request_json).and_then(|json| serde_json::from_str::<CatalogRequest>(json).ok()) else {
        return ptr::null_mut();
    };
    let Some(kind) = kind_from(request.kind) else { return ptr::null_mut() };
    let actions = if request.common {
        catalog::common_actions(kind, &request.platform, i18n::current())
    } else {
        catalog::actions(kind, &request.inputs, &request.platform, i18n::current())
    };
    serde_json::to_string(&actions).map_or(ptr::null_mut(), to_c)
}

/// Catégorie et format d'après une extension : `{"category":"image","format":"jpeg"}`.
#[no_mangle]
pub unsafe extern "C" fn bgm_input_for_extension(extension: *const c_char) -> *mut c_char {
    let input = catalog::input_for_extension(from_c(extension).unwrap_or(""));
    serde_json::to_string(&input).map_or(ptr::null_mut(), to_c)
}

// MARK: Nommage et textes

/// `output_dir` NULL : à côté de `source`.
#[no_mangle]
pub unsafe extern "C" fn bgm_unique_output_path(
    source: *const c_char,
    suffix: *const c_char,
    extension: *const c_char,
    output_dir: *const c_char,
) -> *mut c_char {
    let (Some(source), Some(extension)) = (from_c(source), from_c(extension)) else { return ptr::null_mut() };
    let path = naming::unique_output_path(
        Path::new(source),
        from_c(suffix).unwrap_or(""),
        extension,
        from_c(output_dir).map(Path::new),
    );
    to_c(path.to_string_lossy().into_owned())
}

#[no_mangle]
pub extern "C" fn bgm_created_summary(count: u32) -> *mut c_char {
    to_c(summary::created(count as usize, i18n::current()))
}

/// `extensions_json` : tableau JSON d'extensions ; `total_bytes` négatif : taille inconnue.
#[no_mangle]
pub unsafe extern "C" fn bgm_files_summary(extensions_json: *const c_char, total_bytes: i64) -> *mut c_char {
    let extensions: Vec<String> = from_c(extensions_json).and_then(|json| serde_json::from_str(json).ok()).unwrap_or_default();
    to_c(summary::files(&extensions, u64::try_from(total_bytes).ok(), i18n::current()))
}

// MARK: Vidéos

/// Vidéo à produire pour le niveau `level` (`light`, `medium`, `strong`) : écrit dans `out` quatre
/// entiers, largeur, hauteur, débit de l'image et débit du son (bits par seconde, 0 sans piste
/// sonore). `width` et `height` : image à l'endroit ; `frame_rate`, `duration` (secondes) et `size`
/// (octets) : 0 si inconnus. Faux, sans rien écrire, s'il n'y a rien à gagner.
#[no_mangle]
pub unsafe extern "C" fn bgm_video_plan(
    width: u32,
    height: u32,
    frame_rate: f64,
    duration: f64,
    size: u64,
    has_audio: bool,
    level: *const c_char,
    out: *mut u32,
) -> bool {
    let Some(level) = from_c(level).and_then(video::Level::from_id) else { return false };
    let source = video::Source { width, height, frame_rate, duration, size, has_audio };
    let Some(plan) = video::plan(&source, level).filter(|_| !out.is_null()) else { return false };
    std::slice::from_raw_parts_mut(out, 4).copy_from_slice(&[plan.width, plan.height, plan.video_bitrate, plan.audio_bitrate]);
    true
}

/// Vrai si la vidéo produite est assez légère pour être gardée : au moins un dixième de moins que
/// l'original. Tailles en octets.
#[no_mangle]
pub extern "C" fn bgm_video_worthwhile(before: u64, after: u64) -> bool {
    video::is_worthwhile(before, after)
}

/// « 42 % · encore 2 min » : part accomplie (0 à 1) et secondes écoulées.
#[no_mangle]
pub extern "C" fn bgm_progress_text(fraction: f64, elapsed: f64) -> *mut c_char {
    to_c(summary::progress(fraction, elapsed, i18n::current()))
}

/// « 184 Mo → 41 Mo ».
#[no_mangle]
pub extern "C" fn bgm_saving_text(before: u64, after: u64) -> *mut c_char {
    to_c(summary::saving(before, after, i18n::current()))
}

// MARK: Mises à jour

/// Adresse à interroger pour connaître la dernière version. Chaîne statique, à ne pas libérer.
#[no_mangle]
pub extern "C" fn bgm_update_endpoint() -> *const c_char {
    static ENDPOINT: std::sync::OnceLock<CString> = std::sync::OnceLock::new();
    ENDPOINT.get_or_init(|| CString::new(update::ENDPOINT).unwrap_or_default()).as_ptr()
}

/// Lit la réponse de GitHub : `{"version":"0.2.0","url":"https://…","sha256":"…","size":123}`
/// (empreinte et taille seulement si `url` mène à un fichier), ou NULL si elle est illisible. `package` : `mac-dmg`, `windows-setup`, `windows-portable`, `linux-deb` ou
/// `linux-archive`, le fichier qui convient à l'installation en place.
#[no_mangle]
pub unsafe extern "C" fn bgm_update_read(answer: *const c_char, package: *const c_char) -> *mut c_char {
    let (Some(answer), Some(package)) = (from_c(answer), from_c(package).and_then(update::Package::from_code)) else { return ptr::null_mut() };
    update::read(answer, package).and_then(|release| serde_json::to_string(&release).ok()).map_or(ptr::null_mut(), to_c)
}

/// Vrai si cette version est plus récente que `current` et si son adresse mène bien aux
/// téléchargements de Bergamote.
#[no_mangle]
pub unsafe extern "C" fn bgm_update_offered(version: *const c_char, url: *const c_char, current: *const c_char) -> bool {
    match (from_c(version), from_c(url), from_c(current)) {
        (Some(version), Some(url), Some(current)) => update::is_offered(version, url, current),
        _ => false,
    }
}

/// Vrai s'il est temps de vérifier. Dates en secondes depuis 1970 ; `last_check` : dernière
/// réponse reçue, 0 si aucune.
#[no_mangle]
pub extern "C" fn bgm_update_due(now: i64, last_check: i64) -> bool {
    update::is_due(now, last_check)
}

// MARK: Son

/// Fichier WAV du clic ; sa longueur est écrite dans `length`.
#[no_mangle]
pub unsafe extern "C" fn bgm_click_wav(length: *mut usize) -> *mut u8 {
    let bytes = sound::click_wav().into_boxed_slice();
    if let Some(length) = length.as_mut() {
        *length = bytes.len();
    }
    Box::into_raw(bytes).cast()
}

#[no_mangle]
pub unsafe extern "C" fn bgm_bytes_free(bytes: *mut u8, length: usize) {
    if !bytes.is_null() {
        drop(Box::from_raw(ptr::slice_from_raw_parts_mut(bytes, length)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn take(text: *mut c_char) -> String {
        let value = CStr::from_ptr(text).to_str().unwrap().to_owned();
        bgm_string_free(text);
        value
    }

    #[test]
    fn catalog_round_trip() {
        unsafe {
            let request = CString::new(r#"{"kind":1,"inputs":[{"category":"image","format":"png"}],"writable":["png","jpeg"]}"#).unwrap();
            let response = take(bgm_catalog(request.as_ptr()));
            assert!(response.starts_with(r#"[{"id":"convert_images:jpeg","title":"JPEG""#), "{response}");
            let invalid = CString::new("{").unwrap();
            assert!(bgm_catalog(invalid.as_ptr()).is_null());
        }
    }

    /// Seul test à changer la langue globale : les autres n'en dépendent pas.
    #[test]
    fn language_through_ffi() {
        unsafe {
            let cstr = |text: *const c_char| CStr::from_ptr(text).to_str().unwrap();
            assert_eq!(cstr(bgm_language()), "fr");
            assert_eq!(cstr(bgm_resolve_language(c"system".as_ptr(), c"en_GB.UTF-8".as_ptr())), "en");
            assert_eq!(cstr(bgm_resolve_language(c"fr".as_ptr(), c"en-US".as_ptr())), "fr");
            assert!(!bgm_set_language(c"de".as_ptr()));
            assert!(bgm_set_language(c"en".as_ptr()));
            assert_eq!(take(bgm_text(c"menu.quit".as_ptr())), "Quit");
            assert_eq!(take(bgm_created_summary(2)), "2 files created next to the originals");
            assert!(bgm_text(c"inconnue".as_ptr()).is_null());
            assert!(bgm_set_language(c"fr-FR".as_ptr()));
            assert_eq!(take(bgm_text(c"menu.quit".as_ptr())), "Quitter");
        }
    }

    #[test]
    fn detector_through_ffi() {
        unsafe {
            let detector = bgm_detector_new();
            assert_eq!(bgm_detector_update(detector, false, 1, 0), 0);
            assert_eq!(bgm_detector_update(detector, true, 1, 0), 0);
            assert_eq!(bgm_detector_update(detector, true, 2, 1), 1);
            assert_eq!(bgm_detector_visible(detector), 1);
            assert_eq!(bgm_detector_update(detector, false, 2, 0), 3);
            bgm_detector_free(detector);
        }
    }

    #[test]
    fn sub_ring_through_ffi() {
        // Part du haut, puis son option du milieu, puis hors de tout.
        assert_eq!(bgm_wheel_hit(0.0, 100.0, 4, 50.0, 150.0, 210.0, -1, 0), 256);
        assert_eq!(bgm_wheel_hit(0.0, 180.0, 4, 50.0, 150.0, 210.0, 0, 3), 256 + 2);
        assert_eq!(bgm_wheel_hit(0.0, 180.0, 4, 50.0, 150.0, 210.0, -1, 0), 0);
        assert!((bgm_option_center_angle(1, 4, 1, 3) - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        assert!((bgm_option_width(8, 5) - geometry::MINIMUM_OPTION_WIDTH).abs() < 1e-9);
    }

    #[test]
    fn resize_screen_through_ffi() {
        unsafe {
            assert_eq!(take(bgm_frame_ratios()), "[[1,1],[4,3],[3,2],[16,9]]");
            let mut frame = [0.0f64; 4];
            bgm_ratio_frame(4000, 3000, 1, 1, frame.as_mut_ptr());
            assert_eq!(frame, [0.125, 0.0, 0.75, 1.0]);
            assert_eq!(bgm_frame_handle_at(frame.as_ptr(), 0.5, 0.5, 0.02, 0.02), 0);
            assert_eq!(bgm_frame_handle_at(frame.as_ptr(), 0.875, 1.0, 0.02, 0.02), 5);
            assert_eq!(bgm_frame_handle_at(frame.as_ptr(), 0.05, 0.5, 0.02, 0.02), -1);
            assert_eq!(bgm_frame_handle_at(ptr::null(), 0.5, 0.5, 0.02, 0.02), -1);

            // Le coin en bas à droite tiré vers l'intérieur : un carré de 1500, toujours ancré en haut à gauche.
            let mut dragged = [0.0f64; 4];
            assert!(bgm_frame_drag(4000, 3000, frame.as_ptr(), 5, 0.0, -0.5, 1, 1, dragged.as_mut_ptr()));
            assert_eq!(dragged, [0.125, 0.0, 0.375, 0.5]);
            assert!(!bgm_frame_drag(4000, 3000, frame.as_ptr(), 12, 0.0, 0.0, 0, 0, dragged.as_mut_ptr()));

            let mut plan = [0u32; 6];
            assert!(bgm_edit_plan(4000, 3000, frame.as_ptr(), 1, 1, 1, 1000, plan.as_mut_ptr()));
            assert_eq!(plan, [500, 0, 3000, 3000, 1000, 1000]);
            // L'image entière à sa taille : rien à créer, mais le plan est écrit pour l'affichage.
            bgm_ratio_frame(4000, 3000, 0, 0, frame.as_mut_ptr());
            assert!(!bgm_edit_plan(4000, 3000, frame.as_ptr(), 0, 0, 0, 9999, plan.as_mut_ptr()));
            assert_eq!(plan, [0, 0, 4000, 3000, 4000, 3000]);
            assert!(!bgm_edit_plan(4000, 3000, ptr::null(), 0, 0, 0, 100, plan.as_mut_ptr()));
            assert_eq!(take(bgm_size_suffix(1920, 1080)), " (1920x1080)");
        }
    }

    #[test]
    fn videos_through_ffi() {
        unsafe {
            let mut plan = [0u32; 4];
            assert!(bgm_video_plan(1080, 1920, 30.0, 10.0, 20_000_000, true, c"strong".as_ptr(), plan.as_mut_ptr()));
            assert_eq!(plan, [480, 854, 983_808, 96_000]);
            assert!(!bgm_video_plan(1080, 1920, 30.0, 10.0, 20_000, true, c"strong".as_ptr(), plan.as_mut_ptr()));
            assert!(!bgm_video_plan(1080, 1920, 30.0, 10.0, 20_000_000, true, c"autre".as_ptr(), plan.as_mut_ptr()));
            assert!(!bgm_video_plan(1080, 1920, 30.0, 10.0, 20_000_000, true, c"strong".as_ptr(), ptr::null_mut()));
            assert!(bgm_video_worthwhile(1000, 500) && !bgm_video_worthwhile(1000, 950));
            assert!(take(bgm_progress_text(0.5, 0.0)).starts_with("50"));
            assert!(take(bgm_saving_text(2_000_000, 1_000_000)).contains('→'));
        }
    }

    #[test]
    fn updates_through_ffi() {
        unsafe {
            assert_eq!(CStr::from_ptr(bgm_update_endpoint()).to_str().unwrap(), update::ENDPOINT);
            let answer = CString::new(r#"{"tag_name":"v0.2.0","assets":[]}"#).unwrap();
            assert_eq!(
                take(bgm_update_read(answer.as_ptr(), c"mac-dmg".as_ptr())),
                r#"{"version":"0.2.0","url":"https://github.com/LoanALLARD/Bergamote/releases/latest"}"#
            );
            assert!(bgm_update_read(answer.as_ptr(), c"inconnu".as_ptr()).is_null());
            assert!(bgm_update_read(ptr::null(), c"mac-dmg".as_ptr()).is_null());
            let url = c"https://github.com/LoanALLARD/Bergamote/releases/latest".as_ptr();
            assert!(bgm_update_offered(c"0.2.0".as_ptr(), url, c"0.1.0".as_ptr()));
            assert!(!bgm_update_offered(c"0.2.0".as_ptr(), c"https://example.com/".as_ptr(), c"0.1.0".as_ptr()));
            assert!(!bgm_update_offered(ptr::null(), url, c"0.1.0".as_ptr()));
            assert!(bgm_update_due(1_800_000_000, 0) && !bgm_update_due(1_800_000_000, 1_800_000_000));
        }
    }

    #[test]
    fn click_sound_through_ffi() {
        unsafe {
            let mut length = 0usize;
            let bytes = bgm_click_wav(&mut length);
            assert_eq!(length, 44 + 1_323 * 2);
            bgm_bytes_free(bytes, length);
        }
    }
}
