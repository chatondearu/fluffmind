//! Desktop light mode: a second `fluffmind` run reuses a running one, never another program.
//! The opener is injected: the run passes the window or the browser, a test only records it.

use std::sync::{Arc, Mutex};

use fluffmind_server::desktop::reuse_running;
use fluffmind_server::server::{router, Config};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn reuse(port: u16) -> (bool, Option<String>) {
    let opened = Arc::new(Mutex::new(None));
    let seen = opened.clone();
    let reused = reuse_running("127.0.0.1", port, move |url| {
        *seen.lock().unwrap() = Some(url.to_string())
    })
    .await;
    let url = opened.lock().unwrap().clone();
    (reused, url)
}

#[tokio::test]
async fn a_running_fluffmind_is_opened_again() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = router(Config::default()).unwrap();
    // Dropped with the test's runtime.
    tokio::spawn(async move { axum::serve(listener, app).await });

    let (reused, url) = reuse(port).await;
    assert!(reused);
    assert_eq!(url, Some(format!("http://127.0.0.1:{port}/")));
}

#[tokio::test]
async fn another_program_on_the_port_is_not_reused() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut request = [0u8; 1024];
            let _ = socket.read(&mut request).await;
            let _ = socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\n{\"ok\":true}")
                .await;
        }
    });

    assert_eq!(reuse(port).await, (false, None));
}

#[tokio::test]
async fn a_free_port_is_not_reused() {
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap().port()
    };
    assert_eq!(reuse(port).await, (false, None));
}
