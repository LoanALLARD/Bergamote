//! Chaque opération du camembert sur de vrais fichiers, dans un dossier temporaire. Tout est en
//! Rust pur : ces tests tournent sur n'importe quel système.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use bergamote_core::catalog::{self, Action, Choice};
use bergamote_core::detector::WheelKind;
use bergamote_core::i18n::Language;
use bergamote_core::sizing::{self, Edit, Frame, Side};
use bergamote_linux::convert::{abilities, CompressionError, Converter, Ffmpeg, Tesseract};
use image::{DynamicImage, Rgb, RgbImage, Rgba, RgbaImage};
use lopdf::{dictionary, Document, Object, Stream};

/// Dossier temporaire propre à un test, supprimé à la fin.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("bergamote-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn converter() -> Converter {
    Converter { language: Language::French, tesseract: None, ..Converter::default() }
}

/// La part d'identifiant `id` que le camembert propose pour ces fichiers.
fn action(kind: WheelKind, id: &str, files: &[&Path]) -> Action {
    let inputs: Vec<_> = files.iter().map(|f| catalog::input_for_extension(&f.extension().unwrap().to_string_lossy())).collect();
    let actions = catalog::actions(kind, &inputs, &abilities(false, false), Language::French);
    actions.into_iter().find(|a| a.id == id).unwrap_or_else(|| panic!("pas de part {id}"))
}

fn gradient(width: u32, height: u32) -> DynamicImage {
    DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| Rgb([(x * 255 / width) as u8, (y * 255 / height) as u8, 180])))
}

/// Bruit : une image qui se compresse mal sans perte.
fn noise(width: u32, height: u32) -> DynamicImage {
    let mut state = 0x9E37_79B9u32;
    DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |_, _| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        Rgb([(state >> 24) as u8, (state >> 16) as u8, (state >> 8) as u8])
    }))
}

fn half_transparent(width: u32, height: u32) -> DynamicImage {
    DynamicImage::ImageRgba8(RgbaImage::from_fn(width, height, |x, _| if x < width / 2 { Rgba([255, 0, 0, 0]) } else { Rgba([0, 0, 255, 255]) }))
}

/// PDF de `pages` pages (288 × 144 points) portant chacune une ligne de texte.
fn text_pdf(path: &Path, pages: usize, author: Option<&str>) {
    let mut document = Document::with_version("1.5");
    let pages_id = document.new_object_id();
    let font_id = document.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let mut kids = Vec::new();
    for index in 0..pages {
        let content = format!("BT /F1 18 Tf 20 100 Td (Bonjour Bergamote, page numero {}) Tj ET", index + 1);
        let content_id = document.add_object(Stream::new(dictionary! {}, content.into_bytes()));
        // Pas de MediaBox sur la page : elle est héritée du nœud parent.
        let page_id = document.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
        });
        kids.push(Object::Reference(page_id));
    }
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Count" => pages as i64, "Kids" => kids, "MediaBox" => vec![0.into(), 0.into(), 288.into(), 144.into()] }),
    );
    let catalog_id = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    document.trailer.set("Root", catalog_id);
    if let Some(author) = author {
        let info_id = document.add_object(dictionary! { "Author" => Object::string_literal(author), "Title" => Object::string_literal("Confidentiel") });
        document.trailer.set("Info", info_id);
    }
    document.save(path).unwrap();
}

fn media_box(document: &Document, page: u32) -> Vec<f32> {
    let id = document.get_pages()[&page];
    let dictionary = document.get_dictionary(id).unwrap();
    dictionary.get(b"MediaBox").unwrap().as_array().unwrap().iter().map(|n| n.as_float().unwrap()).collect()
}

#[test]
fn converts_next_to_the_original_without_overwriting() {
    let folder = Folder::new("convert");
    let png = folder.path("logo.png");
    half_transparent(64, 48).save(&png).unwrap();
    let to_jpeg = action(WheelKind::Conversion, "convert_images:jpeg", &[&png]);

    let first = converter().perform(&to_jpeg, std::slice::from_ref(&png)).unwrap();
    let second = converter().perform(&to_jpeg, std::slice::from_ref(&png)).unwrap();

    assert_eq!(first, [folder.path("logo.jpeg")]);
    assert_eq!(second, [folder.path("logo 2.jpeg")]);
    let decoded = image::open(&first[0]).unwrap().to_rgb8();
    assert_eq!((decoded.width(), decoded.height()), (64, 48));
    // La moitié transparente est aplatie sur du blanc, pas sur du noir.
    assert!(decoded.get_pixel(5, 5).0.iter().all(|c| *c > 240), "{:?}", decoded.get_pixel(5, 5));
    assert!(png.exists(), "l'original reste en place");
}

