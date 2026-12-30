use gtk::{gio, glib, prelude::*};
use immich_swipe::i18n::tr;
use std::{fs::File, io, os::unix::fs::FileExt as _, path::Path};

// GTK exposes no visibility property for just the play button.
pub fn hide_duplicate_play(widget: &gtk::Widget) {
    if let Some(button) = widget.downcast_ref::<gtk::Button>()
        && button.icon_name().as_deref() == Some("media-playback-start-symbolic")
        && button.ancestor(gtk::MediaControls::static_type()).is_some()
    {
        button.set_visible(false);
        return;
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        hide_duplicate_play(&c);
        child = c.next_sibling();
    }
}

fn suggested_name(title: &str, file: &File) -> String {
    let mut name = Path::new(title)
        .file_name()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "video".into());
    // Immich may transcode the original into an MP4 for playback.
    let mut header = [0; 12];
    if matches!(file.read_at(&mut header, 0), Ok(12))
        && &header[4..8] == b"ftyp"
        && &header[8..] != b"qt  "
    {
        name.set_extension("mp4");
    }
    name.to_string_lossy().into_owned()
}

fn copy(mut source: File, path: &Path) -> io::Result<()> {
    let mut temp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    io::copy(&mut source, &mut temp)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path)?;
    Ok(())
}

pub fn save_button(
    window: &gtk::ApplicationWindow,
    video: &gtk::Video,
    name: &gtk::Label,
) -> gtk::Button {
    let button = gtk::Button::from_icon_name("folder-download-symbolic");
    button.set_visible(false);
    button.set_tooltip_text(Some(tr("save_video")));
    button.update_property(&[gtk::accessible::Property::Label(tr("save_video"))]);
    let window = window.downgrade();
    let video = video.clone();
    let name = name.clone();
    button.connect_clicked(move |button| {
        let Some(window) = window.upgrade() else {
            return;
        };
        let Some(stream) = video.media_stream().and_downcast::<gtk::MediaFile>() else {
            return;
        };
        stream.pause();
        let Some(file) = stream
            .file()
            .and_then(|f| f.path())
            .and_then(|p| File::open(p).ok())
        else {
            gtk::AlertDialog::builder()
                .message(tr("save_failed"))
                .build()
                .show(Some(&window));
            return;
        };
        let dialog = gtk::FileDialog::builder()
            .title(tr("save_video_title"))
            .initial_name(suggested_name(&name.text(), &file))
            .modal(true)
            .build();
        let button = button.clone();
        glib::spawn_future_local(async move {
            let path = match dialog.save_future(Some(&window)).await {
                Ok(dest) => dest.path(),
                Err(e)
                    if e.matches(gtk::DialogError::Dismissed)
                        || e.matches(gtk::DialogError::Cancelled) =>
                {
                    return;
                }
                Err(_) => None,
            };
            button.set_sensitive(false);
            button.set_tooltip_text(Some(tr("saving_video")));
            let saved = matches!(
                gio::spawn_blocking(move || copy(file, &path.ok_or(io::ErrorKind::InvalidInput)?))
                    .await,
                Ok(Ok(()))
            );
            button.set_sensitive(true);
            button.set_tooltip_text(Some(tr("save_video")));
            if window.is_visible() {
                gtk::AlertDialog::builder()
                    .message(tr(if saved { "video_saved" } else { "save_failed" }))
                    .build()
                    .show(Some(&window));
            }
        });
    });
    button
}

#[test]
fn saves_playback_without_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("input");
    let bytes = b"0000ftypisomdata";
    std::fs::write(&source, bytes).unwrap();
    let file = File::open(&source).unwrap();
    assert_eq!(suggested_name("../../clip.mov", &file), "clip.mp4");
    let dest = dir.path().join("clip.mp4");
    copy(file, &dest).unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), bytes);
    assert!(copy(tempfile::tempfile().unwrap(), &dest).is_err());
    assert_eq!(std::fs::read(dest).unwrap(), bytes);
}
