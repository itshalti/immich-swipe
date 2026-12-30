mod demo;
use immich_swipe::i18n::{decimal, tr};
mod media;
mod panel;
mod session;
mod theme;
use gtk::{
    Align, Box as Row, Button, Label,
    Orientation::{Horizontal, Vertical},
    gdk, glib,
    prelude::*,
};
use immich_swipe::storage::Login;
use session::{Action, Event, MediaKind, Mode};
use std::time::Duration;

fn main() -> glib::ExitCode {
    let mode = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => Mode::Normal,
        [flag] if flag == "--read-only" => Mode::ReadOnly,
        [flag] if flag == "--demo" => Mode::Demo,
        _ => {
            eprintln!("{}", tr("usage"));
            return glib::ExitCode::FAILURE;
        }
    };
    let app = gtk::Application::builder()
        .application_id(match mode {
            Mode::ReadOnly => "io.github.itshalti.ImmichSwipe.ReadOnly",
            Mode::Demo => "io.github.itshalti.ImmichSwipe.Demo",
            Mode::Normal => "io.github.itshalti.ImmichSwipe",
        })
        .build();
    app.connect_activate(move |app| build(app, mode));
    app.run_with_args(&["immich-swipe"])
}
fn label(text: &str, class: &str) -> Label {
    let l = Label::new(Some(text));
    l.add_css_class(class);
    l.set_wrap(true);
    l
}
fn button(text: &str, class: &str) -> Button {
    let b = Button::with_label(text);
    b.add_css_class(class);
    b
}
fn wordmark() -> Row {
    let row = Row::new(Horizontal, 8);
    if let Ok(pixbuf) =
        gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(include_bytes!("mark.svg")))
    {
        let icon = gtk::Image::from_paintable(Some(&gdk::Texture::for_pixbuf(&pixbuf)));
        icon.set_pixel_size(32);
        row.append(&icon);
    }
    let name = label("Immich Swipe", "brand");
    name.set_wrap(false);
    row.append(&name);
    row
}

fn decision(text: &str, key: &str, class: &str) -> Button {
    let b = Button::new();
    b.add_css_class(class);
    b.update_property(&[
        gtk::accessible::Property::Label(text),
        gtk::accessible::Property::KeyShortcuts(match key {
            "←" => "ArrowLeft",
            "→" => "ArrowRight",
            "↑" => "ArrowUp",
            "Ctrl+Z" => "Control+Z",
            _ => key,
        }),
    ]);
    let row = Row::new(Horizontal, 12);
    row.set_halign(Align::Center);
    let cap = label(key, "keycap");
    cap.set_wrap(false);
    row.append(&Label::new(Some(text)));
    if key == "←" {
        row.prepend(&cap);
    } else {
        row.append(&cap);
    }
    b.set_child(Some(&row));
    b
}
fn toggle_mute(stream: &gtk::MediaStream) {
    if stream.is_muted() || stream.volume() == 0.0 {
        if stream.volume() == 0.0 {
            stream.set_volume(1.0);
        }
        stream.set_muted(false);
    } else {
        // GTK media controls also zero the volume when the mute icon changes.
        let volume = stream.volume();
        stream.set_muted(true);
        stream.set_volume(volume);
    }
}

fn at_end(stream: &gtk::MediaStream) -> bool {
    stream.is_ended()
        || (!stream.is_playing()
            && stream.duration() > 0
            && stream.timestamp() >= stream.duration().saturating_sub(2_000))
}

fn toggle_playback(stream: &gtk::MediaStream) {
    if at_end(stream) {
        // Reopen the local playback file to clear the backend’s end-of-stream state.
        if let Some(media) = stream.downcast_ref::<gtk::MediaFile>()
            && let Some(file) = media.file()
        {
            media.clear();
            media.set_file(Some(&file));
        } else {
            stream.seek(0);
        }
        stream.play();
    } else if stream.is_playing() {
        stream.pause();
    } else {
        stream.play();
    }
}