#[test]
fn writes_every_declared_format() {
    let folder = Folder::new("formats");
    let jpeg = folder.path("photo.jpg");
    gradient(40, 30).save(&jpeg).unwrap();
    for format in ["png", "webp", "tiff", "gif", "bmp"] {
        let action = action(WheelKind::Conversion, &format!("convert_images:{format}"), &[&jpeg]);
        let output = converter().perform(&action, std::slice::from_ref(&jpeg)).unwrap();
        assert_eq!(output, [folder.path(&format!("photo.{format}"))]);
        let decoded = image::open(&output[0]).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (40, 30), "{format}");
    }
}

#[test]
fn compresses_large_images_and_skips_useless_results() {
    let folder = Folder::new("compress");
    let photo = folder.path("photo.png");
    noise(3000, 2000).save(&photo).unwrap();
    let compressed = converter().perform(&action(WheelKind::Tools, "compress", &[&photo]), std::slice::from_ref(&photo)).unwrap();
    assert_eq!(compressed, [folder.path("photo (compressé).jpeg")]);
    assert!(fs::metadata(&compressed[0]).unwrap().len() < fs::metadata(&photo).unwrap().len());
    assert_eq!(image::open(&compressed[0]).unwrap().width(), 2560);

    // Un PNG minuscule : le JPEG, avec ses en-têtes, serait plus lourd. Rien n'est créé.
    let tiny = folder.path("tiny.png");
    gradient(8, 8).save(&tiny).unwrap();
    assert!(converter().perform(&action(WheelKind::Tools, "compress", &[&tiny]), std::slice::from_ref(&tiny)).unwrap().is_empty());
    assert!(!folder.path("tiny (compressé).jpeg").exists());
}

#[test]
fn compression_levels_change_size_and_quality() {
    let folder = Folder::new("levels");
    let photo = folder.path("photo.png");
    noise(3000, 2000).save(&photo).unwrap();
    let compress = action(WheelKind::Tools, "compress", &[&photo]);
    let level = |id: &str| compress.options.iter().find(|c| c.id == id);
    let light = converter().perform_with(&compress, level("light"), None, std::slice::from_ref(&photo)).unwrap();
    let strong = converter().perform_with(&compress, level("strong"), None, std::slice::from_ref(&photo)).unwrap();
    assert_eq!((light[0].clone(), strong[0].clone()), (folder.path("photo (compressé).jpeg"), folder.path("photo (compressé) 2.jpeg")));
    assert_eq!(image::open(&light[0]).unwrap().width(), 3000);
    assert_eq!(image::open(&strong[0]).unwrap().width(), 1600);
    assert!(fs::metadata(&strong[0]).unwrap().len() < fs::metadata(&light[0]).unwrap().len() / 2);
}

