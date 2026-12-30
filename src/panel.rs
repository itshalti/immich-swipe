use crate::{
    button, label,
    session::{Action, Snapshot},
};
use gtk::{
    Align, Box as Row,
    Orientation::{Horizontal, Vertical},
    prelude::*,
};
use immich_swipe::filters::{Filters, Kind};
use immich_swipe::i18n::tr;

fn panel(parent: &gtk::ApplicationWindow, title: &str) -> (gtk::Window, Row) {
    let body = Row::new(Vertical, 16);
    for side in ["margin-top", "margin-bottom", "margin-start", "margin-end"] {
        body.set_property(side, 24i32);
    }
    let win = gtk::Window::builder()
        .transient_for(parent)
        .destroy_with_parent(true)
        .modal(true)
        .title(title)
        .default_width(530)
        .child(&body)
        .build();
    let keys = gtk::EventControllerKey::new();
    let weak = win.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape
            && let Some(win) = weak.upgrade()
        {
            win.close();
            return gtk::glib::Propagation::Stop;
        }
        gtk::glib::Propagation::Proceed
    });
    win.add_controller(keys);
    (win, body)
}

pub fn filters(
    parent: &gtk::ApplicationWindow,
    data: &Snapshot,
    submit: impl Fn(Action) + 'static,
) {
    let (win, body) = panel(parent, tr("filters"));
    let f = &data.filters;
    let kind = gtk::DropDown::from_strings(&[tr("all_media"), tr("photos"), tr("videos")]);
    kind.set_selected(match f.kind {
        Kind::All => 0,
        Kind::Photo => 1,
        Kind::Video => 2,
    });
    let albums = data.albums.clone().unwrap_or_default();
    let mut names = vec![tr("all_albums")];
    names.extend(albums.iter().map(|a| a.name.as_str()));
    let album = gtk::DropDown::from_strings(&names);
    album.set_enable_search(true);
    album.set_sensitive(!albums.is_empty());
    if let Some(i) = albums.iter().position(|a| Some(&a.id) == f.album.as_ref()) {
        album.set_selected(i as u32 + 1);
    }
    let grid = gtk::Grid::builder()
        .column_spacing(12)
        .row_spacing(12)
        .build();
    let field = |name, hint, value: Option<String>| {
        let entry = gtk::Entry::builder()
            .placeholder_text(hint)
            .width_chars(12)
            .hexpand(true)
            .activates_default(true)
            .build();
        entry.update_property(&[gtk::accessible::Property::Label(name)]);
        if let Some(text) = value {
            entry.set_text(&text);
        }
        entry
    };
    let from = field(tr("from"), tr("date_format"), f.from.map(|d| d.to_string()));
    let through = field(
        tr("through"),
        tr("date_format"),
        f.through.map(|d| d.to_string()),
    );
    let min = field(
        tr("min_mib"),
        tr("min"),
        f.min.map(|n| (n >> 20).to_string()),
    );
    let max = field(
        tr("max_mib"),
        tr("max"),
        f.max.map(|n| (n >> 20).to_string()),
    );
    for (row, title) in [tr("media"), tr("album"), tr("date"), tr("size")]
        .iter()
        .enumerate()
    {
        let heading = label(title, "muted");
        heading.set_wrap(false);
        heading.set_halign(Align::Start);
        grid.attach(&heading, 0, row as i32, 1, 1);
    }
    grid.attach(&kind, 1, 0, 2, 1);
    grid.attach(&album, 1, 1, 2, 1);
    grid.attach(&from, 1, 2, 1, 1);
    grid.attach(&through, 2, 2, 1, 1);
    grid.attach(&min, 1, 3, 1, 1);
    grid.attach(&max, 2, 3, 1, 1);
    body.append(&grid);
    if let Err(message) = data.albums {
        body.append(&label(tr(message), "warning"));
    }
    let exclude = gtk::CheckButton::with_label(tr("exclude"));
    exclude.set_active(f.exclude_favorites);
    body.append(&exclude);
    body.append(&label(tr("limits"), "muted"));
    let error = label("", "warning");
    body.append(&error);
    let actions = Row::new(Horizontal, 12);
    let clear = button(tr("clear"), "plain");
    let apply = button(tr("apply"), "keep");
    apply.set_hexpand(true);
    actions.append(&clear);
    actions.append(&apply);
    body.append(&actions);
    clear.connect_clicked({
        let fields = [from.clone(), through.clone(), min.clone(), max.clone()];
        let (kind, album, exclude, error) =
            (kind.clone(), album.clone(), exclude.clone(), error.clone());
        move |_| {
            kind.set_selected(0);
            album.set_selected(0);
            for entry in &fields {
                entry.set_text("");
            }
            exclude.set_active(false);
            error.set_text("");
        }
    });
    let weak = win.downgrade();
    apply.connect_clicked(move |_| {
        let media = match kind.selected() {
            1 => Kind::Photo,
            2 => Kind::Video,
            _ => Kind::All,
        };
        let id = album
            .selected()
            .checked_sub(1)
            .and_then(|i| albums.get(i as usize))
            .map(|a| a.id.clone());
        match Filters::parse(
            media,
            id,
            (&from.text(), &through.text()),
            (&min.text(), &max.text()),
            exclude.is_active(),
        ) {
            Ok(filters) => {
                if let Some(win) = weak.upgrade() {
                    win.close();
                    submit(Action::Apply(filters));
                }
            }
            Err(message) => error.set_text(tr(message)),
        }
    });
    win.set_default_widget(Some(&apply));
    win.present();
}