fn hold_last_frame(stream: &gtk::MediaFile) {
    stream.connect_ended_notify(|media| {
        if !media.is_ended() || !media.is_seekable() || media.duration() <= 0 {
            return;
        }
        // The GTK backend rewinds on EOS. Seek after its state transition.
        let weak = media.downgrade();
        glib::idle_add_local_once(move || {
            if let Some(media) = weak.upgrade()
                && media.is_ended()
                && !media.is_playing()
            {
                media.seek((media.duration() - 1_000).max(0));
            }
        });
    });
}
fn build(app: &gtk::Application, mode: Mode) {
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }
    let (tx, rx) = session::start(mode);
    build_ui(app, tx, rx, mode);
}
fn build_ui(
    app: &gtk::Application,
    tx: std::sync::mpsc::Sender<Action>,
    rx: std::sync::mpsc::Receiver<Event>,
    mode: Mode,
) {
    let read_only = mode == Mode::ReadOnly;
    let demo = mode == Mode::Demo;
    let [login_theme, review_theme] = theme::controls(glib::user_config_dir().join("immich-swipe"));
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title(if demo {
            tr("demo_title")
        } else if read_only {
            tr("readonly_title")
        } else {
            "Immich Swipe"
        })
        .default_width(980)
        .default_height(740)
        .build();
    let pages = gtk::Stack::new();
    pages.set_hhomogeneous(false);
    pages.set_vhomogeneous(false);
    let login = Row::new(Vertical, 16);
    login.set_halign(Align::Center);
    login.set_valign(Align::Center);
    login.add_css_class("card");
    let header = Row::new(Horizontal, 8);
    header.add_css_class("toolbar-row");
    header.append(&wordmark());
    login_theme.set_hexpand(true);
    login_theme.set_halign(Align::End);
    header.append(&login_theme);
    login.append(&header);
    let intro = Row::new(Vertical, 4);
    intro.set_margin_top(8);
    for l in [label(tr("login"), "heading"), label(tr("intro"), "muted")] {
        l.set_xalign(0.);
        intro.append(&l);
    }
    login.append(&intro);
    let url = gtk::Entry::builder()
        .placeholder_text("https://photos.example.com")
        .build();
    let key = gtk::PasswordEntry::builder()
        .placeholder_text(tr("api_key"))
        .show_peek_icon(true)
        .build();
    login.append(&url);
    login.append(&key);
    login.append(&label(
        if read_only {
            tr("read_only")
        } else {
            tr("access")
        },
        "muted",
    ));
    let connect = button(tr("connect"), "keep");
    login.append(&connect);
    let message = label(tr("security"), "warning");
    login.append(&message);
    let scroll = gtk::ScrolledWindow::builder().child(&login).build();
    pages.add_named(&scroll, Some("login"));
    let loading = Row::new(Vertical, 16);
    loading.set_halign(Align::Center);
    loading.set_valign(Align::Center);
    loading.set_size_request(300, -1);
    let progress = gtk::ProgressBar::new();
    let amount = label(tr("busy"), "muted");
    let cancel = button(tr("cancel"), "plain");
    let pending = std::rc::Rc::new(std::cell::RefCell::new(None::<std::sync::mpsc::Sender<()>>));
    cancel.connect_clicked({
        let pending = pending.clone();
        move |b| {
            if let Some(tx) = pending.borrow_mut().take() {
                let _ = tx.send(());
            }
            b.set_sensitive(false);
            b.set_label(tr("cancelling"));
        }
    });
    let mark = wordmark();
    mark.set_halign(Align::Center);
    loading.append(&mark);
    loading.append(&amount);
    loading.append(&progress);
    loading.append(&cancel);
    pages.add_named(&loading, Some("loading"));
    let review = Row::new(Vertical, 12);
    for side in ["margin-top", "margin-bottom", "margin-start", "margin-end"] {
        review.set_property(side, 20i32)
    }
    let top = Row::new(Horizontal, 4);
    top.add_css_class("toolbar-row");
    top.append(&wordmark());
    let name = Label::new(None);
    name.set_hexpand(true);
    name.add_css_class("filename");
    name.set_margin_start(12);
    name.set_margin_end(12);
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    top.append(&name);
    let filters = button(tr("filters"), "plain");
    let stats = button(tr("stats"), "plain");
    top.append(&filters);
    top.append(&stats);
    let change = button(
        if demo {
            tr("restart")
        } else {
            tr("connection")
        },
        "plain",
    );
    top.append(&change);
    top.append(&review_theme);
    review.append(&top);
    let count = gtk::ProgressBar::new();
    let figures = label("", "figure");
    figures.set_hexpand(true);
    figures.set_xalign(0.);
    let mode_label = label(
        if demo {
            tr("demo_hint")
        } else if read_only {
            tr("readonly_hint")
        } else {
            tr("hint")
        },
        "muted",
    );
    if !demo && !read_only {
        mode_label.add_css_class("success");
    }
    mode_label.set_xalign(1.);
    let meta = Row::new(Horizontal, 16);
    meta.append(&figures);
    meta.append(&mode_label);
    let stage = gtk::Stack::new();
    stage.set_vexpand(true);
    stage.add_css_class("stage");
    stage.set_overflow(gtk::Overflow::Hidden);
    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::Contain);
    let video = gtk::Video::new();
    video.set_autoplay(true);
    media::hide_duplicate_play(video.upcast_ref());
    let media = std::rc::Rc::new(std::cell::RefCell::new(None));
    let save_media = media::save_button(&window, &video, &name, media.clone());
    top.insert_child_after(&save_media, Some(&name));
    let empty = label(tr("busy"), "muted");
    stage.add_named(&picture, Some("picture"));
    stage.add_named(&video, Some("video"));
    stage.add_named(&empty, Some("empty"));
    let finish = Row::new(Vertical, 16);
    finish.set_halign(Align::Center);
    finish.set_valign(Align::Center);
    let summary = label("", "figure");
    summary.set_justify(gtk::Justification::Center);
    let again = button(tr("change"), "keep");
    again.set_halign(Align::Center);
    again.connect_clicked({
        let filters = filters.clone();
        move |_| filters.emit_clicked()
    });
    finish.append(&label(tr("done"), "heading"));
    finish.append(&summary);
    finish.append(&again);
    stage.add_named(&finish, Some("finish"));
    review.append(&stage);
    let progress_area = Row::new(Vertical, 8);
    progress_area.append(&meta);
    progress_area.append(&count);
    review.append(&progress_area);
    let status = label("", "muted");
    status.set_visible(false);
    status.connect_label_notify(|s| s.set_visible(!s.label().is_empty()));
    review.append(&status);
    let actions = Row::new(Horizontal, 12);
    actions.set_halign(Align::Center);
    actions.set_margin_top(4);
    let trash = decision(tr("trash"), "←", "trash");
    let undo = decision(tr("undo"), "Ctrl+Z", "plain");
    let keep = decision(tr("keep"), "→", "keep");
    let retry = button(tr("retry"), "plain");
    let skip = decision(tr("skip"), "↑", "plain");
    for b in [&trash, &undo, &skip, &retry, &keep] {
        actions.append(b)
    }
    review.append(&actions);
    pages.add_named(&review, Some("review"));
    window.set_child(Some(&pages));
    if demo {
        pages.set_visible_child_name("loading");
    }
    login.set_sensitive(false);
    connect.connect_clicked({
        let (url, key, login, tx, message) = (
            url.clone(),
            key.clone(),
            login.clone(),
            tx.clone(),
            message.clone(),
        );
        move |_| {
            login.set_sensitive(false);
            message.set_text(tr("connecting"));
            let _ = tx.send(Action::Connect(Login {
                address: url.text().trim().into(),
                key: key.text().trim().into(),
            }));
        }
    });
    key.connect_activate({
        let b = connect.clone();
        move |_| b.emit_clicked()
    });
    url.connect_changed({
        let key = key.clone();
        move |_| key.set_text("")
    });
    for (b, action) in [
        (&trash, Action::Trash),
        (&keep, Action::Keep),
        (&undo, Action::Undo),
        (&retry, Action::Retry),
        (&skip, Action::Skip),
    ] {
        let (tx, review, status) = (tx.clone(), review.downgrade(), status.clone());
        b.connect_clicked(move |b| {
            let Some(review) = review.upgrade() else {
                return;
            };
            if !b.is_sensitive() || !b.is_visible() {
                return;
            }
            review.set_sensitive(false);
            status.set_text(tr("working"));
            let _ = tx.send(match action {
                Action::Trash => Action::Trash,
                Action::Undo => Action::Undo,
                Action::Retry => Action::Retry,
                Action::Skip => Action::Skip,
                _ => Action::Keep,
            });
        });
    }
    let snapshot = std::rc::Rc::new(std::cell::RefCell::new(None));
    for (control, show_stats) in [(&filters, false), (&stats, true)] {
        let (snapshot, tx) = (snapshot.clone(), tx.clone());
        let (window, review) = (window.downgrade(), review.downgrade());
        let (status, video) = (status.clone(), video.clone());
        control.connect_clicked(move |_| {
            let (Some(parent), Some(review)) = (window.upgrade(), review.upgrade()) else {
                return;
            };
            let snapshot = snapshot.borrow();
            let Some(data) = snapshot.as_ref() else {
                return;
            };
            if let Some(stream) = video.media_stream() {
                stream.pause()
            }
            let (tx, status) = (tx.clone(), status.clone());
            let submit = move |action| {
                review.set_sensitive(false);
                status.set_text(tr("working"));
                let _ = tx.send(action);
            };
            if show_stats {
                panel::stats(&parent, data, submit)
            } else {
                panel::filters(&parent, data, submit)
            }
        });
    }
    change.connect_clicked({
        let media = media.clone();
        let preview = picture.clone();
        let filename = name.clone();
        let (pages, video, key, login, message) = (
            pages.downgrade(),
            video.clone(),
            key.clone(),
            login.clone(),
            message.clone(),
        );
        move |_| {
            if let Some(p) = pages.upgrade() {
                video.set_media_stream(None::<&gtk::MediaStream>);
                preview.set_paintable(None::<&gdk::Paintable>);
                media.borrow_mut().take();
                filename.set_text("");
                key.set_text("");
                message.set_text(tr("security"));
                login.set_sensitive(!demo);
                p.set_visible_child_name(if demo { "loading" } else { "login" });
                let _ = tx.send(Action::Disconnect);
            }
        }
    });
    let drag = gtk::GestureDrag::new();
    drag.connect_drag_end({
        let (keep, trash, stage) = (keep.clone(), trash.clone(), stage.downgrade());
        move |g, x, y| {
            if x.abs() < 100. || x.abs() < y.abs() * 1.5 {
                return;
            }
            if let (Some(s), Some((_, sy))) = (stage.upgrade(), g.start_point()) {
                if sy > f64::from(s.height() - 90) {
                    return;
                }
                if x < 0. {
                    trash.emit_clicked()
                } else {
                    keep.emit_clicked()
                }
            }
        }
    });
    stage.add_controller(drag);
    let keys = gtk::EventControllerKey::new();
    let held = std::rc::Rc::new(std::cell::Cell::new(None));
    keys.connect_key_released({
        let held = held.clone();
        move |_, k, _, _| {
            if held.get() == Some(k) {
                held.set(None);
            }
        }
    });
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed({
        let skip = skip.clone();
        let (keep, trash, undo, video, review) = (
            keep.clone(),
            trash.clone(),
            undo.clone(),
            video.clone(),
            review.clone(),
        );
        move |_, k, _, mods| {
            use glib::Propagation::*;
            if matches!(k, gdk::Key::Left | gdk::Key::Right | gdk::Key::Up)
                && review.is_mapped()
                && (held.replace(Some(k)) == Some(k)
                    || mods.intersects(gtk::accelerator_get_default_mod_mask()))
            {
                return Stop;
            }
            if !review.is_mapped() || !review.is_sensitive() {
                return Proceed;
            }
            match k {
                gdk::Key::Left => trash.emit_clicked(),
                gdk::Key::Up => skip.emit_clicked(),
                gdk::Key::Right => keep.emit_clicked(),
                gdk::Key::z if mods.contains(gdk::ModifierType::CONTROL_MASK) => {
                    undo.emit_clicked()
                }
                gdk::Key::space | gdk::Key::m | gdk::Key::M => {
                    if let Some(stream) = video.media_stream() {
                        if k != gdk::Key::space {
                            toggle_mute(&stream)
                        } else {
                            toggle_playback(&stream)
                        }
                    }
                }
                _ => return Proceed,
            }
            Stop
        }
    });
    window.add_controller(keys);
    let weak = window.downgrade();
    glib::timeout_add_local(Duration::from_millis(32), move || {
        if weak.upgrade().is_none() {
            return glib::ControlFlow::Break;
        }
        while let Ok(event) = rx.try_recv() {
            match event {
                Event::Saved(saved) => {
                    login.set_sensitive(true);
                    if let Some(saved) = saved {
                        url.set_text(&saved.address);
                        key.set_text(&saved.key);
                        connect.emit_clicked();
                    }
                }
                Event::LoginError(e) => {
                    login.set_sensitive(true);
                    message.set_text(tr(e));
                }
                Event::Loading => {
                    save_media.set_visible(false);
                    key.set_text("");
                    pages.set_visible_child_name("loading");
                    amount.set_text(tr("busy"));
                    progress.set_fraction(0.);
                    cancel.set_sensitive(false);
                    cancel.set_label(tr("cancel"));
                    review.set_sensitive(false);
                    video.set_media_stream(None::<&gtk::MediaStream>);
                    picture.set_paintable(None::<&gdk::Paintable>);
                    media.borrow_mut().take();
                    stage.set_visible_child_name("empty");
                    empty.set_text(tr("busy"));
                    status.set_text("");
                }
                Event::Transfer(tx) => {
                    pending.replace(Some(tx));
                    cancel.set_sensitive(true);
                }
                Event::Progress(bytes, total) => {
                    let mib = decimal(bytes as f64 / 1048576., 1);
                    if let Some(size) = total.filter(|s| *s > 0) {
                        progress.set_fraction((bytes as f64 / size as f64).min(1.));
                        amount.set_text(&format!(
                            "{mib} / {} {}",
                            decimal(size as f64 / 1048576., 1),
                            tr("mib")
                        ));
                    } else {
                        progress.pulse();
                        amount.set_text(&format!("{mib} {}", tr("mib")));
                    }
                }
                Event::Summary(data) => {
                    let s = data.batch;
                    let reviewed = s.reviewed();
                    let total = reviewed + data.remaining as u64;
                    count.set_fraction(reviewed as f64 / total.max(1) as f64);
                    figures.set_text(
                        &tr("progress")
                            .replace("{reviewed}", &reviewed.to_string())
                            .replace("{left}", &data.remaining.to_string()),
                    );
                    summary.set_text(&if reviewed == 0 {
                        tr("empty").to_owned()
                    } else {
                        tr("summary")
                            .replace("{reviewed}", &reviewed.to_string())
                            .replace("{kept}", &s.kept.to_string())
                            .replace("{skipped}", &s.skipped.to_string())
                            .replace("{trashed}", &s.trashed.to_string())
                            .replace("{volume}", &s.volume())
                    });
                    snapshot.replace(Some(*data));
                }
                Event::Failed(e) => {
                    mode_label.set_visible(demo || read_only);
                    status.add_css_class("warning");
                    status.set_text(tr(e));
                    review.set_sensitive(true);
                    if e == immich_swipe::history::RECONNECT {
                        for control in [
                            &keep, &trash, &skip, &undo, &retry, &filters, &stats, &again,
                        ] {
                            control.set_sensitive(false);
                        }
                    }
                    if e == immich_swipe::immich::BLOCKED {
                        trash.set_sensitive(false);
                        retry.set_visible(true)
                    }
                }
                Event::Ready {
                    item,
                    remaining,
                    undo: can_undo,
                    safe,
                    saved,
                } => {
                    pending.borrow_mut().take();
                    pages.set_visible_child_name("review");
                    mode_label.set_visible(true);
                    status.remove_css_class("warning");
                    review.set_sensitive(true);
                    for control in [&skip, &retry, &filters, &stats, &again] {
                        control.set_sensitive(true);
                    }
                    undo.set_sensitive(can_undo);
                    let mut ready = false;
                    save_media.set_visible(false);
                    let mut note = if safe { "" } else { tr("block") };
                    match item {
                        None => {
                            name.set_text("");
                            stage.set_visible_child_name("finish");
                        }
                        Some((title, kind, result)) => {
                            name.set_text(&title);
                            match result {
                                Err(e) => empty.set_text(tr(e)),
                                Ok(file) => {
                                    if matches!(kind, MediaKind::Video) {
                                        let stream = gtk::MediaFile::new();
                                        let controls = (
                                            trash.clone(),
                                            keep.clone(),
                                            retry.clone(),
                                            skip.clone(),
                                            status.clone(),
                                        );
                                        let current = video.downgrade();
                                        stream.connect_error_notify(move |s| {
                                            if s.error().is_some()
                                                && current
                                                    .upgrade()
                                                    .and_then(|v| v.media_stream())
                                                    .as_ref()
                                                    == Some(s.upcast_ref())
                                            {
                                                controls.0.set_sensitive(false);
                                                controls.1.set_sensitive(false);
                                                controls.2.set_visible(true);
                                                controls.3.set_visible(true);
                                                controls.4.set_text(tr("video_error"));
                                            }
                                        });
                                        stream.set_muted(false);
                                        stream.set_loop(false);
                                        hold_last_frame(&stream);
                                        video.set_media_stream(Some(&stream));
                                        stream.set_filename(Some(file.path()));
                                        stage.set_visible_child_name("video");
                                        stream.play();
                                        note = if safe { tr("video_hint") } else { tr("block") };
                                        ready = stream.error().is_none();
                                        if !ready {
                                            note = tr("video_error");
                                        }
                                    } else if let Ok(texture) = gdk::Texture::from_file(
                                        &gtk::gio::File::for_path(file.path()),
                                    ) {
                                        picture.set_paintable(Some(&texture));
                                        stage.set_visible_child_name("picture");
                                        ready = true;
                                    } else {
                                        empty.set_text(tr("image_error"))
                                    }
                                    media::configure(&save_media, &kind);
                                    save_media
                                        .set_visible(ready || matches!(kind, MediaKind::Video));
                                    media.replace(Some((kind, file)));
                                }
                            }
                        }
                    }
                    keep.set_sensitive(ready);
                    trash.set_sensitive(ready && safe && !read_only);
                    retry.set_visible(remaining > 0 && (!ready || (!safe && !read_only)));
                    skip.set_visible(remaining > 0);
                    keep.set_visible(remaining > 0);
                    trash.set_visible(remaining > 0);
                    if remaining == 0 {
                        status.set_text(if can_undo {
                            tr("undo_last")
                        } else {
                            tr("choose")
                        });
                    } else if demo || read_only {
                        status.set_text("");
                    } else if saved {
                        status.set_text(note)
                    } else if safe && note.is_empty() {
                        status.set_text(tr("unsaved"))
                    } else if safe {
                        status.set_text(&format!("{}\n{note}", tr("unsaved")))
                    } else {
                        status.set_text(&format!("{}  ·  {}", tr("unsaved"), tr("disabled")))
                    }
                }
            }
        }
        glib::ControlFlow::Continue
    });
    window.present();
}