#[test]
fn resizes_in_the_same_format_and_never_enlarges() {
    let folder = Folder::new("resize");
    let photo = folder.path("photo.jpg");
    noise(1200, 800).save(&photo).unwrap();
    let resize = action(WheelKind::Tools, "resize", &[&photo]);
    assert!(resize.options.is_empty());
    let resized = |edit: Edit, file: &PathBuf| converter().perform_with(&resize, None, Some(&edit), std::slice::from_ref(file)).unwrap();
    let dimensions = |path: &Path| image::image_dimensions(path).unwrap();

    let half = resized(Edit { value: 600, ..Edit::NONE }, &photo);
    assert_eq!(half, [folder.path("photo (600x400).jpg")]);
    assert_eq!(dimensions(&half[0]), (600, 400));

    // La hauteur saisie : la largeur suit.
    let by_height = resized(Edit { side: Side::Height, value: 200, ..Edit::NONE }, &photo);
    assert_eq!(by_height, [folder.path("photo (300x200).jpg")]);
    assert_eq!(dimensions(&by_height[0]), (300, 200));
    // Plus grande que l'image, ou rien de changé : aucun fichier.
    assert!(resized(Edit { value: 1920, ..Edit::NONE }, &photo).is_empty());
    assert!(converter().perform(&resize, std::slice::from_ref(&photo)).unwrap().is_empty());

    // La transparence et le format PNG sont conservés.
    let logo = folder.path("logo.png");
    half_transparent(64, 48).save(&logo).unwrap();
    let small = resized(Edit { value: 16, ..Edit::NONE }, &logo);
    assert_eq!(small, [folder.path("logo (16x12).png")]);
    let decoded = image::open(&small[0]).unwrap();
    assert_eq!((decoded.width(), decoded.height(), decoded.color().has_alpha()), (16, 12, true));

    // L'aperçu de l'écran : réduit, avec la taille réelle de l'image.
    let (pixels, width, height) = converter().preview(&photo, 300).unwrap();
    assert_eq!((pixels.dimensions(), width, height), ((300, 200), 1200, 800));
}

#[test]
fn crops_to_the_frame() {
    let folder = Folder::new("crop");
    let banner = folder.path("bande.png");
    gradient(400, 200).save(&banner).unwrap();
    let resize = action(WheelKind::Tools, "resize", &[&banner]);
    let resized = |edit: Edit, files: &[PathBuf]| converter().perform_with(&resize, None, Some(&edit), files).unwrap();

    let centred = Edit { frame: sizing::ratio_frame(400, 200, (1, 1)), ratio: Some((1, 1)), ..Edit::NONE };
    let square = resized(centred, std::slice::from_ref(&banner));
    assert_eq!(square, [folder.path("bande (200x200).png")]);
    let decoded = image::open(&square[0]).unwrap().to_rgb8();
    assert_eq!(decoded.dimensions(), (200, 200));
    // Le dégradé horizontal va de 0 à 255 : le carré central commence au quart.
    assert_eq!(decoded.get_pixel(0, 0)[0], 63);

    // Cadre libre sur la moitié droite : le dégradé y commence à la moitié.
    let right = resized(Edit { frame: Frame { x: 0.5, y: 0.0, width: 0.5, height: 1.0 }, ..Edit::NONE }, std::slice::from_ref(&banner));
    let decoded = image::open(&right[0]).unwrap().to_rgb8();
    assert_eq!((decoded.dimensions(), decoded.get_pixel(0, 0)[0]), ((200, 200), 127));

    // Recadrer puis réduire, en une fois.
    let reduced = resized(Edit { value: 50, ..centred }, std::slice::from_ref(&banner));
    assert_eq!(reduced, [folder.path("bande (50x50).png")]);
    assert_eq!(image::image_dimensions(&reduced[0]).unwrap(), (50, 50));

    // Plusieurs images : chacune garde les proportions demandées, même d'une autre forme ;
    // 16:9 sur une image en hauteur donne du 9:16.
    let portrait = folder.path("portrait.png");
    gradient(300, 800).save(&portrait).unwrap();
    let squares = resized(centred, &[banner.clone(), portrait.clone()]);
    assert_eq!(squares, [folder.path("bande (200x200) 3.png"), folder.path("portrait (300x300).png")]);
    let wide = Edit { frame: sizing::ratio_frame(400, 200, (16, 9)), ratio: Some((16, 9)), ..Edit::NONE };
    let tall = resized(wide, std::slice::from_ref(&portrait));
    assert_eq!(image::image_dimensions(&tall[0]).unwrap(), (300, 533));
    // Déjà carrée : aucun fichier.
    assert!(resized(centred, &square).is_empty());
}

#[test]
fn file_suffixes_follow_the_language() {
    let folder = Folder::new("language");
    let photo = folder.path("photo.png");
    noise(400, 300).save(&photo).unwrap();
    let english = Converter { language: Language::English, tesseract: None, ..Converter::default() };
    // Les parts, et avec elles les suffixes de leurs choix, sont demandées dans la langue de l'app.
    let tools = catalog::actions(WheelKind::Tools, &[catalog::input_for_extension("png")], &abilities(false, false), Language::English);
    let compressed = english.perform(&tools[0], std::slice::from_ref(&photo)).unwrap();
    assert_eq!(compressed, [folder.path("photo (compressed).jpeg")]);
    let anonymous = english.perform(tools.iter().find(|a| a.id == "strip_metadata").unwrap(), std::slice::from_ref(&photo)).unwrap();
    assert_eq!(anonymous, [folder.path("photo (no metadata).png")]);
}