pub fn stats(parent: &gtk::ApplicationWindow, data: &Snapshot, submit: impl Fn(Action) + 'static) {
    let (win, body) = panel(parent, tr("statistics"));
    let grid = gtk::Grid::builder()
        .column_spacing(24)
        .row_spacing(12)
        .build();
    for (row, name) in [
        tr("reviewed"),
        tr("kept"),
        tr("skipped"),
        tr("trashed"),
        tr("volume"),
    ]
    .iter()
    .enumerate()
    {
        let heading = label(name, "muted");
        heading.set_wrap(false);
        heading.set_halign(Align::Start);
        grid.attach(&heading, 0, row as i32 + 1, 1, 1);
    }
    for (col, title, s) in [
        (1, tr("selection"), data.batch),
        (2, tr("session"), data.session),
        (3, tr("lifetime"), data.lifetime),
    ] {
        let heading = label(title, "column");
        heading.set_wrap(false);
        heading.set_halign(Align::End);
        grid.attach(&heading, col, 0, 1, 1);
        for (row, text) in [
            s.reviewed().to_string(),
            s.kept.to_string(),
            s.skipped.to_string(),
            s.trashed.to_string(),
            s.volume(),
        ]
        .iter()
        .enumerate()
        {
            let value = gtk::Label::new(Some(text));
            value.add_css_class("figure");
            value.set_xalign(1.);
            value.set_hexpand(true);
            grid.attach(&value, col, row as i32 + 1, 1, 1);
        }
    }
    body.append(&grid);
    body.append(&gtk::Separator::new(Horizontal));
    body.append(&label(
        &tr("left").replace("{count}", &data.remaining.to_string()),
        "muted",
    ));
    if data.kept_count > 0 {
        let confirm = gtk::CheckButton::with_label(
            &tr("show_kept").replace("{count}", &data.kept_count.to_string()),
        );
        body.append(&confirm);
        body.append(&label(tr("reset_hint"), "muted"));
        let reset = button(tr("reset"), "trash");
        confirm
            .bind_property("active", &reset, "sensitive")
            .sync_create()
            .build();
        let weak = win.downgrade();
        reset.connect_clicked(move |_| {
            if confirm.is_active()
                && let Some(win) = weak.upgrade()
            {
                win.close();
                submit(Action::Reset);
            }
        });
        body.append(&reset);
    }
    win.present();
}
