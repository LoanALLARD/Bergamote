//! Une vidéo prend du temps : le camembert s'efface et cette petite fenêtre montre où en est la
//! compression. Elle ne prend pas le clavier : on continue à travailler pendant ce temps. La
//! fermer annule.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bergamote_core::i18n::{self, Language};
use bergamote_core::summary;
use gtk::prelude::*;
use gtk::glib;

pub struct CompressionWindow {
    window: gtk::Window,
    bar: gtk::ProgressBar,
    detail: gtk::Label,
    button: gtk::Button,
    language: Language,
    count: usize,
    started: Instant,
    finished: Cell<bool>,
    /// Partagé avec le fil qui compresse.
    cancelled: Arc<AtomicBool>,
}

impl CompressionWindow {
    pub fn open(application: &gtk::Application, language: Language, files: &[PathBuf]) -> Rc<Self> {
        let count = files.len();
        let name = files.first().and_then(|file| file.file_name()).map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let title = if count == 1 {
            i18n::format(language, "progress.title_one", &[("name", &name)])
        } else {
            i18n::format(language, "progress.title_many", &[("count", &count.to_string())])
        };
        let window = gtk::Window::builder().application(application).title(&title).resizable(false).default_width(380).build();
        window.set_icon_name(Some("bergamote"));
        let column = gtk::Box::new(gtk::Orientation::Vertical, 10);
        column.set_margin_top(16);
        column.set_margin_bottom(16);
        column.set_margin_start(16);
        column.set_margin_end(16);
        column.set_size_request(348, -1);
        let bar = gtk::ProgressBar::new();
        column.append(&bar);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let detail = gtk::Label::new(Some(i18n::tr(language, "progress.preparing")));
        detail.set_xalign(0.0);
        detail.set_hexpand(true);
        detail.set_wrap(true);
        detail.set_max_width_chars(36);
        detail.add_css_class("dim-label");
        let button = gtk::Button::with_label(i18n::tr(language, "progress.cancel"));
        button.set_valign(gtk::Align::Center);
        row.append(&detail);
        row.append(&button);
        column.append(&row);
        window.set_child(Some(&column));

        let progress = Rc::new(Self {
            window,
            bar,
            detail,
            button,
            language,
            count,
            started: Instant::now(),
            finished: Cell::new(false),
            cancelled: Arc::new(AtomicBool::new(false)),
        });
        progress.button.connect_clicked(glib::clone!(
            #[weak]
            progress,
            move |_| progress.window.close()
        ));
        // Fermée pendant le travail : on annule, et la fenêtre reste le temps de le dire.
        progress.window.connect_close_request(glib::clone!(
            #[weak]
            progress,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_| {
                if progress.finished.get() {
                    return glib::Propagation::Proceed;
                }
                progress.cancelled.store(true, Ordering::Relaxed);
                progress.button.set_sensitive(false);
                glib::Propagation::Stop
            }
        ));
        // Sans date d'action de l'utilisateur, le gestionnaire de fenêtres ne lui donne pas le clavier.
        gtk::prelude::WidgetExt::realize(&progress.window);
        if let Some(surface) = progress.window.surface().and_then(|surface| surface.downcast::<gdk_x11::X11Surface>().ok()) {
            surface.set_user_time(0);
        }
        progress.window.set_visible(true);
        progress
    }

    pub fn cancellation(&self) -> Arc<AtomicBool> {
        self.cancelled.clone()
    }

    /// `index` : fichier en cours, à partir de 0 ; `fraction` : part accomplie de l'ensemble.
    pub fn update(&self, index: usize, fraction: f64) {
        if self.finished.get() || fraction < self.bar.fraction() {
            return;
        }
        self.bar.set_fraction(fraction);
        let text = if fraction > 0.0 {
            summary::progress(fraction, self.started.elapsed().as_secs_f64(), self.language)
        } else {
            i18n::tr(self.language, "progress.preparing").to_owned()
        };
        self.detail.set_text(&if self.count > 1 {
            let step = i18n::format(self.language, "progress.step", &[("index", &(index + 1).to_string()), ("count", &self.count.to_string())]);
            format!("{step} · {text}")
        } else {
            text
        });
    }

    /// Affiche le résultat. La fenêtre se referme après `delay`, ou attend qu'on la ferme : une
    /// erreur reste affichée jusqu'à ce qu'on l'ait lue.
    pub fn finish(&self, message: &str, class: &str, delay: Option<Duration>) {
        self.finished.set(true);
        self.bar.set_visible(false);
        self.detail.set_text(message);
        self.detail.remove_css_class("dim-label");
        self.detail.add_css_class(class);
        self.button.set_label(i18n::tr(self.language, "settings.close"));
        self.button.set_sensitive(true);
        // L'app oublie cette compression dès maintenant : la suite ne tient plus qu'à la fenêtre.
        self.button.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self.window,
            move |_| window.close()
        ));
        if let Some(delay) = delay {
            glib::timeout_add_local_once(
                delay,
                glib::clone!(
                    #[weak(rename_to = window)]
                    self.window,
                    move || window.close()
                ),
            );
        }
    }
}
