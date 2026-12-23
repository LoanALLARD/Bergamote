/*
 * Interface C du cœur partagé de Bergamote (core/src/ffi.rs).
 *
 * Chaînes en UTF-8. Une chaîne renvoyée par le cœur se libère avec bgm_string_free ; le tampon
 * de bgm_click_wav avec bgm_bytes_free. Les modificateurs sont des bits : 1 Maj, 2 Ctrl,
 * 4 Option/Alt, 8 Commande/Windows. Les camemberts : 1 conversion, 2 outils.
 */
#ifndef BERGAMOTE_CORE_H
#define BERGAMOTE_CORE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct BgmDetector BgmDetector;

const char *bgm_core_version(void);
void bgm_string_free(char *text);

/* Langue : "fr" ou "en". Les titres des parts et les textes suivent la langue courante.
 * bgm_language et bgm_resolve_language renvoient des chaînes statiques, à ne pas libérer.
 * bgm_resolve_language : réglage ("system", "fr", "en") et langue du système ("fr-FR"…).
 * bgm_text : texte partagé d'après sa clé (core/src/i18n.rs), NULL si la clé n'existe pas. */
bool bgm_set_language(const char *code);
const char *bgm_language(void);
const char *bgm_resolve_language(const char *preference, const char *system_locale);
char *bgm_text(const char *key);

/* Geste */
BgmDetector *bgm_detector_new(void);
void bgm_detector_free(BgmDetector *detector);
void bgm_detector_clear_bindings(BgmDetector *detector);
bool bgm_detector_set_binding(BgmDetector *detector, uint32_t modifiers, uint8_t kind);
/* 0 rien, 1 ouvrir la conversion, 2 ouvrir les outils, 3 fermer. */
int32_t bgm_detector_update(BgmDetector *detector, bool is_mouse_down, int64_t drag_generation, uint32_t modifiers);
/* 0 aucun, 1 conversion, 2 outils. */
uint8_t bgm_detector_visible(const BgmDetector *detector);
void bgm_detector_dismiss(BgmDetector *detector);

/* Géométrie : repère centré sur le camembert, y vers le haut. -1 hors des parts. */
int32_t bgm_slice_at(double x, double y, int32_t count, double inner_radius, double outer_radius);
double bgm_center_angle(int32_t index, int32_t count);
/* Sous-anneau : les choix d'une part (niveaux de compression), entre outer_radius et
 * sub_outer_radius. expanded : part dont le sous-anneau est ouvert (-1 : aucun), avec
 * option_count choix. Renvoie (part + 1) * 256 + (option + 1) ; 0 hors de tout. */
int32_t bgm_wheel_hit(double x, double y, int32_t count, double inner_radius, double outer_radius,
                      double sub_outer_radius, int32_t expanded, int32_t option_count);
double bgm_option_width(int32_t count, int32_t option_count);
double bgm_option_center_angle(int32_t parent, int32_t count, int32_t option, int32_t option_count);

/* Écran « Redimensionner » (core/src/sizing.rs). Un cadre est un tableau de quatre réels
 * x, y, largeur, hauteur, en fractions de l'image à l'endroit (0 à 1, origine en haut à gauche).
 * ratio_width et ratio_height : proportions imposées au cadre, 0 pour un cadre libre.
 * bgm_frame_ratios : proportions proposées, en JSON ([[1,1],[4,3],[3,2],[16,9]]).
 * bgm_ratio_frame : le plus grand cadre centré à ces proportions.
 * bgm_frame_handle_at : sous le pointeur, 0 l'intérieur du cadre, 1 à 8 une poignée (sens horaire
 *   depuis le coin en haut à gauche), -1 rien.
 * bgm_frame_drag : le cadre après avoir tiré handle de (dx, dy), en fractions de l'image, depuis
 *   frame, le cadre au début du geste.
 * bgm_edit_plan : écrit dans out six entiers, la zone gardée (x, y, largeur, hauteur) puis la
 *   taille finale (largeur, hauteur). side : 0 la largeur est saisie, 1 la hauteur ; value : la
 *   taille saisie, 0 pour celle du cadre. Faux quand l'image sortirait telle quelle.
 * bgm_size_suffix : ajouté au nom du fichier produit, " (1920x1080)". */
char *bgm_frame_ratios(void);
void bgm_ratio_frame(uint32_t width, uint32_t height, uint32_t ratio_width, uint32_t ratio_height, double *out_frame);
int32_t bgm_frame_handle_at(const double *frame, double x, double y, double tolerance_x, double tolerance_y);
bool bgm_frame_drag(uint32_t width, uint32_t height, const double *frame, int32_t handle, double dx, double dy,
                    uint32_t ratio_width, uint32_t ratio_height, double *out_frame);
bool bgm_edit_plan(uint32_t width, uint32_t height, const double *frame, uint32_t ratio_width, uint32_t ratio_height,
                   uint8_t side, uint32_t value, uint32_t *out);
char *bgm_size_suffix(uint32_t width, uint32_t height);

/* Catalogue : requête et réponse JSON (voir ffi.rs). NULL si la requête est invalide. */
char *bgm_catalog(const char *request_json);
char *bgm_input_for_extension(const char *extension);

/* Nommage et textes */
char *bgm_unique_output_path(const char *source, const char *suffix, const char *extension, const char *output_dir);
char *bgm_created_summary(uint32_t count);
char *bgm_files_summary(const char *extensions_json, int64_t total_bytes);

/* Vidéos (core/src/video.rs) : toujours du H.264 et de l'AAC dans un fichier MP4.
 * bgm_video_plan : écrit dans out quatre entiers, largeur, hauteur, débit de l'image et débit du
 *   son (bits par seconde, 0 sans piste sonore). width et height : image à l'endroit ; frame_rate,
 *   duration (secondes) et size (octets) : 0 si inconnus ; level : "light", "medium", "strong".
 *   Faux s'il n'y a rien à gagner.
 * bgm_video_worthwhile : vrai si la vidéo produite, au moins un dixième plus légère, est à garder.
 * bgm_progress_text : "42 % · encore 2 min". bgm_saving_text : "184 Mo → 41 Mo". */
bool bgm_video_plan(uint32_t width, uint32_t height, double frame_rate, double duration, uint64_t size,
                    bool has_audio, const char *level, uint32_t *out);
bool bgm_video_worthwhile(uint64_t before, uint64_t after);
char *bgm_progress_text(double fraction, double elapsed);
char *bgm_saving_text(uint64_t before, uint64_t after);

/* Mises à jour (core/src/update.rs). Le cœur ne se connecte à rien : l'app interroge
 * bgm_update_endpoint (chaîne statique) et lui confie la réponse.
 * bgm_update_read : {"version":"0.2.0","url":"https://…","sha256":"…","size":123}, NULL si la
 *   réponse est illisible. sha256 et size manquent quand url est une page et non un fichier.
 *   package : "mac-dmg", "windows-setup", "windows-portable", "linux-deb", "linux-archive".
 * bgm_update_offered : version plus récente que current, à une adresse de Bergamote.
 * bgm_update_due : une vérification par jour ; dates en secondes depuis 1970, 0 pour jamais. */
const char *bgm_update_endpoint(void);
char *bgm_update_read(const char *answer, const char *package);
bool bgm_update_offered(const char *version, const char *url, const char *current);
bool bgm_update_due(int64_t now, int64_t last_check);

/* Son du clic (WAV) */
uint8_t *bgm_click_wav(size_t *length);
void bgm_bytes_free(uint8_t *bytes, size_t length);

#ifdef __cplusplus
}
#endif

#endif
