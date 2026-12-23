//! L'app : surveille le geste, ouvre le camembert sous le curseur, lance les conversions.
//!
//! Détection : relevé à 20 Hz de l'état global (bouton principal, position du curseur, touches de
//! modification) par X11. Un glisser commence quand le curseur s'éloigne du point d'appui au-delà
//! du seuil ; la décision est prise par le cœur partagé (`Detector`).

mod compression_window;
mod icons;
mod resize_window;
mod settings_window;
mod sound;
mod tray;
mod update_source;
mod wheel;
mod x11;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use bergamote_core::catalog::{self, Action, Category, Choice, Operation};
use bergamote_core::detector::{Decision, Detector, Sample, WheelKind};
use bergamote_core::i18n::{self, Language};
use bergamote_core::sizing::{Edit, Plan};
use bergamote_core::summary;
use bergamote_linux::convert::{self, CompressionError, CompressionReport, Converter, Ffmpeg, Tesseract};
use bergamote_linux::settings::{self, Settings};
use bergamote_linux::updates::{self, Updates};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use compression_window::CompressionWindow;
use resize_window::{Preview, ResizeWindow};
use settings_window::UpdateRow;
use sound::Sound;
use tray::{Tray, TrayContent, TrayEvent};
use wheel::{Event, State, Wheel};
use x11::{Pointer, X11};

const APP_ID: &str = "io.github.loanallard.Bergamote";
/// Déplacement, en pixels, à partir duquel un appui devient un glisser (le seuil de GTK).
const DRAG_THRESHOLD: i32 = 8;

/// Ce qu'un autre fil renvoie à l'interface.
enum Outcome {
    /// Conversion lancée depuis le camembert : nombre de fichiers créés, ou message d'erreur.
    Wheel(Result<usize, String>),
    /// L'aperçu de la première image est prêt : l'écran « Redimensionner » peut s'ouvrir.
    Preview(Box<(Action, Vec<PathBuf>)>, Result<Preview, String>),
    /// Conversion lancée depuis l'écran « Redimensionner ».
    Editor(Result<usize, String>),
    /// Avancement d'une compression de vidéos : son numéro, le rang du fichier, la part accomplie.
    Progress(u32, usize, f64),
    Compressed(u32, Result<CompressionReport, CompressionError>),
    /// La réponse de GitHub sur la dernière version, ou `None` s'il ne répond pas.
    Update(Option<String>),
}

pub struct App {
    application: gtk::Application,
    settings: RefCell<Settings>,
    settings_path: PathBuf,
    /// Session Wayland : le geste ne peut pas y être suivi partout.
    wayland: bool,
    tesseract: Option<Tesseract>,
    ffmpeg: Option<Ffmpeg>,
    /// Compressions de vidéos en cours, chacune dans sa fenêtre.
    compressions: RefCell<BTreeMap<u32, Rc<CompressionWindow>>>,
    x11: Rc<X11>,
    wheel: Rc<Wheel>,
    sound: Sound,
    detector: RefCell<Detector>,
    drag: Cell<Drag>,
    outcomes: (Sender<Outcome>, Receiver<Outcome>),
    tray: RefCell<Option<Tray>>,
    tray_events: (Sender<TrayEvent>, Receiver<TrayEvent>),
    settings_window: RefCell<Option<gtk::Window>>,
    updates: RefCell<Updates>,
    /// La ligne « mises à jour » de la fenêtre de réglages.
    update_row: RefCell<Option<UpdateRow>>,
    editor: RefCell<Option<Rc<ResizeWindow>>>,
    last_result: RefCell<Option<String>>,
}

/// Suivi de l'appui en cours, pour dater le début d'un glisser.
#[derive(Clone, Copy, Default)]
struct Drag {
    generation: i64,
    was_down: bool,
    counted: bool,
    press: (i32, i32),
}

