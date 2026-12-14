//! Built-in modules on a solo instance (ADR-031 § 1, PRD-050 Q9a): a module is off until the
//! owner enables it for the instance, then switched per vault; off means absent (404).

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::config::load_entries;
use fluffmind_server::server::{router, Config};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

const TOML: &str =
    "# mine\n[[vaults]]\nid = \"notes\" # my notes\npath = \"../notes\"\n\n[[vaults]]\nid = \"work\"\npath = \"../work\"\n";

fn solo(test_module: bool) -> (tempfile::TempDir, Router) {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    for dir in ["data", "notes", "work"] {
        std::fs::create_dir_all(root.path().join(dir)).unwrap();
    }
    std::fs::write(data.join("fluffmind.toml"), TOML).unwrap();
    let app = router(Config {
        vaults: load_entries(&data).unwrap(),
        data_dir: Some(data),
        editable_vaults: true,
        test_module,
        ..Default::default()
    })
    .unwrap();
    (root, app)
}

async fn call(app: &Router, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if body.is_some() {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
    let response = app
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn the_shipped_modules_start_off() {
    let (_root, app) = solo(false);
    let (status, modules) = call(&app, Method::GET, "/api/modules", None).await;
    assert_eq!(status, StatusCode::OK);
    let ids: Vec<&str> = modules
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["webdav", "s3"]);
    for module in modules.as_array().unwrap() {
        assert_eq!(module["network"], true, "{module}");
        assert_eq!(module["instance"], false, "{module}");
        // Both are sync backends: the Synchronisation tab offers them (sync-4).
        assert_eq!(module["sync"], true, "{module}");
        assert!(module["vaults"]
            .as_object()
            .unwrap()
            .values()
            .all(|on| on == false));
    }
    // Their sync targets are absent until one is on (ADR-031 § 1.4).
    let (status, _) = call(&app, Method::GET, "/api/vaults/notes/sync/targets", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let on = Some(json!({ "enabled": true }));
    for uri in ["/api/admin/modules/test", "/api/vaults/notes/modules/test"] {
        let (status, _) = call(&app, Method::PUT, uri, on.clone()).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
}

#[tokio::test]
async fn the_owner_enables_a_module_then_switches_it_per_vault() {
    let (root, app) = solo(true);
    let toml = || std::fs::read_to_string(root.path().join("data/fluffmind.toml")).unwrap();
    let on = || Some(json!({ "enabled": true }));
    let probe = "/api/vaults/notes/modules/test/status";

    // Off for the instance by default (Q9a): listed for the owner, absent everywhere else.
    let (_, list) = call(&app, Method::GET, "/api/modules", None).await;
    let test = list
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "test")
        .unwrap();
    assert_eq!(test["instance"], false);
    assert_eq!(test["sync"], false);
    assert_eq!(test["vaults"], json!({ "notes": false, "work": false }));
    assert_eq!(
        call(&app, Method::GET, probe, None).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, _) = call(&app, Method::PUT, "/api/vaults/notes/modules/test", on()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // The instance switch: `[modules] enabled` gains it, comments kept.
    let (status, module) = call(&app, Method::PUT, "/api/admin/modules/test", on()).await;
    assert_eq!(status, StatusCode::OK, "{module}");
    assert_eq!(module["instance"], true);
    let text = toml();
    assert!(text.contains("enabled = [\"test\"]"), "{text}");
    assert!(
        text.starts_with("# mine\n") && text.contains("# my notes"),
        "{text}"
    );
    // Still off for each vault until switched there.
    assert_eq!(
        call(&app, Method::GET, probe, None).await.0,
        StatusCode::NOT_FOUND
    );

    // The vault switch: only that entry gains `modules`.
    let (status, module) = call(&app, Method::PUT, "/api/vaults/notes/modules/test", on()).await;
    assert_eq!(status, StatusCode::OK, "{module}");
    assert_eq!(module["vaults"], json!({ "notes": true, "work": false }));
    let text = toml();
    assert_eq!(text.matches("modules = [\"test\"]").count(), 1, "{text}");
    assert_eq!(call(&app, Method::GET, probe, None).await.0, StatusCode::OK);
    assert_eq!(
        call(
            &app,
            Method::GET,
            "/api/vaults/work/modules/test/status",
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    // The vault stays open (a switch is no entry change); it serves notes as before.
    assert_eq!(
        call(&app, Method::GET, "/api/notes?vault=notes", None)
            .await
            .0,
        StatusCode::OK
    );

    // Off for the instance hides it on every vault and keeps the switch; on restores it.
    let off = Some(json!({ "enabled": false }));
    call(&app, Method::PUT, "/api/admin/modules/test", off).await;
    assert!(toml().contains("modules = [\"test\"]"));
    assert_eq!(
        call(&app, Method::GET, probe, None).await.0,
        StatusCode::NOT_FOUND
    );
    call(&app, Method::PUT, "/api/admin/modules/test", on()).await;
    assert_eq!(call(&app, Method::GET, probe, None).await.0, StatusCode::OK);
}
