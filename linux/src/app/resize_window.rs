//! L'écran qui s'ouvre quand des images sont lâchées sur « Redimensionner » : un aperçu avec un
//! cadre à tirer pour recadrer, et la largeur et la hauteur finales, liées entre elles. Il se
//! referme une fois les fichiers créés.
//!
//! Où tombe le pointeur, ce que devient le cadre et la taille finale sont décidés par le cœur
//! partagé (`sizing`) : cette fenêtre ne fait que dessiner et transmettre la souris et le clavier.

use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use bergamote_core::i18n::{self, Language};
use bergamote_core::sizing::{self, Edit, Frame, Handle, Plan, Side};
use gtk::prelude::*;
use gtk::{cairo, gdk, glib};

const PREVIEW_WIDTH: i32 = 560;
const PREVIEW_HEIGHT: i32 = 360;
/// Marge autour de l'image, pour que les poignées des bords restent visibles.
const INSET: f64 = 12.0;
/// Distance à laquelle une poignée s'attrape.
const GRIP: f64 = 10.0;

/// La première image déposée, à l'endroit et réduite pour l'affichage, avec sa taille réelle.
pub struct Preview {
    pub pixels: image::RgbaImage,
    pub width: u32,
    pub height: u32,
}

pub struct ResizeWindow {
    window: gtk::Window,
    area: gtk::DrawingArea,
    width: gtk::Entry,
    height: gtk::Entry,
    ratios: Vec<(Option<(u32, u32)>, gtk::ToggleButton)>,
    reset: gtk::Button,
    create: gtk::Button,
    status: gtk::Label,
    /// Ce qui se fige pendant que les fichiers sont créés.
    inputs: Vec<gtk::Widget>,
    /// Taille réelle de l'image de l'aperçu.
    image: (u32, u32),
    edit: Cell<Edit>,
    /// Poignée tenue et cadre au début du geste.
    drag: Cell<Option<(Handle, Frame)>>,
    /// Vrai pendant que la fenêtre écrit elle-même dans les champs.
    refreshing: Cell<bool>,
    busy: Cell<bool>,
    perform: RefCell<Option<Perform>>,
}

/// Ce que « Créer » exécute : les réglages, et ce qu'ils donnent pour l'image de l'aperçu.
type Perform = Box<dyn Fn(Edit, Plan)>;

