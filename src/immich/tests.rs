use super::*;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};
const VERSION: &str = r#"{"major":4,"minor":0,"patch":1,"prerelease":null}"#;
const PERMS: &str = r#"{"permissions":["asset.read","asset.view","asset.delete"]}"#;
const PHOTO: &str = r#"{"id":"abc","type":"IMAGE","visibility":"timeline","isOffline":false,"isTrashed":false,"originalFileName":"test.jpg"}"#;
fn photo() -> Asset {
    serde_json::from_str(PHOTO).unwrap()
}
fn mock(replies: Vec<(u16, String)>) -> (String, thread::JoinHandle<Vec<String>>) {
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", socket.local_addr().unwrap());
    let handle = thread::spawn(move || {
        let mut requests = vec![];
        for (code, body) in replies {
            let (mut io, _) = socket.accept().unwrap();
            let mut reader = BufReader::new(&io);
            let mut req = String::new();
            let mut len = 0;
            loop {
                let mut line = String::new();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(n) = line.to_lowercase().strip_prefix("content-length: ") {
                    len = n.trim().parse().unwrap();
                }
                req.push_str(&line);
            }
            assert!(req.to_lowercase().contains("x-api-key: test-only"));
            let mut buf = vec![0; len];
            reader.read_exact(&mut buf).unwrap();
            req.push_str(&String::from_utf8(buf).unwrap());
            requests.push(req);
            write!(
                io,
                "HTTP/1.1 {code} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
        requests
    });
    (url, handle)
}
fn server(extra: Vec<(u16, String)>) -> (Server, thread::JoinHandle<Vec<String>>) {
    let mut replies = vec![(200, VERSION.into()), (200, PERMS.into())];
    replies.extend(extra);
    let (url, handle) = mock(replies);
    (Server::connect(&url, "test-only").unwrap(), handle)
}
#[test]
fn addresses() {
    assert_eq!(
        base("https://example.org/photos/api/").unwrap(),
        "https://example.org/photos/api"
    );
    for bad in [
        "file:///tmp/a",
        "https://user:key@example.org",
        "http://host/?key=value",
        "",
    ] {
        assert!(base(bad).is_err());
    }
}
#[test]
fn refuses_invalid_key_and_incompatible_server() {
    for responses in [
        vec![(200, VERSION.into()), (401, String::new())],
        vec![(200, "{}".into())],
        vec![(302, String::new())],
    ] {
        let (url, h) = mock(responses);
        assert!(Server::connect(&url, "test-only").is_err());
        h.join().unwrap();
    }
}
#[test]
fn fail_closed() {
    for result in [
        (200, r#"{"trash":false}"#.into()),
        (503, String::new()),
        (200, "{}".into()),
    ] {
        let (api, h) = server(vec![result]);
        assert_eq!(api.trash(&photo()), Err(BLOCKED));
        let requests = h.join().unwrap();
        assert!(requests.iter().all(|r| r.starts_with("GET ")));
    }
}
#[test]
fn browse_only() {
    let (url, h) = mock(vec![
        (200, VERSION.into()),
        (200, r#"{"permissions":["asset.read","asset.view"]}"#.into()),
    ]);
    let api = Server::connect(&url, "test-only").unwrap();
    assert_eq!(api.trash(&photo()), Err(BLOCKED));
    assert_eq!(h.join().unwrap().len(), 2);
}
#[test]
fn one_item_trash_then_restore() {
    let (api, h) = server(vec![
        (200, r#"{"trash":true}"#.into()),
        (204, String::new()),
        (200, r#"{"count":1}"#.into()),
        (200, PHOTO.into()),
    ]);
    api.trash(&photo()).unwrap();
    api.restore(&photo()).unwrap();
    let req = h.join().unwrap();
    assert!(req[2].starts_with("GET /api/server/features "));
    assert!(req[3].starts_with("DELETE /api/assets "));
    assert!(req[3].ends_with(r#"{"force":false,"ids":["abc"]}"#));
    assert!(req[4].starts_with("POST /api/trash/restore/assets "));
    assert!(req[4].ends_with(r#"{"ids":["abc"]}"#));
    assert!(req[5].starts_with("GET /api/assets/abc "));
}
#[test]
fn rejects_failed_restore() {
    let (api, h) = server(vec![
        (200, r#"{"count":1}"#.into()),
        (200, r#"{"id":"abc","isTrashed":true}"#.into()),
    ]);
    assert!(api.restore(&photo()).is_err());
    h.join().unwrap();
}
#[test]
fn interrupted_move_is_checked_once_without_resending() {
    for (state, confirmed) in [
        (r#"{"id":"abc","isTrashed":true}"#, true),
        (r#"{"id":"abc","isTrashed":false}"#, false),
        (r#"{"id":"def","isTrashed":true}"#, false),
        ("{}", false),
    ] {
        let (api, h) = server(vec![
            (200, r#"{"trash":true}"#.into()),
            (502, String::new()),
            (200, state.into()),
        ]);
        assert_eq!(api.trash(&photo()).is_ok(), confirmed);
        let requests = h.join().unwrap();
        assert_eq!(
            requests.iter().filter(|s| s.starts_with("DELETE ")).count(),
            1
        );
        assert!(requests.last().unwrap().starts_with("GET /api/assets/abc "));
    }
}
#[test]
fn restore_refused_and_interrupted() {
    let (api, h) = server(vec![(403, String::new())]);
    assert!(api.restore(&photo()).is_err());
    h.join().unwrap();
    let (api, h) = server(vec![(502, String::new()), (200, PHOTO.into())]);
    assert!(api.restore(&photo()).is_ok());
    h.join().unwrap();
}
#[test]
fn page_cursor_dedup_and_preview() {
    let a: Value = serde_json::from_str(PHOTO).unwrap();
    let mut hidden = a.clone();
    hidden["id"] = json!("def");
    hidden["visibility"] = json!("locked");
    let (api, h) = server(vec![
        (
            200,
            json!({"assets":{"items":[a,hidden],"nextCursor":"next"}}).to_string(),
        ),
        (
            200,
            json!({"assets":{"items":[a],"nextCursor":null}}).to_string(),
        ),
        (200, "preview".into()),
    ]);
    let list = api.list().unwrap();
    assert_eq!(list.len(), 1);
    let f = api.download(&list[0]).unwrap();
    assert_eq!(std::fs::read(f.path()).unwrap(), b"preview");
    let req = h.join().unwrap();
    assert!(req[3].contains(r#""cursor":"next""#));
    assert!(req[4].starts_with("GET /api/assets/abc/thumbnail?size=preview "));
}

#[test]
fn supports_stable_40_patches_only() {
    for patch in [0, 1, 2, 100] {
        let version = json!({"major":4,"minor":0,"patch":patch,"prerelease":null});
        let (url, h) = mock(vec![(200, version.to_string()), (200, PERMS.into())]);
        assert!(Server::connect(&url, "test-only").is_ok());
        h.join().unwrap();
    }
    for (field, v) in [
        ("major", json!(3)),
        ("major", json!(5)),
        ("minor", json!(1)),
        ("patch", json!(-1)),
        ("patch", json!("1")),
        ("patch", Value::Null),
        ("prerelease", json!(0)),
    ] {
        let mut version: Value = serde_json::from_str(VERSION).unwrap();
        version[field] = v;
        let (url, h) = mock(vec![(200, version.to_string())]);
        assert!(Server::connect(&url, "test-only").is_err());
        h.join().unwrap();
    }
}

#[test]
fn read_only_denies_both_writes_even_with_all_permissions() {
    let (url, h) = mock(vec![
        (200, VERSION.into()),
        (200, r#"{"permissions":["all"]}"#.into()),
        (200, r#"{"assets":{"items":[],"nextCursor":null}}"#.into()),
    ]);
    let api = Server::read_only(&url, "test-only").unwrap();
    assert!(!api.safe());
    assert_eq!(api.trash(&photo()), Err(BLOCKED));
    assert_eq!(api.restore(&photo()), Err(BLOCKED));
    assert!(api.list().unwrap().is_empty());
    let requests = h.join().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests[2].starts_with("POST /api/search/metadata "));
}

#[test]
fn cancel_drops_partial_media_and_allows_retry() {
    let (api, h) = server(vec![(200, "partial".into()), (200, "complete".into())]);
    let mut saw_bytes = false;
    let cancelled = api.download_with_progress(&photo(), |n, total| {
        assert_eq!(total, Some(7));
        saw_bytes = n > 0;
        n == 0
    });
    assert!(saw_bytes && cancelled.is_err());
    let file = api.download(&photo()).unwrap();
    assert_eq!(std::fs::read(file.path()).unwrap(), b"complete");
    assert!(h.join().unwrap().iter().all(|r| r.starts_with("GET ")));
}
#[test]
fn filters_use_album_scope_and_refresh_favorite_guard() {
    let (url, h) = mock(vec![
        (200, VERSION.into()),
        (200, r#"{"permissions":["all"]}"#.into()),
        (200, r#"{"id":"user-a"}"#.into()),
        (200, r#"[{"albumName":"Summer","id":"a"}]"#.into()),
        (200, r#"{"assets":{"items":[],"nextCursor":null}}"#.into()),
        (200, r#"{"id":"abc","isFavorite":true}"#.into()),
    ]);
    let api = Server::connect(&url, "test-only").unwrap();
    assert!(api.profile().unwrap().ends_with("user:user-a"));
    assert_eq!(api.albums().unwrap()[0].name, "Summer");
    assert!(api.selection(Some("a")).unwrap().is_empty());
    assert!(api.trash_filtered(&photo(), true).is_err());
    let req = h.join().unwrap();
    assert!(req[4].contains(r#""albumIds":{"any":["a"]}"#));
    assert!(req[4].contains(r#""withExif":true"#));
    assert!(req.iter().all(|s| !s.starts_with("DELETE ")));
}

#[test]
fn minimal_profile_and_uncertain_favorites() {
    let (url, h) = mock(vec![
        (200, VERSION.into()),
        (
            200,
            r#"{"id":"key-a","permissions":["asset.read","asset.view","asset.delete"]}"#.into(),
        ),
        (200, r#"{"id":"abc"}"#.into()),
        (200, r#"{"id":"other","isFavorite":false}"#.into()),
    ]);
    let api = Server::connect(&url, "test-only").unwrap();
    assert!(api.profile().unwrap().ends_with("key:key-a"));
    assert!(api.albums().is_err());
    for _ in 0..2 {
        assert!(api.trash_filtered(&photo(), true).is_err());
    }
    assert!(h.join().unwrap().iter().all(|s| s.starts_with("GET ")));
}

#[test]
fn photo_original_needs_permission_and_a_complete_response() {
    let (api, requests) = server(vec![]);
    let mut file = NamedTempFile::new().unwrap();
    assert!(!api.can_download());
    assert_eq!(api.original_photo("abc", &mut file), Err(KEY));
    assert_eq!(requests.join().unwrap().len(), 2);

    let (url, requests) = mock(vec![
        (200, VERSION.into()),
        (
            200,
            r#"{"permissions":["asset.read","asset.view","asset.download"]}"#.into(),
        ),
        (206, "partial".into()),
        (200, "full-resolution".into()),
    ]);
    let api = Server::read_only(&url, "test-only").unwrap();
    assert!(api.can_download());
    assert!(api.original_photo("abc", &mut file).is_err());
    api.original_photo("abc", &mut file).unwrap();
    assert_eq!(std::fs::read(file.path()).unwrap(), b"full-resolution");
    let requests = requests.join().unwrap();
    assert!(
        requests[2..]
            .iter()
            .all(|r| r.starts_with("GET /api/assets/abc/original "))
    );
}
