use crate::session::MediaKind;
use gtk::{gio, glib, prelude::*};
use immich_swipe::i18n::tr;
use std::{fs::File, io, os::unix::fs::FileExt as _, path::Path};
use tempfile::NamedTempFile;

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

fn suggested_name(title: &str, file: &File, kind: &MediaKind) -> String {
    let mut name = Path::new(title)
        .file_name()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "download".into());
    // Immich may transcode the original into an MP4 for playback.
    let mut header = [0; 12];
    if matches!(kind, MediaKind::Preview) {
        let _ = file.read_at(&mut header, 0);
        name.set_extension(if header.starts_with(b"\x89PNG") {
            "png"
        } else if header.starts_with(b"\xff\xd8") {
            "jpg"
        } else if &header[8..] == b"WEBP" {
            "webp"
        } else if &header[8..] == b"avif" {
            "avif"
        } else {
            "img"
        });
    } else if matches!(kind, MediaKind::Video)
        && matches!(file.read_at(&mut header, 0), Ok(12))
        && &header[4..8] == b"ftyp"
        && &header[8..] != b"qt  "
    {
        name.set_extension("mp4");
    }
    name.to_string_lossy().into_owned()
}

fn copy(mut source: File, path: &Path, kind: &MediaKind) -> io::Result<()> {
    let mut temp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    if let MediaKind::Original(api, id) = kind {
        api.original_photo(id, &mut temp)
            .map_err(io::Error::other)?;
    } else {
        io::copy(&mut source, &mut temp)?;
    }
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path)?;
    Ok(())
}

pub fn configure(button: &gtk::Button, kind: &MediaKind) {
    let title = tr(match kind {
        MediaKind::Video => "save_video",
        MediaKind::Original(..) => "save_photo",
        MediaKind::Preview => "save_preview",
    });
    button.set_tooltip_text(Some(title));
    button.update_property(&[gtk::accessible::Property::Label(title)]);
}

pub fn save_button(
    window: &gtk::ApplicationWindow,
    video: &gtk::Video,
    name: &gtk::Label,
    media: std::rc::Rc<std::cell::RefCell<Option<(MediaKind, NamedTempFile)>>>,
) -> gtk::Button {
    let button = gtk::Button::from_icon_name("folder-download-symbolic");
    button.set_visible(false);
    let window = window.downgrade();
    let video = video.clone();
    let name = name.clone();
    button.connect_clicked(move |button| {
        let Some(window) = window.upgrade() else {
            return;
        };
        let current = media.borrow();
        let Some((kind, source)) = current.as_ref() else {
            return;
        };
        let kind = kind.clone();
        let is_video = matches!(kind, MediaKind::Video);
        if let Some(stream) = video.media_stream() {
            stream.pause();
        }
        let Ok(file) = source.reopen() else {
            gtk::AlertDialog::builder()
                .message(tr("save_failed"))
                .build()
                .show(Some(&window));
            return;
        };
        let dialog = gtk::FileDialog::builder()
            .title(tr(match kind {
                MediaKind::Video => "save_video_title",
                MediaKind::Original(..) => "save_photo_title",
                MediaKind::Preview => "save_preview_title",
            }))
            .initial_name(suggested_name(&name.text(), &file, &kind))
            .modal(true)
            .build();
        let button = button.clone();
        let media = media.clone();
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
            button.set_tooltip_text(Some(tr(if is_video {
                "saving_video"
            } else {
                "saving_photo"
            })));
            let saved = matches!(
                gio::spawn_blocking(move || copy(
                    file,
                    &path.ok_or(io::ErrorKind::InvalidInput)?,
                    &kind
                ))
                .await,
                Ok(Ok(()))
            );
            button.set_sensitive(true);
            if let Some((kind, _)) = media.borrow().as_ref() {
                configure(&button, kind);
            }
            if window.is_visible() {
                gtk::AlertDialog::builder()
                    .message(tr(if !saved {
                        "save_failed"
                    } else if is_video {
                        "video_saved"
                    } else {
                        "photo_saved"
                    }))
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
    assert_eq!(
        suggested_name("../../clip.mov", &file, &MediaKind::Video),
        "clip.mp4"
    );
    let dest = dir.path().join("clip.mp4");
    copy(file, &dest, &MediaKind::Video).unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), bytes);
    assert!(copy(tempfile::tempfile().unwrap(), &dest, &MediaKind::Video).is_err());
    assert_eq!(std::fs::read(dest).unwrap(), bytes);
}

#[test]
fn photo_preview_uses_its_actual_format() {
    let mut file = NamedTempFile::new().unwrap();
    let data = b"RIFF0000WEBP";
    std::io::Write::write_all(&mut file, data).unwrap();
    let source = file.reopen().unwrap();
    let name = suggested_name("../picture.heic", &source, &MediaKind::Preview);
    assert_eq!(name, "picture.webp");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    copy(source, &path, &MediaKind::Preview).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), data);
}
