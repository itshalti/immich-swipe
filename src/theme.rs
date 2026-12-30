use gtk::{Button, gdk, glib, prelude::*};
use immich_swipe::i18n::tr;
use std::{cell::Cell, fs, path::PathBuf, rc::Rc};

pub fn controls(dir: PathBuf) -> [Button; 2] {
    let path = dir.join("theme");
    let light = fs::read_to_string(&path).is_ok_and(|s| s.trim() == "light");
    let css = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().unwrap(),
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let buttons = [Button::new(), Button::new()];
    let weak = buttons.each_ref().map(|b| b.downgrade());
    let current = Cell::new(light);
    let apply = Rc::new(move |toggle: bool| {
        if toggle {
            current.set(!current.get());
        }
        let light = current.get();
        let (palette, icon, title, value) = if light {
            (
                include_str!("light.css"),
                "weather-clear-night-symbolic",
                tr("dark_theme"),
                "light",
            )
        } else {
            (
                include_str!("dark.css"),
                "weather-clear-symbolic",
                tr("light_theme"),
                "dark",
            )
        };
        css.load_from_string(&format!("{palette}\n{}", include_str!("style.css")));
        let saved = !toggle
            || (fs::create_dir_all(&dir).is_ok()
                && glib::file_set_contents(&path, value.as_bytes()).is_ok());
        let tooltip = if saved {
            title.to_owned()
        } else {
            format!("{title}\n{}", tr("theme_unsaved"))
        };
        for button in weak.iter().filter_map(|b| b.upgrade()) {
            button.set_icon_name(icon);
            button.set_tooltip_text(Some(&tooltip));
            button.update_property(&[gtk::accessible::Property::Label(title)]);
        }
    });
    apply(false);
    for button in &buttons {
        let apply = apply.clone();
        button.connect_clicked(move |_| apply(true));
    }
    buttons
}