#[test]
fn strips_metadata_from_images_and_pdfs() {
    let folder = Folder::new("metadata");
    let jpeg = folder.path("vacances.jpg");
    gradient(40, 30).save(&jpeg).unwrap();
    let clean = converter().perform(&action(WheelKind::Tools, "strip_metadata", &[&jpeg]), std::slice::from_ref(&jpeg)).unwrap();
    assert_eq!(clean, [folder.path("vacances (sans métadonnées).jpeg")]);
    assert_eq!(image::open(&clean[0]).unwrap().width(), 40);

    let pdf = folder.path("rapport.pdf");
    text_pdf(&pdf, 1, Some("Camille Martin"));
    assert!(fs::read(&pdf).unwrap().windows(7).any(|w| w == b"Camille"));
    let clean = converter().perform(&action(WheelKind::Tools, "strip_metadata", &[&pdf]), std::slice::from_ref(&pdf)).unwrap();
    assert_eq!(clean, [folder.path("rapport (sans métadonnées).pdf")]);
    let bytes = fs::read(&clean[0]).unwrap();
    assert!(!bytes.windows(7).any(|w| w == b"Camille"), "l'auteur a disparu");
    let reread = Document::load_mem(&bytes).unwrap();
    assert!(reread.trailer.get(b"Info").is_err());
    assert_eq!(reread.get_pages().len(), 1);
}

#[test]
fn merges_pdfs_and_images_in_drag_order() {
    let folder = Folder::new("merge");
    let pdf = folder.path("devis.pdf");
    text_pdf(&pdf, 2, None);
    let signature = folder.path("signature.png");
    half_transparent(120, 60).save(&signature).unwrap();
    let scan = folder.path("scan.jpg");
    gradient(2000, 3000).save(&scan).unwrap();
    let files = [signature.clone(), pdf.clone(), scan.clone()];
    let merge = action(WheelKind::Conversion, "merge_pdf", &[&signature, &pdf, &scan]);

    let merged = converter().perform(&merge, &files).unwrap();

    assert_eq!(merged, [folder.path("signature (fusion).pdf")]);
    let document = Document::load(&merged[0]).unwrap();
    assert_eq!(document.get_pages().len(), 4);
    // L'ordre du glisser est respecté, et les pages du PDF gardent leur taille héritée.
    assert_eq!(media_box(&document, 1), [0.0, 0.0, 120.0, 60.0]);
    assert_eq!(media_box(&document, 2), [0.0, 0.0, 288.0, 144.0]);
    assert_eq!(media_box(&document, 3), [0.0, 0.0, 288.0, 144.0]);
    // Une grande image est ramenée dans un A4.
    let scan_box = media_box(&document, 4);
    assert!((scan_box[3] - 842.0).abs() < 0.5 && (scan_box[2] - 561.3).abs() < 0.5, "{scan_box:?}");
    // Le résultat se rend, page par page.
    let pages = converter().perform(&action(WheelKind::Conversion, "render_pages:png", &[&merged[0]]), &merged).unwrap();
    assert_eq!(pages.len(), 4);
    let text = fs::read_to_string(&converter().perform(&action(WheelKind::Tools, "extract_text", &[&merged[0]]), &merged).unwrap()[0]).unwrap();
    assert!(text.contains("page numero 2"), "{text}");
}

#[test]
fn renders_each_pdf_page_as_an_image() {
    let folder = Folder::new("render");
    let pdf = folder.path("plan.pdf");
    text_pdf(&pdf, 2, None);
    let pages = converter().perform(&action(WheelKind::Conversion, "render_pages:png", &[&pdf]), std::slice::from_ref(&pdf)).unwrap();

    assert_eq!(pages, [folder.path("plan-p1.png"), folder.path("plan-p2.png")]);
    let page = image::open(&pages[0]).unwrap().to_rgb8();
    assert_eq!((page.width(), page.height()), (600, 300)); // 4 × 2 pouces à 150 ppp
    assert_eq!(page.get_pixel(590, 10).0, [255, 255, 255], "fond blanc");
    assert!(page.pixels().any(|p| p.0[0] < 80), "le texte est dessiné");

    let single = folder.path("page.pdf");
    text_pdf(&single, 1, None);
    let pages = converter().perform(&action(WheelKind::Conversion, "render_pages:jpeg", &[&single]), std::slice::from_ref(&single)).unwrap();
    assert_eq!(pages, [folder.path("page.jpeg")]);
}