pub fn run() -> std::process::ExitCode {
    let wayland = std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland") || std::env::var_os("WAYLAND_DISPLAY").is_some();
    // Le geste et le placement du camembert passent par X11 (XWayland sous Wayland).
    if std::env::var_os("GDK_BACKEND").is_none() {
        std::env::set_var("GDK_BACKEND", "x11");
    }
    let application = gtk::Application::builder().application_id(APP_ID).flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE).build();
    let running: Rc<RefCell<Option<Rc<App>>>> = Rc::default();

    application.connect_startup(glib::clone!(
        #[strong]
        running,
        move |application| match App::start(application, wayland) {
            Some(app) => *running.borrow_mut() = Some(app),
            None => {
                eprintln!("Bergamote : pas de serveur X11 accessible.");
                application.quit();
            }
        }
    ));
    // Reçu au lancement, puis à chaque relance pendant que l'app tourne : on ouvre les réglages,
    // sauf à l'ouverture de session (--background).
    application.connect_command_line(move |_, command_line| {
        let background = command_line.arguments().iter().any(|argument| argument == "--background");
        if let (Some(app), false) = (running.borrow().as_ref(), background) {
            app.open_settings();
        }
        0.into()
    });
    let status = application.run();
    std::process::ExitCode::from(u8::from(status))
}

impl App {
    fn start(application: &gtk::Application, wayland: bool) -> Option<Rc<Self>> {
        let x11 = Rc::new(X11::connect()?);
        let settings_path = settings::settings_path();
        let (settings, first_launch) = Settings::load(&settings_path);
        if first_launch {
            let _ = settings.save(&settings_path);
        }
        i18n::set_current(i18n::resolve(&settings.language, &settings::system_locale()));

        let provider = gtk::CssProvider::new();
        #[allow(deprecated)]
        provider.load_from_data(wheel::CSS);
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }

        let package = std::env::current_exe().map_or(bergamote_core::update::Package::LinuxArchive, |executable| updates::package(&executable));
        let updates = Updates::new(env!("CARGO_PKG_VERSION"), package, &settings);
        let app = Rc::new(Self {
            application: application.clone(),
            settings: RefCell::new(settings),
            settings_path,
            wayland,
            tesseract: Tesseract::find(),
            ffmpeg: Ffmpeg::find(),
            compressions: RefCell::default(),
            wheel: Wheel::new(x11.clone()),
            x11,
            sound: Sound::new(),
            detector: RefCell::new(Detector::empty()),
            drag: Cell::default(),
            outcomes: channel(),
            tray: RefCell::new(None),
            tray_events: channel(),
            settings_window: RefCell::new(None),
            updates: RefCell::new(updates),
            update_row: RefCell::new(None),
            editor: RefCell::new(None),
            last_result: RefCell::new(None),
        });
        app.apply_bindings();
        *app.tray.borrow_mut() = Tray::spawn(app.tray_content(), app.tray_events.0.clone());

