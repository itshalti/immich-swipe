use immich_swipe::{
    filters::Filters,
    history::{Choice, History, Stats},
    immich::{Album, Asset, BLOCKED, Result, Server},
    storage::{self, Login},
};
use std::collections::HashSet;
use std::sync::mpsc::{Receiver, Sender, channel};
use tempfile::NamedTempFile;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    ReadOnly,
    Demo,
}

pub enum Action {
    Connect(Login),
    Keep,
    Trash,
    Undo,
    Retry,
    Skip,
    Apply(Filters),
    Reset,
    Disconnect,
}
#[derive(Clone)]
pub enum MediaKind {
    Video,
    Preview,
    Original(Server, String),
}
pub enum Event {
    Summary(Box<Snapshot>),
    Saved(Option<Login>),
    LoginError(&'static str),
    Ready {
        item: Option<(String, MediaKind, Result<NamedTempFile>)>,
        remaining: usize,
        undo: bool,
        safe: bool,
        saved: bool,
    },
    Failed(&'static str),
    Loading,
    Transfer(Sender<()>),
    Progress(u64, Option<u64>),
}
#[derive(Clone)]
pub struct Snapshot {
    pub filters: Filters,
    pub albums: Result<Vec<Album>>,
    pub batch: Stats,
    pub session: Stats,
    pub lifetime: Stats,
    pub kept_count: usize,
    pub remaining: usize,
}

struct Decision {
    asset: Asset,
    choice: Choice,
    filters: Filters,
    batch_before: Stats,
    selection: usize,
}
enum Source {
    Immich(Server),
    Demo,
}
struct Session {
    source: Source,
    db: History,
    albums: Result<Vec<Album>>,
    kept: HashSet<String>,
    hidden: HashSet<String>,
    undo: Vec<Decision>,
    filters: Filters,
    todo: Vec<Asset>,
    selection: usize,
    batch: Stats,
    session: Stats,
    lifetime: Stats,
    saved: bool,
    safe: bool,
}

impl Session {
    fn demo() -> Result<Self> {
        Self::new(Source::Demo, History::temporary()?)
    }

    fn connect(login: Login, read_only: bool) -> Result<Self> {
        let api = if read_only {
            Server::read_only(&login.address, &login.key)
        } else {
            Server::connect(&login.address, &login.key)
        }?;
        let db = if read_only {
            History::temporary()?
        } else {
            History::open(
                &gtk::glib::user_data_dir().join("immich-swipe"),
                &api.profile()?,
            )?
        };
        let mut session = Self::new(Source::Immich(api), db)?;
        session.saved = !read_only && storage::save(&login).is_some();
        Ok(session)
    }

    fn new(source: Source, db: History) -> Result<Self> {
        let (safe, albums) = match &source {
            Source::Immich(api) => (api.safe(), api.albums()),
            Source::Demo => (
                true,
                Ok(vec![Album {
                    id: "pair".into(),
                    name: immich_swipe::i18n::tr("demo_album").into(),
                }]),
            ),
        };
        let mut s = Self {
            source,
            safe,
            albums,
            kept: db.kept()?,
            lifetime: db.totals()?,
            db,
            hidden: HashSet::new(),
            undo: Vec::new(),
            filters: Filters::default(),
            todo: Vec::new(),
            selection: 0,
            batch: Stats::default(),
            session: Stats::default(),
            saved: false,
        };
        s.todo = s.select(&s.filters, false)?;
        Ok(s)
    }

    fn select(&self, filters: &Filters, reset: bool) -> Result<Vec<Asset>> {
        let mut items = match &self.source {
            Source::Immich(api) => api.selection(filters.album.as_deref())?,
            Source::Demo => {
                let mut cards = crate::demo::samples();
                if filters.album.is_some() {
                    cards.retain(|a| matches!(a.id.as_str(), "demo-0" | "demo-1"));
                }
                cards
            }
        };
        items.retain(|a| {
            filters.matches(a)
                && !self.hidden.contains(&a.id)
                && (reset || !self.kept.contains(&a.id))
        });
        Ok(items)
    }

    fn restart(&mut self, filters: Filters, reset: bool) -> Result<()> {
        let todo = self.select(&filters, reset)?;
        if reset {
            self.db.reset()?;
            self.kept.clear();
        }
        self.filters = filters;
        self.todo = todo;
        self.batch = Stats::default();
        self.selection += 1;
        Ok(())
    }

    fn decide(&mut self, choice: Choice) -> Result<()> {
        let Some(a) = self.todo.last() else {
            return Ok(());
        };
        self.lifetime = self.db.record(&a.id, choice, a.bytes(), false, || {
            if choice == Choice::Trash {
                if !self.safe {
                    return Err(BLOCKED);
                }
                if let Source::Immich(api) = &self.source {
                    api.trash_filtered(a, self.filters.exclude_favorites)?;
                }
            }
            Ok(())
        })?;
        match choice {
            Choice::Keep => self.kept.insert(a.id.clone()),
            Choice::Skip | Choice::Trash => self.hidden.insert(a.id.clone()),
        };
        self.session.update(choice, a.bytes(), false);
        let batch_before = self.batch;
        self.batch.update(choice, a.bytes(), false);
        self.undo.push(Decision {
            asset: self.todo.pop().unwrap(),
            choice,
            filters: self.filters.clone(),
            batch_before,
            selection: self.selection,
        });
        Ok(())
    }

    fn undo(&mut self, restore: impl FnOnce(&Source, &Asset) -> Result<()>) -> Result<()> {
        let Some(d) = self.undo.last() else {
            return Ok(());
        };
        // Rebuild only when crossing selections, without retaining full queues in memory.
        let previous = if d.selection != self.selection {
            Some(self.select(&d.filters, false)?)
        } else {
            None
        };
        self.lifetime = self
            .db
            .record(&d.asset.id, d.choice, d.asset.bytes(), true, || {
                if d.choice == Choice::Trash {
                    restore(&self.source, &d.asset)?;
                }
                Ok(())
            })?;
        let d = self.undo.pop().unwrap();
        if let Some(items) = previous {
            self.todo = items;
            self.filters = d.filters;
            self.selection = d.selection;
        }
        self.session.update(d.choice, d.asset.bytes(), true);
        self.batch = d.batch_before;
        if d.choice == Choice::Keep && !self.kept.remove(&d.asset.id) {
            // A history reset may already have returned this item to the rebuilt selection.
            self.todo.retain(|a| a.id != d.asset.id);
        }
        self.hidden.remove(&d.asset.id);
        self.todo.push(d.asset);
        Ok(())
    }

    fn apply(&mut self, action: Action) -> Result<()> {
        match action {
            Action::Trash => self.decide(Choice::Trash)?,
            Action::Keep => self.decide(Choice::Keep)?,
            Action::Skip => self.decide(Choice::Skip)?,
            Action::Apply(filters) => self.restart(filters, false)?,
            Action::Reset => self.restart(self.filters.clone(), true)?,
            Action::Undo => self.undo(|source, a| match source {
                Source::Immich(api) => api.restore(a),
                Source::Demo => Ok(()),
            })?,
            Action::Retry => {
                if let Source::Immich(api) = &self.source {
                    self.safe = api.safe()
                }
            }
            _ => (),
        }
        Ok(())
    }
    fn show(&self, events: &Sender<Event>) -> Event {
        let item = self.todo.last().map(|a| {
            let Source::Immich(api) = &self.source else {
                return (
                    a.original_file_name.clone(),
                    MediaKind::Preview,
                    crate::demo::render(a),
                );
            };
            let (cancel, rx) = channel();
            let _ = events.send(Event::Transfer(cancel));
            let mut last = None;
            let result = api.download_with_progress(a, |bytes, total| {
                if !matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)) {
                    return false;
                }
                if last.is_none_or(|t: std::time::Instant| t.elapsed().as_millis() >= 100) {
                    last = Some(std::time::Instant::now());
                    return events.send(Event::Progress(bytes, total)).is_ok();
                }
                true
            });
            let kind = if a.video() {
                MediaKind::Video
            } else if api.can_download() {
                MediaKind::Original(api.clone(), a.id.clone())
            } else {
                MediaKind::Preview
            };
            (a.original_file_name.clone(), kind, result)
        });
        let _ = events.send(Event::Summary(Box::new(Snapshot {
            filters: self.filters.clone(),
            albums: self.albums.clone(),
            batch: self.batch,
            session: self.session,
            lifetime: self.lifetime,
            kept_count: self.kept.len(),
            remaining: self.todo.len(),
        })));
        Event::Ready {
            item,
            remaining: self.todo.len(),
            undo: !self.undo.is_empty(),
            safe: self.safe,
            saved: self.saved,
        }
    }
}
pub fn start(mode: Mode) -> (Sender<Action>, Receiver<Event>) {
    let (tx, commands) = channel();
    let (events, rx) = channel();
    std::thread::spawn(move || {
        let mut session = if mode == Mode::Demo {
            let s = match Session::demo() {
                Ok(s) => s,
                Err(e) => {
                    let _ = events.send(Event::LoginError(e));
                    return;
                }
            };
            if events.send(Event::Loading).is_err() || events.send(s.show(&events)).is_err() {
                return;
            }
            Some(s)
        } else {
            let saved = if mode == Mode::ReadOnly {
                None
            } else {
                storage::load()
            };
            if events.send(Event::Saved(saved)).is_err() {
                return;
            }
            None
        };
        for command in commands {
            match command {
                Action::Connect(_) if mode == Mode::Demo => continue,
                Action::Disconnect if mode == Mode::Demo => match Session::demo() {
                    Ok(s) => session = Some(s),
                    Err(e) => {
                        let _ = events.send(Event::Failed(e));
                        continue;
                    }
                },
                Action::Connect(login) => match Session::connect(login, mode == Mode::ReadOnly) {
                    Ok(s) => session = Some(s),
                    Err(msg) => {
                        let _ = events.send(Event::LoginError(msg));
                        continue;
                    }
                },
                Action::Disconnect => {
                    session = None;
                    continue;
                }
                action => {
                    if let Some(s) = &mut session
                        && let Err(msg) = s.apply(action)
                    {
                        let _ = events.send(Event::Failed(msg));
                        continue;
                    }
                }
            }
            if let Some(s) = &session
                && (events.send(Event::Loading).is_err() || events.send(s.show(&events)).is_err())
            {
                break;
            }
        }
    });
    (tx, rx)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn undo_retains_history_on_failure() {
        let mut s = Session::demo().unwrap();
        s.apply(Action::Keep).unwrap();
        s.safe = false;
        assert!(s.apply(Action::Trash).is_err());
        assert_eq!(s.undo.len(), 1);
        s.safe = true;
        s.apply(Action::Trash).unwrap();
        assert!(s.undo(|_, _| Err("failed")).is_err());
        assert_eq!(s.undo.len(), 2);
        assert_eq!(s.db.totals().unwrap().bytes, 2 << 20);
        s.apply(Action::Undo).unwrap();
        s.undo(|_, _| panic!("keep should not restore")).unwrap();
        assert_eq!(s.todo.len(), 3);
        assert_eq!(s.session, Stats::default());
        assert_eq!(s.lifetime, Stats::default());
    }

    #[test]
    fn filters_and_reset_keep_undo_without_duplicates() {
        let mut s = Session::demo().unwrap();
        s.apply(Action::Keep).unwrap();
        let pair = Filters {
            album: Some("pair".into()),
            ..Default::default()
        };
        s.apply(Action::Apply(pair.clone())).unwrap();
        assert_eq!(s.todo.len(), 1);
        s.apply(Action::Skip).unwrap();
        s.apply(Action::Apply(Filters::default())).unwrap();
        assert_eq!(s.todo.len(), 1);
        s.apply(Action::Trash).unwrap();
        s.apply(Action::Reset).unwrap();
        assert_eq!(s.todo.len(), 1);
        assert_eq!(s.todo[0].id, "demo-0");
        assert_eq!(s.lifetime.reviewed(), 3);
        assert_eq!(s.batch.reviewed(), 0);
        s.apply(Action::Undo).unwrap();
        assert_eq!(s.todo.len(), 2);
        s.apply(Action::Undo).unwrap();
        assert_eq!(s.filters, pair);
        assert_eq!(s.todo.len(), 2);
        s.apply(Action::Undo).unwrap();
        assert_eq!(s.todo.len(), 3);
        assert_eq!(s.lifetime, Stats::default());
    }

    #[test]
    fn undo_after_reset_does_not_duplicate_kept_cards() {
        let mut s = Session::demo().unwrap();
        for action in [
            Action::Keep,
            Action::Keep,
            Action::Reset,
            Action::Undo,
            Action::Undo,
        ] {
            s.apply(action).unwrap();
        }
        assert_eq!(s.todo.len(), 3);
        assert_eq!(
            s.todo.iter().map(|a| &a.id).collect::<HashSet<_>>().len(),
            3
        );
    }

    #[test]
    fn only_kept_stays_hidden_after_restart() {
        let dir = tempfile::tempdir().unwrap();
        let open =
            || Session::new(Source::Demo, History::open(dir.path(), "sample").unwrap()).unwrap();
        let mut s = open();
        s.apply(Action::Keep).unwrap();
        s.apply(Action::Skip).unwrap();
        drop(s);
        let mut s = open();
        assert!(s.undo.is_empty());
        assert_eq!(s.lifetime.reviewed(), 2);
        assert_eq!(s.session.reviewed(), 0);
        assert_eq!(s.todo.len(), 2);
        assert_eq!(s.todo.last().unwrap().id, "demo-1");
        s.apply(Action::Apply(Filters {
            exclude_favorites: true,
            ..Default::default()
        }))
        .unwrap();
        assert_eq!(s.todo.len(), 1);
        assert_eq!(s.todo[0].id, "demo-2");
    }
}