impl ResizeWindow {
    /// Ouvre l'écran pour ces images. `perform` reçoit les réglages (et ce qu'ils donnent pour
    /// l'image de l'aperçu) quand on valide ; le résultat revient par `finished`.
    pub fn open(application: &gtk::Application, language: Language, files: &[PathBuf], preview: Preview, perform: impl Fn(Edit, Plan) + 'static) -> Rc<Self> {
        let tr = move |key: &'static str| i18n::tr(language, key);
        let count = files.len().to_string();
        let name = files.first().and_then(|file| file.file_name()).map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let title = if files.len() == 1 {
            i18n::format(language, "editor.title_one", &[("name", &name)])
        } else {
            i18n::format(language, "editor.title_many", &[("count", &count)])
        };

        let window = gtk::Window::builder().application(application).title(title).resizable(false).build();
        window.set_icon_name(Some("bergamote"));
        let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
        column.set_margin_top(20);
        column.set_margin_bottom(20);
        column.set_margin_start(20);
        column.set_margin_end(20);

        let area = gtk::DrawingArea::new();
        area.set_content_width(PREVIEW_WIDTH);
        area.set_content_height(PREVIEW_HEIGHT);
        area.set_halign(gtk::Align::Center);
        column.append(&area);

        let hint = if files.len() > 1 { i18n::format(language, "editor.batch", &[("count", &count)]) } else { tr("editor.hint").to_owned() };
        let hint = gtk::Label::new(Some(&hint));
        hint.set_wrap(true);
        hint.set_xalign(0.0);
        hint.set_max_width_chars(70);
        hint.add_css_class("dim-label");
        column.append(&hint);

        let label = |text: &str| {
            let label = gtk::Label::new(Some(text));
            label.set_xalign(0.0);
            label.set_width_request(70);
            label
        };

        // Proportions du cadre : libre, puis celles du cœur.
        let ratio_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        ratio_row.append(&label(tr("editor.frame")));
        let group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        group.add_css_class("linked");
        let mut ratios: Vec<(Option<(u32, u32)>, gtk::ToggleButton)> = Vec::new();
        let choices = std::iter::once((None, tr("editor.free").to_owned())).chain(sizing::RATIOS.iter().map(|[long, short]| (Some((*long, *short)), format!("{long}:{short}"))));
        for (ratio, title) in choices {
            let button = gtk::ToggleButton::with_label(&title);
            if let Some((_, first)) = ratios.first() {
                button.set_group(Some(first));
            }
            button.set_active(ratio.is_none());
            group.append(&button);
            ratios.push((ratio, button));
        }
        ratio_row.append(&group);
        column.append(&ratio_row);

        let entry = || {
            let entry = gtk::Entry::new();
            entry.set_width_chars(7);
            entry.set_max_width_chars(7);
            entry.set_max_length(6);
            gtk::prelude::EditableExt::set_alignment(&entry, 1.0);
            entry.set_input_purpose(gtk::InputPurpose::Digits);
            entry.set_activates_default(true);
            entry
        };
        let (width, height) = (entry(), entry());
        let size_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        size_row.append(&label(tr("editor.width")));
        size_row.append(&width);
        size_row.append(&gtk::Label::new(Some("×")));
        size_row.append(&gtk::Label::new(Some(tr("editor.height"))));
        size_row.append(&height);
        let unit = gtk::Label::new(Some("px"));
        unit.add_css_class("dim-label");
        unit.set_hexpand(true);
        unit.set_xalign(0.0);
        size_row.append(&unit);
        let reset = gtk::Button::with_label(tr("editor.reset"));
        size_row.append(&reset);
        column.append(&size_row);

        column.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let original = i18n::format(language, "editor.original", &[("width", &preview.width.to_string()), ("height", &preview.height.to_string())]);
        let status = gtk::Label::new(Some(&original));
        status.set_xalign(0.0);
        status.set_hexpand(true);
        status.set_ellipsize(gtk::pango::EllipsizeMode::End);
        status.add_css_class("dim-label");
        let cancel = gtk::Button::with_label(tr("editor.cancel"));
        let create = gtk::Button::with_label(tr("editor.create"));
        create.add_css_class("suggested-action");
        bottom.append(&status);
        bottom.append(&cancel);
        bottom.append(&create);
        column.append(&bottom);

        window.set_child(Some(&column));
        window.set_default_widget(Some(&create));

        let editor = Rc::new(Self {
            window,
            area,
            width,
            height,
            ratios,
            reset,
            create,
            status,
            inputs: vec![ratio_row.upcast(), size_row.upcast()],
            image: (preview.width, preview.height),
            edit: Cell::new(Edit::NONE),
            drag: Cell::new(None),
            refreshing: Cell::new(false),
            busy: Cell::new(false),
            perform: RefCell::new(Some(Box::new(perform))),
        });
        editor.connect(surface(&preview.pixels), &cancel);
        editor.refresh(None);
        editor.window.present();
        // Le champ de largeur est prêt à recevoir une taille dès l'ouverture.
        editor.width.grab_focus();
        editor
    }

    fn connect(self: &Rc<Self>, picture: Option<cairo::ImageSurface>, cancel: &gtk::Button) {
        self.area.set_draw_func(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_, context, width, height| editor.draw(context, picture.as_ref(), f64::from(width), f64::from(height))
        ));