        app.wheel.connect(glib::clone!(
            #[weak]
            app,
            move |event| match event {
                Event::FilesEntered(files) => app.reveal(app.wheel.kind(), &files, None),
                Event::SliceEntered => {
                    if app.settings.borrow().sound {
                        app.sound.tick();
                    }
                }
                Event::Dropped(dropped, files) => {
                    let (action, choice) = *dropped;
                    app.run_action(action, choice, files);
                }
            }
        ));
        glib::timeout_add_local(
            Duration::from_millis(50),
            glib::clone!(
                #[weak]
                app,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    app.tick();
                    glib::ControlFlow::Continue
                }
            ),
        );
        // Mises à jour : au lancement, puis d'heure en heure. La requête elle-même ne part qu'une
        // fois par jour, ou à l'heure suivante si le réseau manquait.
        app.check_updates(false);
        glib::timeout_add_seconds_local(
            3600,
            glib::clone!(
                #[weak]
                app,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    app.check_updates(false);
                    glib::ControlFlow::Continue
                }
            ),
        );
        // Pas de fenêtre principale : l'app reste en vie sans fenêtre ouverte.
        std::mem::forget(application.hold());
        debug(&format!("démarrée ; zone de notification : {}", if app.tray.borrow().is_some() { "oui" } else { "non" }));
        Some(app)
    }

    fn language(&self) -> Language {
        i18n::current()
    }

    fn abilities(&self) -> catalog::Platform {
        convert::abilities(self.tesseract.is_some(), self.ffmpeg.is_some())
    }

    // MARK: Réglages

    /// Modifie les réglages, les enregistre et les applique.
    fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
        {
            let mut settings = self.settings.borrow_mut();
            change(&mut settings);
            let _ = settings.save(&self.settings_path);
        }
        self.apply_bindings();
        if !self.settings.borrow().enabled && matches!(self.wheel.state(), State::Pending | State::Ready) {
            self.hide_wheel();
        }
        self.refresh_tray();
    }

    fn apply_bindings(&self) {
        let mut detector = self.detector.borrow_mut();
        detector.clear_bindings();
        for (key, kind) in self.settings.borrow().bindings() {
            detector.set_binding(key, kind);
        }
    }

    /// Applique la langue choisie partout, fenêtre de réglages comprise.
    fn language_changed(self: &Rc<Self>) {
        let language = i18n::resolve(&self.settings.borrow().language, &settings::system_locale());
        i18n::set_current(language);
        self.wheel.set_language(language);
        self.refresh_tray();
        let previous = self.settings_window.borrow_mut().take();
        if let Some(window) = previous {
            let was_open = window.is_visible();
            window.destroy();
            if was_open {
                self.open_settings();
            }
        }
    }

    fn open_settings(self: &Rc<Self>) {
        let existing = self.settings_window.borrow().clone();
        let window = existing.unwrap_or_else(|| {
            let window = settings_window::build(self);
            *self.settings_window.borrow_mut() = Some(window.clone());
            window
        });
        window.present();
    }

    fn tray_content(&self) -> TrayContent {
        let language = self.language();
        let settings = self.settings.borrow();
        let hint = |key, modifier| format!("    {}", i18n::format(language, key, &[("key", settings_window::key_name(language, modifier))]));
        let updates = self.updates.borrow();
        TrayContent {
            update: updates.available().map(|release| i18n::format(language, "update.action", &[("version", &release.version)])),
            enabled: settings.enabled,
            enable: i18n::tr(language, "settings.enable").to_owned(),
            hint: i18n::tr(language, "menu.tap_hint").to_owned(),
            convert_hint: hint("menu.convert_hint", settings.conversion_key),
            tools_hint: hint("menu.tools_hint", settings.tools_key),
            last_result: self.last_result.borrow().as_ref().map(|result| i18n::format(language, "menu.last_result", &[("result", result)])),
            settings: i18n::tr(language, "menu.settings").to_owned(),
            quit: i18n::tr(language, "menu.quit").to_owned(),
        }
    }

    fn refresh_tray(&self) {
        if let Some(tray) = self.tray.borrow().as_ref() {
            tray.update(self.tray_content());
        }
    }

    // MARK: Mises à jour

    /// Demande la dernière version à GitHub, hors du fil de l'interface. `asked` : l'utilisateur
    /// l'a demandé ; sinon une fois par jour au plus, et seulement si le réglage est actif.
    fn check_updates(&self, asked: bool) {
        if !self.updates.borrow_mut().begin(asked, now(), &self.settings.borrow()) {
            return;
        }
        self.refresh_updates();
        let sender = self.outcomes.0.clone();
        std::thread::spawn(move || {
            let _ = sender.send(Outcome::Update(update_source::fetch()));
        });
    }

    /// Ouvre le téléchargement de la version proposée dans le navigateur.
    fn open_update(&self) {
        let Some(url) = self.updates.borrow().available().map(|release| release.url.clone()) else { return };
        debug(&format!("mise à jour : ouverture de {url}"));
        if let Err(error) = gio::AppInfo::launch_default_for_uri(&url, None::<&gio::AppLaunchContext>) {
            eprintln!("Bergamote : {error}");
        }
    }

    fn refresh_updates(&self) {
        let updates = self.updates.borrow();
        debug(&format!("mise à jour : {:?} ; proposée : {}", updates.status(), updates.available().map_or("aucune", |release| release.version.as_str())));
        if let Some(row) = self.update_row.borrow().as_ref() {
            row.refresh(&updates, self.language());
        }
        drop(updates);
        self.refresh_tray();
    }

    // MARK: Geste

    fn tick(self: &Rc<Self>) {
        while let Ok(event) = self.tray_events.1.try_recv() {
            match event {
                TrayEvent::ToggleEnabled => self.change_settings(|settings| settings.enabled = !settings.enabled),
                TrayEvent::OpenSettings => self.open_settings(),
                TrayEvent::Update => self.open_update(),
                TrayEvent::Quit => self.application.quit(),
            }
        }
        while let Ok(outcome) = self.outcomes.1.try_recv() {
            match outcome {
                Outcome::Wheel(Ok(count)) => self.finish(State::Done, summary::created(count, self.language())),
                Outcome::Wheel(Err(message)) | Outcome::Preview(_, Err(message)) => self.finish(State::Failed, message),
                Outcome::Preview(dropped, Ok(preview)) => {
                    let (action, files) = *dropped;
                    self.open_editor(action, files, preview);
                }
                Outcome::Progress(id, index, fraction) => {
                    if let Some(window) = self.compressions.borrow().get(&id) {
                        window.update(index, fraction);
                    }
                }
                Outcome::Compressed(id, result) => self.compressed(id, result),
                Outcome::Update(answer) => {
                    let mut settings = self.settings.borrow_mut();
                    if self.updates.borrow_mut().finish(answer.as_deref(), now(), &mut settings) {
                        let _ = settings.save(&self.settings_path);
                    }
                    drop(settings);
                    self.refresh_updates();
                }
                Outcome::Editor(result) => {
                    let (created, message) = match result {
                        Ok(count) => (true, summary::created(count, self.language())),
                        Err(message) => (false, message),
                    };
                    self.record(&message);
                    let editor = self.editor.borrow().clone();
                    if let Some(editor) = editor {
                        editor.finished(created, &message);
                    }
                }
            }
        }
        if !self.settings.borrow().enabled {
            return;
        }
        let Some(pointer) = self.x11.pointer() else { return };
        let mut drag = self.drag.get();
        if pointer.button_down && !drag.was_down {
            drag.press = (pointer.x, pointer.y);
            drag.counted = false;
        }
        let moved = (pointer.x - drag.press.0).abs() > DRAG_THRESHOLD || (pointer.y - drag.press.1).abs() > DRAG_THRESHOLD;
        if pointer.button_down && !drag.counted && moved {
            drag.generation += 1;
            drag.counted = true;
        }
        drag.was_down = pointer.button_down;
        self.drag.set(drag);

        let sample = Sample { is_mouse_down: pointer.button_down, drag_generation: drag.generation, modifiers: pointer.modifiers };
        let decision = self.detector.borrow_mut().update(sample);
        match decision {
            Decision::Show(kind) => self.present(kind, pointer),
            Decision::Hide => self.dismiss_after_drag(),
            Decision::None => {}
        }
    }

    fn present(&self, kind: WheelKind, pointer: Pointer) {
        debug(&format!("geste : {kind:?} en ({}, {})", pointer.x, pointer.y));
        if matches!(self.wheel.state(), State::Working | State::Done | State::Failed) {
            return;
        }
        match self.wheel.files() {
            Some(files) => self.reveal(kind, &files, Some((pointer.x, pointer.y))),
            None if self.wheel.can_wait_unseen() => self.wheel.show_pending(kind, pointer.x, pointer.y),
            // Sans compositeur, pas de fenêtre invisible : les parts courantes, en attendant les fichiers.
            None => {
                let actions = catalog::common_actions(kind, &self.abilities(), self.language());
                self.wheel.show_actions(kind, actions, Some((pointer.x, pointer.y)));
            }
        }
    }

    /// Les fichiers sont connus : on dessine les parts qui leur conviennent, sinon on referme.
    fn reveal(&self, kind: WheelKind, files: &[PathBuf], position: Option<(i32, i32)>) {
        let inputs: Vec<catalog::Input> = files.iter().map(|file| catalog::input_for_extension(&convert::extension(file))).collect();
        let actions = catalog::actions(kind, &inputs, &self.abilities(), self.language());
        debug(&format!("fichiers : {} ; parts : {}", files.len(), actions.iter().map(|a| a.id.as_str()).collect::<Vec<_>>().join(", ")));
        if actions.is_empty() {
            self.hide_wheel();
            return;
        }
        self.wheel.show_actions(kind, actions, position);
    }

    /// Le dépôt arrive au même moment que le relâchement du bouton : on laisse un instant à
    /// l'action pour démarrer, sinon on ferme.
    fn dismiss_after_drag(self: &Rc<Self>) {
        glib::timeout_add_local_once(
            Duration::from_millis(250),
            glib::clone!(
                #[weak(rename_to = app)]
                self,
                move || {
                    if matches!(app.wheel.state(), State::Pending | State::Ready) {
                        app.wheel.hide();
                    }
                }
            ),
        );
    }

    fn hide_wheel(&self) {
        self.wheel.hide();
        self.detector.borrow_mut().dismiss();
    }

    // MARK: Action

    fn run_action(self: &Rc<Self>, action: Action, choice: Option<Choice>, files: Vec<PathBuf>) {
        if self.wheel.state() != State::Ready || files.is_empty() {
            return;
        }
        let language = self.language();
        let inputs: Vec<catalog::Input> = files.iter().map(|file| catalog::input_for_extension(&convert::extension(file))).collect();
        if !catalog::actions(self.wheel.kind(), &inputs, &self.abilities(), language).iter().any(|a| a.operation == action.operation) {
            self.finish(State::Failed, i18n::format(language, "error.not_applicable", &[("title", &action.title)]));
            return;
        }
        // Une vidéo prend du temps : une petite fenêtre d'avancement prend le relais.
        if action.operation == Operation::Compress && inputs.iter().any(|input| input.category == Category::Video) {
            self.compress_videos(&action, choice.or_else(|| action.choice(None).cloned()), files);
            return;
        }
        self.wheel.show_status(State::Working, &action.title);
        // « Redimensionner » n'a pas de réglage tout fait : le camembert laisse la place à un
        // écran où l'on recadre et choisit la taille. L'aperçu se prépare hors du fil de l'interface.
        if action.operation == Operation::Resize {
            let converter = self.converter();
            let sender = self.outcomes.0.clone();
            std::thread::spawn(move || {
                let preview = converter.preview(&files[0], 1600).map(|(pixels, width, height)| Preview { pixels, width, height }).map_err(|error| error.to_string());
                let _ = sender.send(Outcome::Preview(Box::new((action, files)), preview));
            });
            return;
        }
        let chosen = choice.as_ref().map(|c| c.id.clone());
        self.convert(action, choice, None, chosen, files, Outcome::Wheel);
    }

    fn converter(&self) -> Converter {
        Converter { language: self.language(), tesseract: self.tesseract.clone(), ffmpeg: self.ffmpeg.clone(), ..Converter::default() }
    }

    /// Exécute l'action hors du fil de l'interface ; rien ne s'ouvre : le résultat apparaît
    /// simplement à côté de l'original. `detail` précise l'action dans le journal.
    fn convert(&self, action: Action, choice: Option<Choice>, edit: Option<Edit>, detail: Option<String>, files: Vec<PathBuf>, outcome: fn(Result<usize, String>) -> Outcome) {
        let language = self.language();
        let detail = detail.map(|detail| format!(" [{detail}]")).unwrap_or_default();
        debug(&format!("action : {}{detail} sur {} fichier(s)", action.id, files.len()));
        let converter = self.converter();
        let sender = self.outcomes.0.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(|| converter.perform_with(&action, choice.as_ref(), edit.as_ref(), &files));
            let result = match result {
                Ok(Ok(produced)) => Ok(produced.len()),
                Ok(Err(error)) => Err(error.to_string()),
                Err(_) => Err(i18n::format(language, "error.failed", &[("reason", &action.title)])),
            };
            let _ = sender.send(outcome(result));
        });
    }

    fn compress_videos(self: &Rc<Self>, action: &Action, choice: Option<Choice>, files: Vec<PathBuf>) {
        let level = choice.as_ref().map(|choice| format!(" [{}]", choice.id)).unwrap_or_default();
        debug(&format!("action : {}{level} sur {} fichier(s)", action.id, files.len()));
        self.hide_wheel();
        let window = CompressionWindow::open(&self.application, self.language(), &files);
        let cancelled = window.cancellation();
        let id = self.compressions.borrow().last_key_value().map_or(0, |(id, _)| id + 1);
        self.compressions.borrow_mut().insert(id, window);
        let converter = self.converter();
        let sender = self.outcomes.0.clone();
        std::thread::spawn(move || {
            let progress = |index, fraction| {
                let _ = sender.send(Outcome::Progress(id, index, fraction));
            };
            let result = converter.compress_all(&files, choice.as_ref(), &progress, &cancelled);
            let _ = sender.send(Outcome::Compressed(id, result));
        });
    }

    /// Une compression de vidéos est terminée : sa fenêtre dit ce qu'elle a donné, puis se referme.
    fn compressed(&self, id: u32, result: Result<CompressionReport, CompressionError>) {
        let Some(window) = self.compressions.borrow_mut().remove(&id) else { return };
        let language = self.language();
        match result {
            Ok(report) => {
                let mut message = summary::created(report.outputs.len(), language);
                if !report.outputs.is_empty() {
                    message = format!("{message} · {}", summary::saving(report.before, report.after, language));
                }
                self.record(&message);
                window.finish(&message, "success", Some(Duration::from_secs(5)));
            }
            Err(CompressionError::Cancelled) => {
                debug("résultat : annulé");
                window.finish(i18n::tr(language, "progress.cancelled"), "dim-label", Some(Duration::from_millis(1500)));
            }
            Err(CompressionError::Failed(error)) => {
                self.record(&error.0);
                window.finish(&error.0, "error", None);
            }
        }
    }

    /// Ouvre l'écran « Redimensionner » sur ces images, avec l'aperçu de la première.
    fn open_editor(self: &Rc<Self>, action: Action, files: Vec<PathBuf>, preview: Preview) {
        debug(&format!("éditeur : {} pour {} fichier(s)", action.id, files.len()));
        self.hide_wheel();
        let previous = self.editor.borrow_mut().take();
        if let Some(previous) = previous {
            previous.close();
        }
        let editor = ResizeWindow::open(
            &self.application,
            self.language(),
            &files.clone(),
            preview,
            glib::clone!(
                #[weak(rename_to = app)]
                self,
                move |edit: Edit, plan: Plan| {
                    let size = format!("{}x{}", plan.width, plan.height);
                    app.convert(action.clone(), None, Some(edit), Some(size), files.clone(), Outcome::Editor);
                }
            ),
        );
        *self.editor.borrow_mut() = Some(editor);
    }

    /// Garde le résultat pour le menu de l'icône.
    fn record(&self, message: &str) {
        debug(&format!("résultat : {message}"));
        *self.last_result.borrow_mut() = Some(message.to_owned());
        self.refresh_tray();
    }

    /// Affiche le résultat au centre du camembert, le garde pour le menu, puis referme.
    fn finish(self: &Rc<Self>, state: State, message: String) {
        self.record(&message);
        self.wheel.show_status(state, &message);
        glib::timeout_add_local_once(
            Duration::from_millis(1200),
            glib::clone!(
                #[weak(rename_to = app)]
                self,
                move || app.hide_wheel()
            ),
        );
    }
}

/// Secondes depuis 1970.
fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// Journal de diagnostic sur la sortie d'erreur, avec `BERGAMOTE_DEBUG=1`.
fn debug(message: &str) {
    if std::env::var_os("BERGAMOTE_DEBUG").is_some() {
        eprintln!("bergamote: {message}");
    }
}
