//! The `fluffmind` command on PATH (card A8, PRD-052 § 6): a link in a temporary
//! `~/.local/bin`, never over anything but a dangling Fluffmind link, Remove taking back only
//! that link, a desktop page only.
#![cfg(unix)]

use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::cli_path::CliPath;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

const ROUTE: &str = "/api/system/cli-path";

struct Desktop {
    root: tempfile::TempDir,
    app: Router,
}

impl Desktop {
    fn binary(&self) -> PathBuf {
        self.root
            .path()
            .join("Fluffmind.app/Contents/MacOS/fluffmind")
    }

    fn folder(&self) -> PathBuf {
        self.root.path().join("home/.local/bin")
    }

    fn link(&self) -> PathBuf {
        self.folder().join("fluffmind")
    }
}

/// An open solo desktop instance; `path` is the process `PATH`, `tweak` changes its config.
fn desktop(path: Option<&str>, tweak: impl FnOnce(&mut Config)) -> Desktop {
    // Not under the system temporary folder: an app run from there is refused.
    let root = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let data = root.path().join("data");
    let vault = root.path().join("vaults/notes");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&vault).unwrap();
    let binary = root.path().join("Fluffmind.app/Contents/MacOS/fluffmind");
    std::fs::create_dir_all(binary.parent().unwrap()).unwrap();
    std::fs::write(&binary, "bin").unwrap();
    let mut config = Config {
        vaults: vec![VaultEntry {
            id: "notes".into(),
            path: vault,
            ..Default::default()
        }],
        data_dir: Some(data),
        cli_path: Some(CliPath {
            binary,
            folder: root.path().join("home/.local/bin"),
            path: path.map(Into::into),
        }),
        ..Default::default()
    };
    tweak(&mut config);
    let app = router(config).unwrap();
    Desktop { root, app }
}

/// The app's page: `Sec-Fetch-Site: same-origin` unless `headers` says otherwise.
async fn call(app: &Router, method: Method, headers: &[(&str, &str)]) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method.clone()).uri(ROUTE);
    if !headers.iter().any(|(name, _)| *name == "sec-fetch-site") {
        builder = builder.header("sec-fetch-site", "same-origin");
    }
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let body = if method == Method::GET {
        Body::empty()
    } else {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
        Body::from("{}")
    };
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

fn target(link: &Path) -> PathBuf {
    std::fs::read_link(link).unwrap()
}