#[test]
fn extracts_text_from_pdfs_and_office_documents() {
    let folder = Folder::new("text");
    let pdf = folder.path("lettre.pdf");
    text_pdf(&pdf, 2, None);
    let output = converter().perform(&action(WheelKind::Conversion, "extract_text", &[&pdf]), std::slice::from_ref(&pdf)).unwrap();
    assert_eq!(output, [folder.path("lettre.txt")]);
    let text = fs::read_to_string(&output[0]).unwrap();
    assert!(text.contains("Bonjour Bergamote, page numero 1") && text.contains("page numero 2"), "{text}");

    let docx = folder.path("note.docx");
    let mut archive = zip::ZipWriter::new(fs::File::create(&docx).unwrap());
    archive.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
    archive
        .write_all(
            br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:r><w:t>Bonjour</w:t></w:r><w:r><w:tab/><w:t xml:space="preserve">Camille</w:t></w:r></w:p>
<w:p><w:r><w:instrText>PAGE</w:instrText><w:t>Fin</w:t></w:r></w:p>
</w:body></w:document>"#,
        )
        .unwrap();
    archive.finish().unwrap();
    let extract = action(WheelKind::Tools, "extract_text", &[&docx]);
    let output = converter().perform(&extract, std::slice::from_ref(&docx)).unwrap();
    assert_eq!(fs::read_to_string(&output[0]).unwrap(), "Bonjour\tCamille\nFin");

    let odt = folder.path("memo.odt");
    let mut archive = zip::ZipWriter::new(fs::File::create(&odt).unwrap());
    archive.start_file("content.xml", zip::write::SimpleFileOptions::default()).unwrap();
    archive
        .write_all(
            br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:text>
<text:h>Titre</text:h><text:p>Un<text:s text:c="2"/>deux<text:line-break/>trois <text:span>quatre</text:span></text:p>
</office:text></office:body></office:document-content>"#,
        )
        .unwrap();
    archive.finish().unwrap();
    let output = converter().perform(&action(WheelKind::Tools, "extract_text", &[&odt]), std::slice::from_ref(&odt)).unwrap();
    assert_eq!(fs::read_to_string(&output[0]).unwrap(), "Titre\nUn  deux\ntrois quatre");

    let rtf = folder.path("memo.rtf");
    fs::write(&rtf, br"{\rtf1\ansi Premi\'e8re ligne\par Seconde ligne}").unwrap();
    let output = converter().perform(&action(WheelKind::Tools, "extract_text", &[&rtf]), std::slice::from_ref(&rtf)).unwrap();
    assert_eq!(fs::read_to_string(&output[0]).unwrap(), "Première ligne\nSeconde ligne");
}

#[test]
fn wheel_offers_only_what_this_system_can_do() {
    let image = [catalog::input_for_extension("jpg")];
    let titles = |actions: Vec<Action>| actions.into_iter().map(|a| a.title).collect::<Vec<_>>();
    // Sans Tesseract : ni « Texte » ni « Cherchable » pour une image.
    assert_eq!(titles(catalog::actions(WheelKind::Tools, &image, &abilities(false, false), Language::French)), ["Compresser", "Redimensionner", "Anonymiser"]);
    assert_eq!(
        titles(catalog::actions(WheelKind::Tools, &image, &abilities(true, false), Language::English)),
        ["Compress", "Resize", "Anonymize", "Searchable", "Text"]
    );
    assert_eq!(titles(catalog::actions(WheelKind::Conversion, &image, &abilities(false, false), Language::French)), ["PNG", "WEBP", "TIFF", "GIF", "BMP", "PDF"]);
    // Un format que la crate `image` ne lit pas : pas de camembert.
    assert!(catalog::actions(WheelKind::Conversion, &[catalog::input_for_extension("heic")], &abilities(false, false), Language::French).is_empty());
    // Sans OCR, une image seule ne peut pas donner de texte : l'erreur le dit.
    let folder = Folder::new("ocr");
    let scan = folder.path("scan.png");
    gradient(20, 20).save(&scan).unwrap();
    let text = Action { id: "extract_text".into(), title: "Texte".into(), icon: "extract".into(), operation: catalog::Operation::ExtractText, format: None, options: Vec::new(), default_option: 0 };
    let error = converter().perform(&text, &[scan]).unwrap_err();
    assert_eq!(error.to_string(), "Installez Tesseract pour reconnaître le texte des images");
}

