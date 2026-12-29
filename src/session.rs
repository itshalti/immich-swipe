use immich_swipe::{
    immich::{Asset, BLOCKED, Result, Server},
    storage::{self, Login},
};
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
    Disconnect,
}
pub enum Event {
    Saved(Option<Login>),
    LoginError(&'static str),
    Ready {
        item: Option<(String, bool, Result<NamedTempFile>)>,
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
#[derive(Default)]
struct Queue {
    todo: Vec<Asset>,
    history: Vec<(Asset, bool)>,
}
impl Queue {
    fn advance(&mut self, trashed: bool) {
        if let Some(a) = self.todo.pop() {
            self.history.push((a, trashed));
        }
    }
    fn undo(&mut self, restore: impl FnOnce(&Asset) -> Result<()>) -> Result<()> {
        if let Some((a, true)) = self.history.last() {
            restore(a)?;
        }
        if let Some((a, _)) = self.history.pop() {
            self.todo.push(a);
        }
        Ok(())
    }
}
enum Source {
    Immich(Server),
    Demo,
}
struct Session {
    source: Source,
    queue: Queue,
    saved: bool,
    safe: bool,
}
impl Session {
    fn demo() -> Self {
        Self {
            source: Source::Demo,
            queue: Queue {
                todo: crate::demo::samples(),
                ..Default::default()
            },
            saved: false,
            safe: true,
        }
    }
    fn connect(login: Login, read_only: bool) -> Result<Self> {
        let api = if read_only {
            Server::read_only(&login.address, &login.key)
        } else {
            Server::connect(&login.address, &login.key)
        }?;
        let todo = api.list()?;
        let safe = api.safe();
        let saved = !read_only && storage::save(&login).is_some();
        Ok(Self {
            source: Source::Immich(api),
            queue: Queue {
                todo,
                ..Default::default()
            },
            saved,
            safe,
        })
    }
    fn apply(&mut self, action: Action) -> Result<()> {
        match action {
            Action::Trash => {
                if !self.safe {
                    return Err(BLOCKED);
                }
                if let Some(a) = self.queue.todo.last() {
                    if let Source::Immich(api) = &self.source {
                        api.trash(a)?;
                    }
                    self.queue.advance(true);
                }
            }
            Action::Keep => self.queue.advance(false),
            Action::Skip => {
                self.queue.todo.pop();
            }
            Action::Undo => self.queue.undo(|a| match &self.source {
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
        let item = self.queue.todo.last().map(|a| {
            let Source::Immich(api) = &self.source else {
                return (a.original_file_name.clone(), false, crate::demo::render(a));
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
            (a.original_file_name.clone(), a.video(), result)
        });
        Event::Ready {
            item,
            remaining: self.queue.todo.len(),
            undo: !self.queue.history.is_empty(),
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
            let s = Session::demo();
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
                Action::Disconnect if mode == Mode::Demo => session = Some(Session::demo()),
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
        let a:Asset=serde_json::from_str(r#"{"id":"a","type":"IMAGE","originalFileName":"test","isTrashed":false,"isOffline":false,"visibility":"timeline"}"#).unwrap();
        let mut q = Queue {
            todo: vec![a.clone(), a],
            ..Default::default()
        };
        q.advance(false);
        q.advance(true);
        assert!(q.undo(|_| Err("failed")).is_err());
        assert_eq!(q.history.len(), 2);
        q.undo(|_| Ok(())).unwrap();
        q.undo(|_| panic!("keep should not restore")).unwrap();
        assert_eq!(q.todo.len(), 2);
        assert!(q.history.is_empty());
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
            item.map(|(_name, video, file)| {
                assert!(!video);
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