#[tokio::test]
async fn install_links_the_command_and_shows_the_path_line() {
    let d = desktop(Some("/usr/bin:/bin"), |_| {});
    let (status, before) = call(&d.app, Method::GET, &[]).await;
    assert_eq!(status, StatusCode::OK);
    let folder = d.folder().display().to_string();
    assert_eq!(
        before,
        json!({
            "installed": false,
            "removable": false,
            "taken": false,
            "path": d.link().display().to_string(),
            "onPath": false,
            "lines": [
                { "shell": "bash, zsh", "line": format!("export PATH=\"{folder}:$PATH\"") },
                { "shell": "fish", "line": format!("fish_add_path '{folder}'") },
            ],
        })
    );

    let (status, after) = call(&d.app, Method::POST, &[]).await;
    assert_eq!(status, StatusCode::OK, "{after}");
    assert_eq!(
        (&after["installed"], &after["removable"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(target(&d.link()), d.binary());
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(d.folder()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o755);
    // Again: nothing to do.
    let (status, again) = call(&d.app, Method::POST, &[]).await;
    assert_eq!(
        (status, &again["installed"]),
        (StatusCode::OK, &json!(true))
    );

    // The folder on PATH: no line to add.
    let d = desktop(None, |c| {
        let cli = c.cli_path.as_mut().unwrap();
        cli.path = Some(format!("/usr/bin:{}/", cli.folder.display()).into());
    });
    let (_, on) = call(&d.app, Method::GET, &[]).await;
    assert_eq!((&on["onPath"], &on["lines"]), (&json!(true), &Value::Null));
}

#[tokio::test]
async fn remove_takes_back_only_our_link() {
    let d = desktop(None, |_| {});
    // Nothing there: nothing to do.
    let (code, _) = call(&d.app, Method::DELETE, &[]).await;
    assert_eq!(code, StatusCode::OK);
    call(&d.app, Method::POST, &[]).await;
    let (code, after) = call(&d.app, Method::DELETE, &[]).await;
    assert_eq!(code, StatusCode::OK, "{after}");
    assert_eq!(after["installed"], false);
    assert!(std::fs::symlink_metadata(d.link()).is_err());
    assert!(d.binary().exists(), "the app stays");

    // Anything else there stays.
    std::fs::write(d.link(), "mine").unwrap();
    let (code, body) = call(&d.app, Method::DELETE, &[]).await;
    assert_eq!(
        (code, &body["reason"]),
        (StatusCode::CONFLICT, &json!("not-ours"))
    );
    assert_eq!(std::fs::read_to_string(d.link()).unwrap(), "mine");

    // The binary itself at that path (the Linux desktop archive in ~/.local): installed, kept.
    let d = desktop(None, |c| {
        let cli = c.cli_path.as_mut().unwrap();
        cli.folder = cli.binary.parent().unwrap().to_path_buf();
    });
    let (_, itself) = call(&d.app, Method::GET, &[]).await;
    assert_eq!(
        (&itself["installed"], &itself["removable"]),
        (&json!(true), &json!(false))
    );
    let (code, _) = call(&d.app, Method::DELETE, &[]).await;
    assert_eq!(code, StatusCode::CONFLICT);
    let (code, _) = call(&d.app, Method::POST, &[]).await;
    assert_eq!(code, StatusCode::OK);
    assert!(!std::fs::symlink_metadata(d.binary()).unwrap().is_symlink());
}

#[tokio::test]
async fn a_file_that_is_not_a_fluffmind_link_is_never_replaced() {
    let d = desktop(None, |_| {});
    std::fs::create_dir_all(d.folder()).unwrap();
    std::fs::write(d.link(), "#!/bin/sh\necho mine\n").unwrap();
    let (_, status) = call(&d.app, Method::GET, &[]).await;
    assert_eq!(
        (&status["installed"], &status["taken"]),
        (&json!(false), &json!(true))
    );
    let (code, body) = call(&d.app, Method::POST, &[]).await;
    assert_eq!(
        (code, &body["reason"]),
        (StatusCode::CONFLICT, &json!("exists"))
    );
    assert_eq!(
        std::fs::read_to_string(d.link()).unwrap(),
        "#!/bin/sh\necho mine\n"
    );
    assert!(!std::fs::symlink_metadata(d.link()).unwrap().is_symlink());

    // A link to another program: untouched too.
    std::fs::remove_file(d.link()).unwrap();
    let other = d.root.path().join("other-tool");
    std::os::unix::fs::symlink(&other, d.link()).unwrap();
    let (code, _) = call(&d.app, Method::POST, &[]).await;
    assert_eq!(code, StatusCode::CONFLICT);
    assert_eq!(target(&d.link()), other);

    // A link to another fluffmind that is there (Homebrew's, a dev build): someone's too.
    for live in ["opt/homebrew/bin/fluffmind", "dev/target/debug/fluffmind"] {
        std::fs::remove_file(d.link()).unwrap();
        let live = d.root.path().join(live);
        std::fs::create_dir_all(live.parent().unwrap()).unwrap();
        std::fs::write(&live, "another fluffmind").unwrap();
        std::os::unix::fs::symlink(&live, d.link()).unwrap();
        let (_, status) = call(&d.app, Method::GET, &[]).await;
        assert_eq!(status["taken"], true, "{}", live.display());
        let (code, body) = call(&d.app, Method::POST, &[]).await;
        assert_eq!(
            (code, &body["reason"]),
            (StatusCode::CONFLICT, &json!("exists"))
        );
        let (code, _) = call(&d.app, Method::DELETE, &[]).await;
        assert_eq!(code, StatusCode::CONFLICT);
        assert_eq!(target(&d.link()), live);
    }
}

#[tokio::test]
async fn an_old_fluffmind_link_is_replaced() {
    let d = desktop(None, |_| {});
    std::fs::create_dir_all(d.folder()).unwrap();
    // The app moved since: a dangling link to its old binary.
    std::os::unix::fs::symlink(
        "/Volumes/Old/Fluffmind.app/Contents/MacOS/fluffmind",
        d.link(),
    )
    .unwrap();
    let (_, before) = call(&d.app, Method::GET, &[]).await;
    assert_eq!(
        (&before["installed"], &before["taken"]),
        (&json!(false), &json!(false))
    );
    let (code, after) = call(&d.app, Method::POST, &[]).await;
    assert_eq!(code, StatusCode::OK, "{after}");
    assert_eq!(after["installed"], true);
    assert_eq!(target(&d.link()), d.binary());
}

#[tokio::test]
async fn an_app_run_from_a_temporary_place_is_refused() {
    let temp = std::env::temp_dir().join("Temp1_fluffmind-win-x64.zip/fluffmind");
    for binary in [
        "/private/var/folders/x/AppTranslocation/1/d/Fluffmind.app/Contents/MacOS/fluffmind",
        "/Volumes/Fluffmind/Fluffmind.app/Contents/MacOS/fluffmind",
        temp.to_str().unwrap(),
    ] {
        let d = desktop(None, |c| {
            c.cli_path.as_mut().unwrap().binary = PathBuf::from(binary);
        });
        let (code, body) = call(&d.app, Method::POST, &[]).await;
        assert_eq!(
            (code, &body["reason"]),
            (StatusCode::CONFLICT, &json!("temporary")),
            "{binary}"
        );
        assert!(!d.folder().exists());
    }
}

#[tokio::test]
async fn only_the_desktop_page_reaches_it() {
    let d = desktop(None, |_| {});
    // Not the app's own origin (a sibling site, a typed URL, a tool without fetch metadata): no
    // route. Another site, a proxy or another host name: 403, as every desktop route.
    for (headers, expected) in [
        (
            &[("sec-fetch-site", "cross-site")][..],
            StatusCode::FORBIDDEN,
        ),
        (
            &[("sec-fetch-site", "same-site")][..],
            StatusCode::NOT_FOUND,
        ),
        (&[("sec-fetch-site", "none")][..], StatusCode::NOT_FOUND),
        (
            &[("x-forwarded-for", "10.0.0.1")][..],
            StatusCode::FORBIDDEN,
        ),
        (
            &[("host", "fluffmind.example.com")][..],
            StatusCode::FORBIDDEN,
        ),
    ] {
        for method in [Method::GET, Method::POST, Method::DELETE] {
            let (status, _) = call(&d.app, method.clone(), headers).await;
            assert_eq!(status, expected, "{method} {headers:?}");
        }
    }
    assert!(!d.folder().exists());

    // A server (non-loopback bind), an open instance, or none given (a container): no route.
    for tweak in [
        (|c: &mut Config| c.secure_cookie = true) as fn(&mut Config),
        |c| c.allow_open = true,
        |c| c.cli_path = None,
    ] {
        let d = desktop(None, tweak);
        for method in [Method::GET, Method::POST, Method::DELETE] {
            let (status, _) = call(&d.app, method, &[]).await;
            assert_eq!(status, StatusCode::NOT_FOUND);
        }
        assert!(!d.folder().exists());
    }
}
