//! App-wide Settings → Agents (card A4, PRD-052 § 5, ADR-034 § 8): the owned-vault list, agent
//! access off by default, and the desktop switch that connects the command line
//! (`credentials.toml`), which a server install never writes.

use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::agent::{link_desktop, CliLink};
use fluffmind_server::auth::{hash_secret, Store};
use fluffmind_server::config::{load_entries, VaultEntry};
use fluffmind_server::server::{router, Config};
use fluffmind_server::team::{bootstrap_admin, Role, Subject};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

const ORIGIN: &str = "http://127.0.0.1:8788";
const PASSWORD: &str = "correct horse battery";

async fn call(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
    auth: Option<&str>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method.clone()).uri(uri);
    if method != Method::GET {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    if let Some(auth) = auth {
        builder = match auth.starts_with("fm_session=") {
            true => builder.header(header::COOKIE, auth),
            false => builder.header(header::AUTHORIZATION, format!("Bearer {auth}")),
        };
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

struct Solo {
    _root: tempfile::TempDir,
    data: PathBuf,
    credentials: PathBuf,
    app: Router,
}

/// An open solo instance on two vaults; `secure_cookie` = a non-loopback bind (a server).
fn solo(secure_cookie: bool) -> Solo {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let vaults = ["notes", "work"].map(|id| {
        let path = root.path().join("vaults").join(id);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("hello.md"), "# Hello\n").unwrap();
        VaultEntry {
            id: id.into(),
            path,
            ..Default::default()
        }
    });
    // Outside the data dir, like the user's config dir.
    let credentials = root.path().join("config/fluffmind/credentials.toml");
    let app = router(Config {
        vaults: vaults.to_vec(),
        data_dir: Some(data.clone()),
        secure_cookie,
        cli_link: Some(CliLink {
            origin: ORIGIN.into(),
            credentials: credentials.clone(),
            name: "cli@laptop".into(),
        }),
        ..Default::default()
    })
    .unwrap();
    Solo {
        _root: root,
        data,
        credentials,
        app,
    }
}

fn entries(path: &Path) -> Vec<Value> {
    let text = std::fs::read_to_string(path).unwrap();
    let file: toml::Value = toml::from_str(&text).unwrap();
    let list = file
        .get("credential")
        .cloned()
        .unwrap_or(toml::Value::Array(vec![]));
    serde_json::to_value(list)
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

#[tokio::test]
async fn a_fresh_data_dir_lists_every_vault_off_and_its_tokens_get_403() {
    let s = solo(false);
    let (status, list) = call(&s.app, Method::GET, "/api/agent/vaults", None, None).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(
        list,
        json!({ "desktop": true, "vaults": [
            { "id": "notes", "name": "notes", "agentEnabled": false, "role": "owner" },
            { "id": "work", "name": "work", "agentEnabled": false, "role": "owner" },
        ] })
    );
    // A token made while the vault was on stops when it is off (the default).
    let store = Store::open(&s.data).unwrap();
    store.set_agent_enabled("notes", true).unwrap();
    let (_, token) = store
        .create_agent_token("notes", "old", Role::Read, None)
        .unwrap();
    store.set_agent_enabled("notes", false).unwrap();
    let (status, _) = call(
        &s.app,
        Method::GET,
        "/api/agent/workspace",
        None,
        Some(&token),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(!s.credentials.exists(), "nothing written before a switch");
}

#[tokio::test]
async fn the_desktop_switch_connects_and_disconnects_the_command_line() {
    let s = solo(false);
    // Someone else's entries stay as they are.
    let other = "[[credential]]\norigin = \"https://notes.example.com\"\nvault = \"notes\"\ntoken = \"fm_agent_other\"\n";
    std::fs::create_dir_all(s.credentials.parent().unwrap()).unwrap();
    std::fs::write(&s.credentials, other).unwrap();

    let on = json!({ "agentEnabled": true });
    let (status, body) = call(
        &s.app,
        Method::PATCH,
        "/api/vaults/notes/agent",
        Some(on),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["agentEnabled"], true);
    assert_eq!(body["tokens"][0]["name"], "cli@laptop");
    assert_eq!(body["tokens"][0]["scope"], "write");
    let list = entries(&s.credentials);
    assert_eq!(list.len(), 2, "{list:?}");
    let mine = list.iter().find(|c| c["origin"] == ORIGIN).unwrap();
    assert_eq!(mine["vault"], "notes");
    let token = mine["token"].as_str().unwrap().to_string();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&s.credentials)
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    // The stored token works, for that vault only.
    let (status, workspace) = call(
        &s.app,
        Method::GET,
        "/api/agent/workspace",
        None,
        Some(&token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{workspace}");
    assert_eq!(
        (workspace["id"].as_str(), workspace["scope"].as_str()),
        (Some("notes"), Some("write"))
    );
    let (_, list) = call(&s.app, Method::GET, "/api/agent/vaults", None, None).await;
    assert_eq!(list["vaults"][0]["agentEnabled"], true);
    assert_eq!(list["vaults"][1]["agentEnabled"], false);

    // On again: a new token replaces the stored one, which is revoked.
    let (status, _) = call(
        &s.app,
        Method::PATCH,
        "/api/vaults/notes/agent",
        Some(json!({ "agentEnabled": true })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &s.app,
        Method::GET,
        "/api/agent/workspace",
        None,
        Some(&token),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let token = entries(&s.credentials)
        .iter()
        .find(|c| c["origin"] == ORIGIN)
        .unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();

    // Off: the token is revoked (401, not the 403 of a vault turned off) and its entry gone.
    let off = json!({ "agentEnabled": false });
    let (status, body) = call(
        &s.app,
        Method::PATCH,
        "/api/vaults/notes/agent",
        Some(off),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = call(
        &s.app,
        Method::GET,
        "/api/agent/workspace",
        None,
        Some(&token),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let list = entries(&s.credentials);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0]["token"], "fm_agent_other");
}

#[tokio::test]
async fn a_server_install_writes_no_file_outside_its_data_dir() {
    let s = solo(true);
    let (_, list) = call(&s.app, Method::GET, "/api/agent/vaults", None, None).await;
    assert_eq!(list["desktop"], false);
    let (status, body) = call(
        &s.app,
        Method::PATCH,
        "/api/vaults/notes/agent",
        Some(json!({ "agentEnabled": true })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({ "agentEnabled": true, "tokens": [] }));
    assert!(!s.credentials.exists());
    assert!(!s.credentials.parent().unwrap().exists());
}

/// Review of #353: a switch that could not write `credentials.toml` stays off, with no live
/// `cli@<host>` token left behind.
#[tokio::test]
async fn a_switch_that_cannot_connect_the_command_line_stays_off() {
    let s = solo(false);
    // `config` is a file: `config/fluffmind/` cannot be made.
    std::fs::write(s.credentials.parent().unwrap().parent().unwrap(), "x").unwrap();
    let on = json!({ "agentEnabled": true });
    let (status, _) = call(
        &s.app,
        Method::PATCH,
        "/api/vaults/notes/agent",
        Some(on),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let (_, state) = call(&s.app, Method::GET, "/api/vaults/notes/agent", None, None).await;
    assert_eq!(state["agentEnabled"], false);
    let tokens = state["tokens"].as_array().unwrap();
    assert!(
        tokens.iter().all(|t| !t["revokedAt"].is_null()),
        "{tokens:?}"
    );
}

/// Review of #353: the switch touches only its own `cli@<host>` tokens: a token given to
/// `agent login` by hand stays live, and off revokes `cli@<host>` even after `agent logout`.
#[tokio::test]
async fn the_switch_revokes_only_its_own_tokens() {
    let s = solo(false);
    let store = Store::open(&s.data).unwrap();
    store.set_agent_enabled("notes", true).unwrap();
    let (_, mine) = store
        .create_agent_token("notes", "laptop", Role::Write, None)
        .unwrap();
    std::fs::create_dir_all(s.credentials.parent().unwrap()).unwrap();
    let file =
        format!("[[credential]]\norigin = \"{ORIGIN}\"\nvault = \"notes\"\ntoken = \"{mine}\"\n");
    std::fs::write(&s.credentials, &file).unwrap();
    let live = |name: &str| {
        store
            .agent_tokens(Some("notes"))
            .unwrap()
            .into_iter()
            .filter(|t| t["name"] == name && t["revokedAt"].is_null())
            .count()
    };

    let set = |on: bool| {
        call(
            &s.app,
            Method::PATCH,
            "/api/vaults/notes/agent",
            Some(json!({ "agentEnabled": on })),
            None,
        )
    };
    assert_eq!(set(true).await.0, StatusCode::OK);
    assert_eq!(
        (live("laptop"), live("cli@laptop")),
        (1, 1),
        "the hand-made token stays live"
    );
    let (status, _) = call(
        &s.app,
        Method::GET,
        "/api/agent/workspace",
        None,
        Some(&mine),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // `agent logout`: the entry is gone, the token is not; off still revokes it.
    std::fs::write(&s.credentials, "").unwrap();
    assert_eq!(set(false).await.0, StatusCode::OK);
    assert_eq!((live("laptop"), live("cli@laptop")), (1, 0));

    // Off keeps an entry that is not one of its tokens.
    store.set_agent_enabled("notes", true).unwrap();
    std::fs::write(&s.credentials, &file).unwrap();
    assert_eq!(set(false).await.0, StatusCode::OK);
    assert_eq!(entries(&s.credentials).len(), 1);
    assert_eq!(live("laptop"), 1);
}

#[tokio::test]
async fn agent_login_desktop_does_what_the_switch_does_for_one_vault() {
    let s = solo(false);
    std::fs::write(
        s.data.join("fluffmind.toml"),
        "[[vaults]]\nid = \"notes\"\npath = \"../vaults/notes\"\n",
    )
    .unwrap();
    let link = CliLink {
        origin: ORIGIN.into(),
        credentials: s.credentials.clone(),
        name: "cli@laptop".into(),
    };
    assert!(link_desktop(&s.data, "nope", &link)
        .unwrap_err()
        .contains("Unknown vault"));
    link_desktop(&s.data, "notes", &link).unwrap();
    let list = entries(&s.credentials);
    assert_eq!(list.len(), 1);
    let token = list[0]["token"].as_str().unwrap();
    let (status, _) = call(
        &s.app,
        Method::GET,
        "/api/agent/workspace",
        None,
        Some(token),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_team_member_sees_only_the_vaults_they_own() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    for vault in ["handbook", "archive"] {
        std::fs::create_dir_all(root.path().join("vaults").join(vault)).unwrap();
    }
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("fluffmind.toml"),
        "[auth]\nmode = \"users\"\n\n[[vaults]]\nid = \"handbook\"\nname = \"Handbook\"\npath = \"../vaults/handbook\"\n\n[[vaults]]\nid = \"archive\"\npath = \"../vaults/archive\"\n",
    )
    .unwrap();
    bootstrap_admin(&data, Some("admin@example.org"), Some(PASSWORD)).unwrap();
    let store = Store::open(&data).unwrap();
    let hash = hash_secret(PASSWORD).unwrap();
    for (who, role) in [("writer", Role::Write), ("owner", Role::Owner)] {
        let id = store
            .create_user(&format!("{who}@example.org"), who, Some(&hash), false)
            .unwrap();
        store
            .set_grant("handbook", Subject::User(id), role)
            .unwrap();
    }
    let credentials = root.path().join("credentials.toml");
    let app = router(Config {
        vaults: load_entries(&data).unwrap(),
        users: true,
        data_dir: Some(data.clone()),
        cli_link: Some(CliLink {
            origin: ORIGIN.into(),
            credentials: credentials.clone(),
            name: "cli@laptop".into(),
        }),
        ..Default::default()
    })
    .unwrap();
    let sign_in = |who: &'static str| {
        let app = app.clone();
        async move {
            let request = Request::builder()
                .method(Method::POST)
                .uri("/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "email": format!("{who}@example.org"), "password": PASSWORD })
                        .to_string(),
                ))
                .unwrap();
            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{who}");
            let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
            cookie.split(';').next().unwrap().to_string()
        }
    };
    let ids = |list: &Value| -> Vec<String> {
        list["vaults"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["id"].as_str().unwrap().to_string())
            .collect()
    };

    let writer = sign_in("writer").await;
    let (status, list) = call(&app, Method::GET, "/api/agent/vaults", None, Some(&writer)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list, json!({ "desktop": false, "vaults": [] }));
    let (status, _) = call(
        &app,
        Method::PATCH,
        "/api/vaults/handbook/agent",
        Some(json!({ "agentEnabled": true })),
        Some(&writer),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let owner = sign_in("owner").await;
    let (_, list) = call(&app, Method::GET, "/api/agent/vaults", None, Some(&owner)).await;
    assert_eq!(
        list["vaults"],
        json!([{ "id": "handbook", "name": "Handbook", "agentEnabled": false, "role": "owner" }])
    );
    let admin = sign_in("admin").await;
    let (_, list) = call(&app, Method::GET, "/api/agent/vaults", None, Some(&admin)).await;
    assert_eq!(ids(&list), ["handbook", "archive"]);
    // Team mode is never a desktop: the switch writes no credential.
    let (status, _) = call(
        &app,
        Method::PATCH,
        "/api/vaults/handbook/agent",
        Some(json!({ "agentEnabled": true })),
        Some(&owner),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!credentials.exists());
    // `agent login --desktop` refuses a team-mode data dir.
    let link = CliLink {
        origin: ORIGIN.into(),
        credentials: credentials.clone(),
        name: "cli@laptop".into(),
    };
    assert!(link_desktop(&data, "handbook", &link)
        .unwrap_err()
        .starts_with("Team mode"));
    assert!(!credentials.exists());
}
