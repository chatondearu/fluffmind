use std::path::PathBuf;

use super::*;
use crate::server::Config;

#[test]
fn conflict_copies_keep_the_extension() {
    // 2026-12-13 10:15:00 UTC.
    let secs = 1_797_156_900;
    assert_eq!(
        conflict_name("notes/idea.md", "nas", secs, 0),
        "notes/idea.conflict-nas-20261213-101500.md"
    );
    assert_eq!(
        conflict_name("photo.png", "nas", secs, 2),
        "photo.conflict-nas-20261213-101500-2.png"
    );
    assert_eq!(
        conflict_name("Makefile", "nas", secs, 0),
        "Makefile.conflict-nas-20261213-101500"
    );
}

#[test]
fn only_plain_relative_remote_paths_are_safe() {
    for ok in ["a.md", "notes/a b.md", "x/y/z.canvas"] {
        assert!(safe_path(ok), "{ok}");
    }
    for bad in [
        "",
        "/a.md",
        "a//b.md",
        "../a.md",
        "a/../b.md",
        "./a.md",
        "a\\b.md",
    ] {
        assert!(!safe_path(bad), "{bad}");
    }
}

/// A solo instance with vault `notes` and a two-way `folder` target `nas` on `remote/`.
fn setup() -> (tempfile::TempDir, Shared, PathBuf, PathBuf) {
    setup_scheduled(false)
}

/// `setup`, with the targets' own tasks when `sync_scheduler`.
fn setup_scheduled(sync_scheduler: bool) -> (tempfile::TempDir, Shared, PathBuf, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    for dir in ["data", "notes", "remote"] {
        std::fs::create_dir_all(base.join(dir)).unwrap();
    }
    let toml = format!(
        "[modules]\nenabled = [\"folder\"]\n\n[[vaults]]\nid = \"notes\"\npath = \"../notes\"\nmodules = [\"folder\"]\n\n[[vaults.sync]]\nid = \"nas\"\nkind = \"folder\"\nmode = \"sync\"\nfolder = \"{}\"\n",
        base.join("remote").display()
    );
    std::fs::write(base.join("data/fluffmind.toml"), toml).unwrap();
    let state = crate::server::state(Config {
        vaults: crate::config::load_entries(&base.join("data")).unwrap(),
        data_dir: Some(base.join("data")),
        editable_vaults: true,
        test_module: true,
        sync_scheduler,
        ..Default::default()
    })
    .unwrap();
    (root, state, base.join("notes"), base.join("remote"))
}