/// Avec Tesseract (présent dans le conteneur de développement et sur la CI) : le texte des images
/// et des pages scannées. Sans lui, ce test ne vérifie rien.
#[test]
fn recognizes_text_when_tesseract_is_installed() {
    let Some(tesseract) = Tesseract::find() else {
        eprintln!("Tesseract absent : test d'OCR ignoré");
        return;
    };
    let folder = Folder::new("ocr-text");
    let converter = Converter { language: Language::French, tesseract: Some(tesseract), ..Converter::default() };
    let with_ocr = |kind, id: &str, file: &Path| {
        let input = [catalog::input_for_extension(&file.extension().unwrap().to_string_lossy())];
        catalog::actions(kind, &input, &abilities(true, false), Language::French).into_iter().find(|a| a.id == id).unwrap()
    };

    // Une page de texte rendue en image : un « scan ».
    let pdf = folder.path("lettre.pdf");
    text_pdf(&pdf, 1, None);
    let scan = converter.perform(&action(WheelKind::Conversion, "render_pages:png", &[&pdf]), std::slice::from_ref(&pdf)).unwrap().remove(0);

    let text = converter.perform(&with_ocr(WheelKind::Tools, "extract_text", &scan), std::slice::from_ref(&scan)).unwrap();
    assert_eq!(text, [folder.path("lettre.txt")]);
    let recognized = fs::read_to_string(&text[0]).unwrap();
    assert!(recognized.contains("Bonjour Bergamote"), "{recognized}");

    // « Cherchable » : un PDF qui montre l'image et porte son texte.
    let searchable = converter.perform(&with_ocr(WheelKind::Tools, "make_searchable", &scan), std::slice::from_ref(&scan)).unwrap();
    assert_eq!(searchable, [folder.path("lettre (cherchable).pdf")]);
    let layer = pdf_extract::extract_text(&searchable[0]).unwrap();
    assert!(layer.contains("Bonjour"), "{layer}");

    // Un PDF fait d'images seulement passe aussi par l'OCR, page par page.
    let image_only = converter.perform(&action(WheelKind::Conversion, "merge_pdf", &[&scan]), std::slice::from_ref(&scan)).unwrap().remove(0);
    let extracted = converter.perform(&with_ocr(WheelKind::Tools, "extract_text", &image_only), std::slice::from_ref(&image_only)).unwrap();
    assert!(fs::read_to_string(&extracted[0]).unwrap().contains("Bonjour Bergamote"));
    let searchable = converter.perform(&with_ocr(WheelKind::Tools, "make_searchable", &image_only), std::slice::from_ref(&image_only)).unwrap();
    assert!(pdf_extract::extract_text(&searchable[0]).unwrap().contains("Bonjour"));
}

/// La vidéo de test, commune aux trois systèmes : 1,5 s filmée « au téléphone », 1280 × 720 avec une
/// rotation, donc 720 × 1280 à l'endroit ; haut rouge, bas bleu, du son, et un lieu dans ses métadonnées.
fn sample_video(folder: &Folder, name: &str) -> PathBuf {
    let path = folder.path(name);
    fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/media/portrait.mov"), &path).unwrap();
    path
}

fn video_level(id: &str) -> Choice {
    let actions = catalog::actions(WheelKind::Tools, &[catalog::input_for_extension("mov")], &abilities(false, true), Language::French);
    assert_eq!(actions.len(), 1);
    actions[0].options.iter().find(|choice| choice.id == id).unwrap().clone()
}

