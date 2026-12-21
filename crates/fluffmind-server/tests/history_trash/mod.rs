//! Recently deleted through the API (ADR-036 § 6, 7, 9): every delete keeps its bytes first,
//! restore never overwrites, the cap and a failing store refuse the delete. A sync engine
//! delete is in `tests/sync.rs`.

use super::*;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x01\x02";

/// An instance over `files`, on disk before the first index. `cap` lowers the trash cap.
fn seeded(files: &[(&str, &[u8])], cap: Option<u64>) -> Instance {
    let data = tempfile::tempdir().unwrap();
    let vault = tempfile::tempdir().unwrap();
    for (path, bytes) in files {
        let full = vault.path().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, bytes).unwrap();
    }
    let (app, handle) = router_with_handle(Config {
        vaults: vec![entry(vault.path(), GitMode::Off, None)],
        data_dir: Some(data.path().to_path_buf()),
        snapshot_idle: IDLE,
        trash_cap: cap,
        ..Default::default()
    })
    .unwrap();
    Instance {
        app,
        handle,
        data,
        vault,
    }
}

impl Instance {
    fn disk(&self, rel: &str) -> Option<Vec<u8>> {
        std::fs::read(self.vault.path().join(rel)).ok()
    }

    async fn entries(&self) -> Vec<Value> {
        let (status, body) = self.call("GET", "/api/trash", json!({})).await;
        assert_eq!(status, 200, "{body}");
        body["entries"].as_array().unwrap().clone()
    }

    async fn restore(&self, id: &Value) -> Value {
        let uri = format!("/api/trash/{id}/restore");
        let (status, body) = self.call("POST", &uri, json!({})).await;
        assert_eq!(status, 200, "{body}");
        body
    }

    async fn delete(&self, uri: &str) {
        let (status, body) = self.call("DELETE", uri, json!({})).await;
        assert_eq!(status, 200, "{body}");
    }