#[tokio::test]
async fn a_pull_waits_for_the_vault_lock() {
    let (_root, state, notes, remote) = setup();
    std::fs::write(remote.join("a.md"), "# A\n").unwrap();
    let vault = server::vault(&state, "notes").unwrap();
    // A move job (ADR-028) holds the lock: the run lists and plans, then waits.
    let held = vault.write_lock().lock_owned().await;
    let task = tokio::spawn({
        let state = state.clone();
        async move { run(&state, "notes", "nas", None).await.map(|o| o.status) }
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!task.is_finished());
    assert!(!notes.join("a.md").exists());
    drop(held);
    assert_eq!(task.await.unwrap().unwrap(), "ok");
    assert_eq!(
        std::fs::read_to_string(notes.join("a.md")).unwrap(),
        "# A\n"
    );
}

/// PR 449 review: the target's task, asleep until a long backoff ends, follows the schedule a
/// run asked by the app left.
#[tokio::test]
async fn an_asked_run_wakes_the_task_that_sleeps_in_a_backoff() {
    let (_root, state, notes, remote) = setup_scheduled(true);
    let interval = Duration::from_secs(2);
    let slot = state.syncs.slot("notes", "nas", interval);
    // The run on start is over once the next one is no longer due.
    while slot.timing().is_due(Instant::now()) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    {
        let mut timing = slot.timing();
        timing.reset(Instant::now(), interval);
        for _ in 0..10 {
            timing.finished(Instant::now(), Ended::Failed);
        }
    }
    slot.wake.notify_one();
    // The task reads the far deadline and sleeps.
    tokio::time::sleep(Duration::from_millis(100)).await;
    asked(&state, "notes", "nas").await;
    // Not written through the app: only the interval's run, 2 s on, can send it.
    std::fs::write(notes.join("later.md"), "later").unwrap();
    for _ in 0..500 {
        if remote.join("later.md").exists() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the task still sleeps to the backoff's deadline");
}

#[tokio::test]
async fn engine_writes_never_schedule_a_run() {
    let (_root, state, notes, remote) = setup();
    std::fs::write(remote.join("a.md"), "# A\n").unwrap();
    let mut events = state.events.subscribe();
    assert_eq!(
        run(&state, "notes", "nas", None).await.unwrap().status,
        "ok"
    );
    assert!(notes.join("a.md").exists());
    // The pull is announced to the SPA, and the target's status.
    let first = events.try_recv().unwrap();
    assert_eq!((first.change, first.id.as_deref()), ("created", Some("a")));
    let last = events.try_recv().unwrap();
    assert_eq!((last.change, last.id.as_deref()), ("sync", Some("nas")));
    // Next run by interval, not 2 min after the pull.
    let slot = state.syncs.slot("notes", "nas", Duration::from_secs(300));
    let due = slot.timing().due().unwrap();
    assert!(due > Instant::now() + Duration::from_secs(240));
    // A write through the app does arm the debounce.
    state.emit(
        &crate::snapshot::Actor::INSTANCE,
        "notes",
        "changed",
        Some("a"),
    );
    let due = slot.timing().due().unwrap();
    assert!(due < Instant::now() + Duration::from_secs(150));
    // And the second run has nothing to do: the pulled file is in `sync_state`.
    let outcome = run(&state, "notes", "nas", None).await.unwrap();
    assert_eq!(outcome.summary["pushed"], 0, "{}", outcome.summary);
    assert_eq!(outcome.summary["pulled"], 0, "{}", outcome.summary);
}

#[tokio::test]
async fn a_local_file_over_the_cap_is_hashed_streamed_but_never_uploaded() {
    let (_root, state, notes, remote) = setup();
    // Sparse: no 25 MiB written, but the engine sees its full size.
    let big = std::fs::File::create(notes.join("video.mp4")).unwrap();
    big.set_len(PUSH_CAP + 1).unwrap();
    std::fs::write(notes.join("a.md"), "a").unwrap();
    let outcome = run(&state, "notes", "nas", None).await.unwrap();
    assert_eq!(outcome.status, "ok", "{}", outcome.summary);
    assert_eq!(
        outcome.summary["skipped"],
        json!([{ "path": "video.mp4", "reason": "too-large" }])
    );
    assert!(remote.join("a.md").exists() && !remote.join("video.mp4").exists());
    // The streamed hash matches the whole file's.
    let vault = server::vault(&state, "notes").unwrap();
    let (streamed, file) = vault.sync_hash("video.mp4").await.unwrap().unwrap();
    assert_eq!(file.size, PUSH_CAP + 1);
    let whole = std::fs::read(notes.join("video.mp4")).unwrap();
    assert_eq!(streamed, hash(&whole));
}

/// Review #329 m1: a file over the cap is never read by a run (not even hashed): an unreadable
/// one still gives `too-large`, not a read error.
#[cfg(unix)]
#[tokio::test]
async fn a_file_over_the_cap_is_not_read_on_each_run() {
    use std::os::unix::fs::PermissionsExt;
    let (_root, state, notes, _remote) = setup();
    let path = notes.join("video.mp4");
    std::fs::File::create(&path)
        .unwrap()
        .set_len(PUSH_CAP + 1)
        .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    let readable = std::fs::File::open(&path).is_ok();
    let outcome = run(&state, "notes", "nas", None).await.unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    if readable {
        // Root reads anything: the proof does not hold here.
        return;
    }
    assert_eq!(outcome.status, "ok", "{}", outcome.summary);
    assert_eq!(
        outcome.summary["skipped"],
        json!([{ "path": "video.mp4", "reason": "too-large" }])
    );
}

/// Review #329 m5: a file the walk listed but gone when read (a save that deletes then
/// recreates) is unknown for the run, never a delete.
#[tokio::test]
async fn a_file_gone_between_walk_and_read_is_unknown() {
    let (_root, state, notes, _remote) = setup();
    std::fs::write(notes.join("a.md"), "a").unwrap();
    run(&state, "notes", "nas", None).await.unwrap();
    let (_, target, spec) = find(&state, "notes", "nas").unwrap();
    let vault = server::vault(&state, "notes").unwrap();
    let store = state.store().unwrap();
    let settings = settings_for(spec.module, &target, Vec::new(), net::Rule::Open);
    let backend: Arc<dyn SyncBackend> = Arc::from((spec.build)(&settings).unwrap());
    let mut run = Run {
        state: &state,
        vault_id: "notes",
        target: &target,
        location: "",
        vault: &vault,
        store,
        raw: backend.clone(),
        backend,
        settings,
        counts: Counts::default(),
        skipped: Vec::new(),
        errors: Vec::new(),
        conflicts: Vec::new(),
        names: HashSet::new(),
        plain: Default::default(),
    };
    let files = vault.sync_files().await.unwrap();
    let rows = store.sync_state("notes", "nas").unwrap();
    // Rewritten (so the cached hash does not apply) then gone before the read.
    std::fs::remove_file(notes.join("a.md")).unwrap();
    let files: Vec<SyncFile> = files
        .into_iter()
        .map(|f| SyncFile {
            size: f.size + 1,
            ..f
        })
        .collect();
    let (local, unknown) = run.hashed(files, &rows).await;
    assert!(local.is_empty());
    assert!(unknown.contains("a.md"));
    assert!(run.errors.is_empty());
}