fn names(folder: &Folder) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(&folder.0).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn compresses_videos_when_ffmpeg_is_installed() {
    let Some(ffmpeg) = Ffmpeg::find() else {
        eprintln!("FFmpeg absent : test ignoré");
        return;
    };
    let folder = Folder::new("video");
    // Un nom piégeux pour une ligne de commande.
    let video = sample_video(&folder, "-y 12:30 été.mov");
    let converter = Converter { ffmpeg: Some(ffmpeg.clone()), ..converter() };
    let seen = std::cell::RefCell::new(Vec::new());
    let go = AtomicBool::new(false);
    let report = converter.compress_all(std::slice::from_ref(&video), Some(&video_level("strong")), &|index, fraction| seen.borrow_mut().push((index, fraction)), &go).unwrap();
    assert_eq!(report.outputs, [folder.path("-y 12:30 été (compressé).mp4")]);
    assert!(report.after < report.before / 3, "{report:?}");
    let info = ffmpeg.probe(&report.outputs[0]).unwrap();
    assert_eq!((info.source.width, info.source.height, info.source.has_audio), (480, 854, true));
    assert!((info.source.duration - 1.5).abs() < 0.1 && (info.source.frame_rate - 30.0).abs() < 0.5);
    let mentions = |path: &Path| fs::read(path).unwrap().windows(8).any(|bytes| bytes == b"+48.8584");
    assert!(mentions(&video) && !mentions(&report.outputs[0]), "le lieu de tournage n'est pas recopié");

    // À l'endroit : rouge en haut, bleu en bas.
    let frame = folder.path("image.png");
    let status = std::process::Command::new("ffmpeg").args(["-v", "error", "-y", "-ss", "0.5", "-i"]).arg(&report.outputs[0]).args(["-frames:v", "1"]).arg(&frame).status().unwrap();
    assert!(status.success());
    let frame_image = image::open(&frame).unwrap().to_rgb8();
    let (top, bottom) = (frame_image.get_pixel(40, 60).0, frame_image.get_pixel(40, 820).0);
    assert!(top[0] > 200 && top[2] < 60, "{top:?}");
    assert!(bottom[2] > 200 && bottom[0] < 60, "{bottom:?}");
    fs::remove_file(&frame).unwrap();

    let seen = seen.into_inner();
    assert!(seen.len() > 1 && seen.windows(2).all(|pair| pair[0].1 <= pair[1].1) && seen.last().unwrap().1 > 0.99, "{seen:?}");
    // Déjà compressée : rien à gagner, aucun fichier.
    let again = converter.compress_all(&report.outputs, Some(&video_level("strong")), &|_, _| (), &go).unwrap();
    assert!(again.outputs.is_empty());
    assert_eq!(names(&folder).len(), 2);
}

#[test]
fn a_cancelled_or_broken_video_leaves_nothing_behind() {
    let Some(ffmpeg) = Ffmpeg::find() else { return };
    let folder = Folder::new("video-cancel");
    let video = sample_video(&folder, "vacances.mov");
    let converter = Converter { ffmpeg: Some(ffmpeg), ..converter() };
    let cancelled = AtomicBool::new(false);
    // Annulée dès le début du travail.
    let result = converter.compress_all(std::slice::from_ref(&video), Some(&video_level("light")), &|_, _| cancelled.store(true, Ordering::Relaxed), &cancelled);
    assert_eq!(result, Err(CompressionError::Cancelled));
    assert_eq!(names(&folder), ["vacances.mov"]);

    let broken = folder.path("abîmée.mp4");
    fs::write(&broken, "pas une vidéo").unwrap();
    let Err(CompressionError::Failed(error)) = converter.compress_all(&[broken], None, &|_, _| (), &AtomicBool::new(false)) else { panic!() };
    assert_eq!(error.to_string(), "Linux ne sait pas lire la vidéo « abîmée.mp4 »");
    assert_eq!(names(&folder), ["abîmée.mp4", "vacances.mov"]);
}

#[test]
fn videos_need_ffmpeg() {
    let video = [catalog::input_for_extension("mkv")];
    assert!(catalog::actions(WheelKind::Tools, &video, &abilities(true, false), Language::French).is_empty());
    assert_eq!(catalog::actions(WheelKind::Tools, &video, &abilities(false, true), Language::French)[0].title, "Compresser");
}