        let gesture = gtk::GestureDrag::new();
        gesture.connect_drag_begin(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_, x, y| {
                let frame = editor.edit.get().frame;
                editor.drag.set(if editor.busy.get() { None } else { editor.handle_at(x, y).map(|handle| (handle, frame)) });
            }
        ));
        gesture.connect_drag_update(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_, dx, dy| {
                let Some((handle, start)) = editor.drag.get() else { return };
                let (_, _, width, height) = editor.image_area();
                let mut edit = editor.edit.get();
                edit.frame = sizing::drag(editor.image.0, editor.image.1, start, handle, dx / width, dy / height, edit.ratio);
                editor.edit.set(edit);
                editor.refresh(None);
            }
        ));
        gesture.connect_drag_end(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_, _, _| {
                editor.drag.set(None);
                editor.select_typed_field();
            }
        ));
        self.area.add_controller(gesture);

        // Le curseur annonce ce que l'on attrape.
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_, x, y| {
                let cursor = match editor.handle_at(x, y) {
                    Some(Handle::Move) => Some("move"),
                    Some(Handle::TopLeft | Handle::BottomRight) => Some("nwse-resize"),
                    Some(Handle::TopRight | Handle::BottomLeft) => Some("nesw-resize"),
                    Some(Handle::Top | Handle::Bottom) => Some("ns-resize"),
                    Some(Handle::Left | Handle::Right) => Some("ew-resize"),
                    None => None,
                };
                editor.area.set_cursor_from_name(cursor);
            }
        ));
        self.area.add_controller(motion);

        for (ratio, button) in &self.ratios {
            let ratio = *ratio;
            button.connect_toggled(glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move |button| {
                    if editor.refreshing.get() || !button.is_active() {
                        return;
                    }
                    // Des proportions : le plus grand cadre centré ; « Libre » laisse le cadre où il est.
                    let mut edit = editor.edit.get();
                    edit.ratio = ratio;
                    if let Some(ratio) = ratio {
                        edit.frame = sizing::ratio_frame(editor.image.0, editor.image.1, ratio);
                    }
                    editor.edit.set(edit);
                    editor.refresh(None);
                }
            ));
        }

        for (side, entry) in [(Side::Width, &self.width), (Side::Height, &self.height)] {
            // Ce que l'on tape fixe ce côté, et l'autre champ suit.
            entry.connect_changed(glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move |entry| {
                    if editor.refreshing.get() {
                        return;
                    }
                    let digits: String = entry.text().chars().filter(char::is_ascii_digit).collect();
                    let mut edit = editor.edit.get();
                    edit.side = side;
                    edit.value = digits.parse().unwrap_or(0);
                    editor.edit.set(edit);
                    editor.refresh(Some(side));
                }
            ));
            // En quittant le champ, il affiche la taille finale, ramenée à celle du cadre si elle la dépassait.
            let focus = gtk::EventControllerFocus::new();
            focus.connect_leave(glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move |_| editor.refresh(None)
            ));
            entry.add_controller(focus);
        }

        self.reset.connect_clicked(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_| {
                editor.edit.set(Edit::NONE);
                editor.refresh(None);
            }
        ));
        cancel.connect_clicked(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_| editor.close()
        ));
        self.create.connect_clicked(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_| editor.validate()
        ));
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                if key == gdk::Key::Escape {
                    editor.close();
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
        ));
        self.window.add_controller(keys);
        // La fenêtre fermée, plus rien ne retient ce qu'elle devait exécuter.
        self.window.connect_close_request(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_| {
                editor.perform.borrow_mut().take();
                glib::Propagation::Proceed
            }
        ));
    }

    pub fn close(&self) {
        self.perform.borrow_mut().take();
        self.window.destroy();
    }

    /// Zone gardée et taille finale de l'image de l'aperçu.
    fn plan(&self) -> Option<Plan> {
        sizing::plan(self.image.0, self.image.1, &self.edit.get())
    }

    fn validate(&self) {
        let Some(plan) = self.plan() else { return };
        if self.busy.get() {
            return;
        }
        self.set_busy(true);
        if let Some(perform) = self.perform.borrow().as_ref() {
            perform(self.edit.get(), plan);
        }
    }

    /// Le résultat est connu : il s'affiche, puis l'écran se referme si les fichiers sont créés.
    /// Après un échec, il reste ouvert pour corriger ou annuler.
    pub fn finished(self: &Rc<Self>, created: bool, message: &str) {
        self.status.set_text(message);
        self.status.remove_css_class("dim-label");
        self.status.remove_css_class("success");
        self.status.remove_css_class("error");
        self.status.add_css_class(if created { "success" } else { "error" });
        if !created {
            self.set_busy(false);
            return;
        }
        glib::timeout_add_local_once(
            Duration::from_millis(1200),
            glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move || editor.close()
            ),
        );
    }

    fn set_busy(&self, busy: bool) {
        self.busy.set(busy);
        self.create.set_sensitive(!busy);
        for input in &self.inputs {
            input.set_sensitive(!busy);
        }
    }

    /// Remet les champs, les proportions et l'aperçu d'accord avec les réglages. `editing` : le
    /// champ en cours de saisie, que l'on ne réécrit pas sous les doigts.
    fn refresh(&self, editing: Option<Side>) {
        let Some(plan) = self.plan() else { return };
        self.refreshing.set(true);
        for (side, entry, value) in [(Side::Width, &self.width, plan.width), (Side::Height, &self.height, plan.height)] {
            if editing == Some(side) {
                continue;
            }
            let text = value.to_string();
            if entry.text() != text {
                entry.set_text(&text);
            }
        }
        // Pendant un glisser, attendre le relâchement : sous X11, sélectionner à chaque pas
        // revendique la sélection en rafale, et GTK finit par perdre la sienne.
        if self.drag.get().is_none() && editing.is_none() {
            self.select_typed_field();
        }
        let edit = self.edit.get();
        for (ratio, button) in &self.ratios {
            button.set_active(*ratio == edit.ratio);
        }
        self.reset.set_sensitive(edit != Edit::NONE);
        self.refreshing.set(false);
        self.area.queue_draw();
    }

    /// Le champ où l'on tape (lui ou son texte, que la fenêtre soit active ou non) : la prochaine
    /// frappe remplace la valeur.
    fn select_typed_field(&self) {
        let Some(focused) = gtk::prelude::RootExt::focus(&self.window) else { return };
        for entry in [&self.width, &self.height] {
            if focused == *entry || focused.is_ancestor(entry) {
                entry.select_region(0, -1);
            }
        }
    }

    /// Place de l'image dans l'aperçu : entière et centrée. `(x, y, largeur, hauteur)`.
    fn image_area(&self) -> (f64, f64, f64, f64) {
        let (width, height) = (f64::from(self.area.width().max(1)), f64::from(self.area.height().max(1)));
        let (image_width, image_height) = (f64::from(self.image.0.max(1)), f64::from(self.image.1.max(1)));
        let scale = ((width - INSET * 2.0).max(1.0) / image_width).min((height - INSET * 2.0).max(1.0) / image_height);
        let (fitted_width, fitted_height) = (image_width * scale, image_height * scale);
        ((width - fitted_width) / 2.0, (height - fitted_height) / 2.0, fitted_width, fitted_height)
    }

    fn handle_at(&self, x: f64, y: f64) -> Option<Handle> {
        let (left, top, width, height) = self.image_area();
        sizing::handle_at(self.edit.get().frame, (x - left) / width, (y - top) / height, GRIP / width, GRIP / height)
    }

    fn draw(&self, context: &cairo::Context, picture: Option<&cairo::ImageSurface>, width: f64, height: f64) {
        context.set_source_rgba(0.5, 0.5, 0.5, 0.12);
        context.rectangle(0.0, 0.0, width, height);
        let _ = context.fill();

        let (left, top, image_width, image_height) = self.image_area();
        if let Some(picture) = picture {
            let _ = context.save();
            context.translate(left, top);
            context.scale(image_width / f64::from(picture.width().max(1)), image_height / f64::from(picture.height().max(1)));
            let _ = context.set_source_surface(picture, 0.0, 0.0);
            context.source().set_filter(cairo::Filter::Good);
            let _ = context.paint();
            let _ = context.restore();
        }

        // Ce qui est hors du cadre est assombri.
        let frame = self.edit.get().frame;
        let (x, y, kept_width, kept_height) = (left + frame.x * image_width, top + frame.y * image_height, frame.width * image_width, frame.height * image_height);
        context.set_fill_rule(cairo::FillRule::EvenOdd);
        context.rectangle(left, top, image_width, image_height);
        context.rectangle(x, y, kept_width, kept_height);
        context.set_source_rgba(0.0, 0.0, 0.0, 0.55);
        let _ = context.fill();
        context.set_fill_rule(cairo::FillRule::Winding);

        // Tiers, pour composer.
        context.set_source_rgba(1.0, 1.0, 1.0, 0.35);
        context.set_line_width(0.5);
        for step in [1.0 / 3.0, 2.0 / 3.0] {
            context.move_to(x + kept_width * step, y);
            context.line_to(x + kept_width * step, y + kept_height);
            context.move_to(x, y + kept_height * step);
            context.line_to(x + kept_width, y + kept_height * step);
        }
        let _ = context.stroke();

        context.set_source_rgba(0.0, 0.0, 0.0, 0.5);
        context.set_line_width(1.0);
        context.rectangle(x - 1.0, y - 1.0, kept_width + 2.0, kept_height + 2.0);
        let _ = context.stroke();
        context.set_source_rgb(1.0, 1.0, 1.0);
        context.set_line_width(1.5);
        context.rectangle(x, y, kept_width, kept_height);
        let _ = context.stroke();

        for (column, handle_x) in [x, x + kept_width / 2.0, x + kept_width].into_iter().enumerate() {
            for (row, handle_y) in [y, y + kept_height / 2.0, y + kept_height].into_iter().enumerate() {
                if (column, row) == (1, 1) {
                    continue;
                }
                context.new_sub_path();
                context.arc(handle_x, handle_y, 5.0, 0.0, 2.0 * PI);
                context.set_source_rgb(1.0, 1.0, 1.0);
                let _ = context.fill_preserve();
                context.set_source_rgba(0.0, 0.0, 0.0, 0.45);
                context.set_line_width(1.0);
                let _ = context.stroke();
            }
        }
    }
}

/// L'aperçu sous la forme que cairo dessine : BGRA prémultiplié.
fn surface(pixels: &image::RgbaImage) -> Option<cairo::ImageSurface> {
    let (width, height) = pixels.dimensions();
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, i32::try_from(width).ok()?, i32::try_from(height).ok()?).ok()?;
    let stride = usize::try_from(surface.stride()).ok()?;
    {
        let mut data = surface.data().ok()?;
        for (y, row) in pixels.rows().enumerate() {
            for (x, pixel) in row.enumerate() {
                let [red, green, blue, alpha] = pixel.0;
                let premultiplied = |channel: u8| ((u32::from(channel) * u32::from(alpha) + 127) / 255) as u8;
                let offset = y * stride + x * 4;
                data[offset..offset + 4].copy_from_slice(&[premultiplied(blue), premultiplied(green), premultiplied(red), alpha]);
            }
        }
    }
    Some(surface)
}