#[cfg(test)]
mod ui_tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn button_in(w: &gtk::Widget, text: &str) -> Option<Button> {
        if let Some(b) = w.downcast_ref::<Button>()
            && (b.label().is_some_and(|s| s == text)
                || b.child().is_some_and(|row| {
                    row.observe_children()
                        .iter::<glib::Object>()
                        .flatten()
                        .filter_map(|obj| obj.downcast::<Label>().ok())
                        .any(|l| l.label() == text)
                }))
        {
            return Some(b.clone());
        }
        let mut child = w.first_child();
        while let Some(c) = child {
            if let Some(b) = button_in(&c, text) {
                return Some(b);
            }
            child = c.next_sibling();
        }
        None
    }
    fn shows(w: &gtk::Widget, text: &str) -> bool {
        if !w.is_mapped() {
            return false;
        }
        if let Some(l) = w.downcast_ref::<Label>() {
            return l.label() == text;
        }
        let mut child = w.first_child();
        while let Some(c) = child {
            if shows(&c, text) {
                return true;
            }
            child = c.next_sibling();
        }
        false
    }
    fn pump() {
        let context = glib::MainContext::default();
        for _ in 0..15 {
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    #[ignore = "requires a GTK display"]
    fn review_controls() {
        gtk::init().unwrap();
        let app = gtk::Application::builder()
            .application_id("io.github.itshalti.ImmichSwipe.Test")
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gtk::gio::Cancellable>).unwrap();
        let (send, events) = channel();
        let (actions, recv) = channel();
        build_ui(&app, actions, events, Mode::Normal);
        let win = app.active_window().unwrap();
        let get = |s| button_in(win.upcast_ref(), s).unwrap();
        send.send(Event::Saved(None)).unwrap();
        pump();
        get(tr("connect")).emit_clicked();
        assert!(matches!(recv.try_recv(), Ok(Action::Connect(_))));
        let ready = |safe| {
            let f = tempfile::NamedTempFile::new().unwrap();
            let pix =
                gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 32, 32)
                    .unwrap();
            pix.fill(0x3498dbff);
            pix.savev(f.path(), "png", &[]).unwrap();
            send.send(Event::Loading).unwrap();
            send.send(Event::Ready {
                item: Some(("Sample".into(), MediaKind::Preview, Ok(f))),
                remaining: 2,
                undo: true,
                safe,
                saved: true,
            })
            .unwrap();
            pump();
        };
        let (cancel, wait) = channel();
        send.send(Event::Loading).unwrap();
        send.send(Event::Transfer(cancel)).unwrap();
        send.send(Event::Progress(128, Some(512))).unwrap();
        pump();
        get(tr("cancel")).emit_clicked();
        assert!(wait.try_recv().is_ok());
        send.send(Event::Ready {
            item: Some(("Sample".into(), MediaKind::Preview, Err("cancelled"))),
            remaining: 1,
            undo: false,
            safe: true,
            saved: true,
        })
        .unwrap();
        pump();
        assert!(!get(tr("trash")).is_sensitive() && !get(tr("keep")).is_sensitive());
        get(tr("retry")).emit_clicked();
        assert!(matches!(recv.try_recv(), Ok(Action::Retry)));
        ready(false);
        assert!(shows(win.upcast_ref(), tr("hint")));
        assert!(shows(win.upcast_ref(), "Ctrl+Z"));
        assert!(!get(tr("trash")).is_sensitive());
        get(tr("trash")).emit_clicked();
        assert!(recv.try_recv().is_err());
        assert!(get(tr("keep")).is_sensitive());
        get(tr("keep")).emit_clicked();
        get(tr("keep")).emit_clicked();
        assert!(matches!(recv.try_recv(), Ok(Action::Keep)));
        assert!(recv.try_recv().is_err());
        ready(true);
        get(tr("trash")).emit_clicked();
        assert!(matches!(recv.try_recv(), Ok(Action::Trash)));
        send.send(Event::Loading).unwrap();
        send.send(Event::Ready {
            item: None,
            remaining: 0,
            undo: true,
            safe: true,
            saved: true,
        })
        .unwrap();
        pump();
        get(tr("undo")).emit_clicked();
        assert!(matches!(recv.try_recv(), Ok(Action::Undo)));
        if let Some(path) = std::env::var_os("IMMICH_SWIPE_TEST_VIDEO") {
            fn find_video(w: &gtk::Widget) -> Option<gtk::Video> {
                if let Some(v) = w.downcast_ref::<gtk::Video>() {
                    return Some(v.clone());
                }
                let mut child = w.first_child();
                while let Some(c) = child {
                    if let Some(v) = find_video(&c) {
                        return Some(v);
                    }
                    child = c.next_sibling();
                }
                None
            }
            let f = tempfile::NamedTempFile::new().unwrap();
            std::fs::copy(path, f.path()).unwrap();
            send.send(Event::Loading).unwrap();
            send.send(Event::Ready {
                item: Some(("Video".into(), MediaKind::Video, Ok(f))),
                remaining: 1,
                undo: false,
                safe: true,
                saved: false,
            })
            .unwrap();
            pump();
            let stream = find_video(win.upcast_ref())
                .unwrap()
                .media_stream()
                .unwrap();
            for _ in 0..50 {
                if stream.timestamp() > 0 || stream.error().is_some() {
                    break;
                }
                pump();
            }
            assert!(stream.error().is_none(), "{:?}", stream.error());
            assert!(stream.timestamp() > 0 && !stream.is_muted());
            assert!(shows(
                win.upcast_ref(),
                &format!("{}\n{}", tr("unsaved"), tr("video_hint"))
            ));
            stream.set_volume(0.375);
            toggle_mute(&stream);
            pump();
            assert!(stream.is_muted());
            toggle_mute(&stream);
            pump();
            assert!(!stream.is_muted());
            assert!((stream.volume() - 0.375).abs() < 0.001);
            stream.pause();
            assert!(!stream.is_playing());
            stream.play();
            for _ in 0..60 {
                if at_end(&stream) {
                    break;
                }
                pump();
            }
            pump();
            assert!(at_end(&stream));
            assert!(stream.timestamp() >= stream.duration() - 50_000);
            assert!(recv.try_recv().is_err());
            toggle_playback(&stream);
            for _ in 0..20 {
                pump();
                if stream.is_playing()
                    && stream.timestamp() > 0
                    && stream.timestamp() < stream.duration() / 2
                {
                    break;
                }
            }
            assert!(
                stream.is_playing()
                    && stream.timestamp() > 0
                    && stream.timestamp() < stream.duration() / 2
            );
            assert!(recv.try_recv().is_err());
            eprintln!("Video advanced, paused, resumed and ended without a decision.");
        }
        send.send(Event::Failed(immich_swipe::history::RECONNECT))
            .unwrap();
        pump();
        assert!(!shows(win.upcast_ref(), tr("hint")));
        assert!(shows(win.upcast_ref(), tr("reconnect")));
        assert!(!get(tr("trash")).is_sensitive());
        win.close();
        pump();
        let (actions, events) = session::start(Mode::Demo);
        build_ui(&app, actions, events, Mode::Demo);
        let demo = app.active_window().unwrap();
        let control = |s| button_in(demo.upcast_ref(), s).unwrap();
        let wait_for_card = || {
            for _ in 0..30 {
                pump();
                if control(tr("keep")).is_mapped() && control(tr("keep")).is_sensitive() {
                    return;
                }
            }
            panic!("Demo did not open a card")
        };
        wait_for_card();
        assert!(shows(demo.upcast_ref(), tr("demo_hint")));
        assert!(!shows(demo.upcast_ref(), tr("hint")));
        assert!(!control(tr("connect")).is_mapped());
        assert!(!control(tr("undo")).is_sensitive());
        control(tr("trash")).emit_clicked();
        wait_for_card();
        assert!(control(tr("undo")).is_sensitive());
        control(tr("undo")).emit_clicked();
        wait_for_card();
        assert!(!control(tr("undo")).is_sensitive());
        control(tr("keep")).emit_clicked();
        wait_for_card();
        let open = |button, title| {
            control(tr(button)).emit_clicked();
            pump();
            let dialog = gtk::Window::list_toplevels()
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Window>().ok())
                .find(|w| w.is_visible() && w.title().as_deref() == Some(tr(title)))
                .unwrap();
            assert!(dialog.width() <= 980 && dialog.height() <= 740);
            dialog
        };
        let stats = open("stats", "statistics");
        assert!(
            !button_in(stats.upcast_ref(), tr("reset"))
                .unwrap()
                .is_sensitive()
        );
        stats.close();
        pump();
        let filters = open("filters", "filters");
        button_in(filters.upcast_ref(), tr("clear"))
            .unwrap()
            .emit_clicked();
        button_in(filters.upcast_ref(), tr("apply"))
            .unwrap()
            .emit_clicked();
        wait_for_card();
        control(tr("restart")).emit_clicked();
        wait_for_card();
        assert!(!control(tr("undo")).is_sensitive());
        demo.close();
        pump();
        let (send, events) = channel();
        let (actions, _recv) = channel();
        build_ui(&app, actions, events, Mode::ReadOnly);
        let ro = app.active_window().unwrap();
        send.send(Event::Loading).unwrap();
        send.send(Event::Ready {
            item: None,
            remaining: 0,
            undo: false,
            safe: false,
            saved: false,
        })
        .unwrap();
        pump();
        assert!(shows(ro.upcast_ref(), tr("readonly_hint")));
        assert!(!shows(ro.upcast_ref(), tr("hint")));
        ro.close();

        let config = tempfile::tempdir().unwrap();
        let path = config.path().join("theme");
        let [login, review] = theme::controls(config.path().into());
        assert!(!path.exists());
        assert_eq!(login.tooltip_text().as_deref(), Some(tr("light_theme")));
        login.emit_clicked();
        assert_eq!(review.tooltip_text().as_deref(), Some(tr("dark_theme")));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "light");
        let [login, review] = theme::controls(config.path().into());
        assert_eq!(login.tooltip_text().as_deref(), Some(tr("dark_theme")));
        review.emit_clicked();
        assert_eq!(login.tooltip_text().as_deref(), Some(tr("light_theme")));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "dark");
        let [blocked, _] = theme::controls(path);
        blocked.emit_clicked();
        assert!(
            blocked
                .tooltip_text()
                .unwrap()
                .contains(tr("theme_unsaved"))
        );
    }
}