#[cfg(test)]
mod demo_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn offline_review_and_restart() {
        let (commands, events) = start(Mode::Demo);
        let next = |count, can_undo| {
            let receive = || events.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(matches!(receive(), Event::Loading));
            let Event::Summary(summary) = receive() else {
                panic!("missing statistics")
            };
            assert_eq!(summary.remaining, count);
            let Event::Ready {
                item,
                remaining,
                undo,
                safe,
                ..
            } = receive()
            else {
                panic!("demo must not request credentials or network transfers")
            };
            assert_eq!(remaining, count);
            assert_eq!(undo, can_undo);
            assert!(safe);
            item.map(|(_name, kind, file)| {
                assert!(matches!(kind, MediaKind::Preview));
                let bytes = std::fs::read(file.unwrap().path()).unwrap();
                assert!(bytes.starts_with(b"\x89PNG"));
                bytes
            })
        };
        let first = next(3, false).unwrap();
        commands.send(Action::Trash).unwrap();
        let second = next(2, true).unwrap();
        assert_ne!(first, second);
        commands.send(Action::Undo).unwrap();
        assert_eq!(first, next(3, false).unwrap());
        commands.send(Action::Keep).unwrap();
        assert_eq!(second, next(2, true).unwrap());
        commands.send(Action::Keep).unwrap();
        assert!(next(1, true).is_some());
        commands.send(Action::Trash).unwrap();
        assert!(next(0, true).is_none());
        commands.send(Action::Disconnect).unwrap();
        assert_eq!(first, next(3, false).unwrap());
    }
}