    async fn raw(&self, uri: &str) -> (axum::http::HeaderMap, Vec<u8>) {
        let request = Request::builder()
            .uri(uri)
            .header("host", "127.0.0.1")
            .body(Body::empty())
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status().as_u16(), 200, "{uri}");
        let headers = response.headers().clone();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        (headers, bytes.to_vec())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_note_comes_back_with_its_history_and_never_over_another() {
    let t = instance();
    t.save("a", "one\n").await;
    t.end_sessions().await;
    t.save("a", "two\n").await;
    t.end_sessions().await;
    t.delete("/api/notes/a").await;
    assert_eq!(t.disk("a.md"), None);
    let entries = t.entries().await;
    assert_eq!(entries.len(), 1);
    let found = &entries[0];
    assert_eq!(
        (&found["kind"], &found["path"], &found["origin"]),
        (&json!("note"), &json!("a.md"), &json!("app"))
    );
    assert_eq!((&found["files"], &found["size"]), (&json!(1), &json!(4)));
    let uri = format!("/api/trash/{}/files/a.md", found["id"]);
    let (headers, bytes) = t.raw(&uri).await;
    assert_eq!(bytes, b"two\n");
    assert_eq!(headers["content-type"], "text/plain; charset=utf-8");

    assert_eq!(
        t.restore(&found["id"]).await,
        json!({ "path": "a.md", "renamed": false })
    );
    assert_eq!(t.disk("a.md").unwrap(), b"two\n");
    assert!(t.entries().await.is_empty());
    let (_, list) = t.call("GET", "/api/history?id=a", json!({})).await;
    assert_eq!(list["versions"].as_array().unwrap().len(), 2, "{list}");

    // Two entries of `a.md` while the path is taken again.
    for text in ["first\n", "second\n"] {
        t.save("a", text).await;
        t.delete("/api/notes/a").await;
    }
    t.save("a", "newest\n").await;
    let entries = t.entries().await;
    assert_eq!(
        t.restore(&entries[1]["id"]).await,
        json!({ "path": "a (restored).md", "renamed": true })
    );
    assert_eq!(
        t.restore(&entries[0]["id"]).await,
        json!({ "path": "a (restored 2).md", "renamed": true })
    );
    assert_eq!(t.disk("a.md").unwrap(), b"newest\n");
    assert_eq!(t.disk("a (restored).md").unwrap(), b"first\n");
    assert_eq!(t.disk("a (restored 2).md").unwrap(), b"second\n");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_and_an_attachment_are_kept_byte_for_byte() {
    let files: [(&str, &[u8]); 4] = [
        ("docs/n.md", b"\xEF\xBB\xBFnote\r\n"),
        ("docs/sub/photo.png", PNG),
        ("docs/empty/.fluffmind-folder", b""),
        ("photo.png", PNG),
    ];
    let t = seeded(&files, None);

    t.delete("/api/attachments/photo.png").await;
    assert_eq!(t.disk("photo.png"), None);
    t.delete("/core/v1/vaults/default/folders/docs?recursive=1")
        .await;
    assert!(!t.vault.path().join("docs").exists());
    let entries = t.entries().await;
    let kinds: Vec<&Value> = entries.iter().map(|e| &e["kind"]).collect();
    assert_eq!(kinds, ["folder", "attachment"]);
    assert_eq!(entries[0]["files"], 3);
    let (_, inside) = t
        .call(
            "GET",
            &format!("/api/trash/{}", entries[0]["id"]),
            json!({}),
        )
        .await;
    let listed: Vec<(&str, &str)> = inside
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["path"].as_str().unwrap(), f["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(
        listed,
        [
            ("docs/empty/.fluffmind-folder", "marker"),
            ("docs/n.md", "note"),
            ("docs/sub/photo.png", "attachment"),
        ]
    );
    let uri = format!("/api/trash/{}/files/photo.png", entries[1]["id"]);
    let (headers, bytes) = t.raw(&uri).await;
    assert_eq!(bytes, PNG);
    assert_eq!(headers["content-type"], "image/png");
    assert_eq!(headers["x-content-type-options"], "nosniff");

    // Both paths taken: each comes back beside what is there.
    std::fs::write(t.vault.path().join("photo.png"), b"other").unwrap();
    std::fs::create_dir(t.vault.path().join("docs")).unwrap();
    assert_eq!(
        t.restore(&entries[1]["id"]).await["path"],
        "photo (restored).png"
    );
    assert_eq!(
        t.restore(&entries[0]["id"]).await["path"],
        "docs (restored)"
    );
    assert_eq!(t.disk("photo.png").unwrap(), b"other");
    assert_eq!(t.disk("photo (restored).png").unwrap(), PNG);
    for (path, bytes) in &files[..3] {
        let restored = path.replacen("docs", "docs (restored)", 1);
        assert_eq!(t.disk(&restored).as_deref(), Some(*bytes), "{restored}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn over_the_cap_only_a_permanent_delete_goes_through() {
    let files: [(&str, &[u8]); 3] = [
        ("big.md", b"0123456789"),
        ("docs/a.md", b"0123"),
        ("docs/b.md", b"4567"),
    ];
    let t = seeded(&files, Some(6));
    for uri in [
        "/api/notes/big",
        "/core/v1/vaults/default/notes/big",
        // Each file fits, their sum does not.
        "/core/v1/vaults/default/folders/docs?recursive=1",
    ] {
        let (status, body) = t.call("DELETE", uri, json!({})).await;
        assert_eq!(
            (status, &body["reason"]),
            (413, &json!("too-large-for-trash")),
            "{uri}"
        );
    }
    assert!(t.disk("big.md").is_some() && t.disk("docs/a.md").is_some());
    assert!(t.entries().await.is_empty());
    for uri in [
        "/api/notes/big",
        "/core/v1/vaults/default/folders/docs?recursive=1",
    ] {
        let (status, body) = t.call("DELETE", uri, json!({ "permanent": true })).await;
        assert_eq!(status, 200, "{body}");
    }
    assert_eq!(t.disk("big.md"), None);
    assert!(!t.vault.path().join("docs").exists());
    assert!(t.entries().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn entries_are_removed_by_hand_or_by_retention() {
    let t = instance();
    for id in ["a", "b", "c"] {
        t.save(id, id).await;
        t.delete(&format!("/api/notes/{id}")).await;
    }
    let first = format!("/api/trash/{}", t.entries().await[0]["id"]);
    t.delete(&first).await;
    assert_eq!(t.call("DELETE", &first, json!({})).await.0, 404);
    assert_eq!(t.entries().await.len(), 2);
    assert_eq!(
        t.call("POST", "/api/trash/empty", json!({})).await,
        (200, json!({ "removed": 2 }))
    );
    assert!(t.entries().await.is_empty());

    t.save("d", "d").await;
    t.delete("/api/notes/d").await;
    let count = || {
        let conn = Connection::open(t.data.path().join("history.db")).unwrap();
        conn.query_row("SELECT COUNT(*) FROM trash", [], |r| r.get::<_, i64>(0))
            .unwrap()
    };
    Connection::open(t.data.path().join("history.db"))
        .unwrap()
        .execute("UPDATE trash SET at = 0", [])
        .unwrap();
    assert_eq!(count(), 1);
    let (_, handle) = start(t.data.path(), entry(t.vault.path(), GitMode::Off, Some(30)));
    handle.commit_pending().await;
    assert_eq!(count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failing_store_refuses_the_delete() {
    // The store opens and then fails to write.
    let t = seeded(&[("a.md", b"kept")], None);
    Connection::open(t.data.path().join("history.db"))
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER full BEFORE INSERT ON trash_file BEGIN SELECT RAISE(ABORT, 'full'); END",
        )
        .unwrap();
    let (status, _) = t.call("DELETE", "/api/notes/a", json!({})).await;
    assert_eq!(status, 500);
    assert_eq!(t.disk("a.md").unwrap(), b"kept");
    assert!(t.entries().await.is_empty());

    // The store does not open at all.
    let data = tempfile::tempdir().unwrap();
    let vault = tempfile::tempdir().unwrap();
    std::fs::create_dir(data.path().join("history.db")).unwrap();
    std::fs::write(vault.path().join("a.md"), "kept").unwrap();
    let (app, handle) = start(data.path(), entry(vault.path(), GitMode::Off, None));
    let t = Instance {
        app,
        handle,
        data,
        vault,
    };
    let (status, body) = t.call("DELETE", "/api/notes/a", json!({})).await;
    assert_eq!((status, &body["reason"]), (503, &json!("no-trash")));
    assert!(t.disk("a.md").is_some());
    let (status, _) = t
        .call("DELETE", "/api/notes/a", json!({ "permanent": true }))
        .await;
    assert_eq!(status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn health_says_it_has_history() {
    let t = instance();
    assert_eq!(t.call("GET", "/health", json!({})).await.1["history"], true);
}
