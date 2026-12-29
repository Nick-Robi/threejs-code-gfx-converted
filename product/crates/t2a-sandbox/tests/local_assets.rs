use std::fs;
use std::path::{Path, PathBuf};

use t2a_sandbox::LoopbackServer;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

async fn get(port: u16, path: &str) -> (String, Vec<u8>) {
    let mut stream = TcpStream::connect(format!("127.0.0.1:{port}"))
        .await
        .expect("connect loopback");
    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await.expect("write");
    let mut resp = Vec::new();
    stream.read_to_end(&mut resp).await.expect("read");
    let split = resp
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("response head");
    let head = String::from_utf8_lossy(&resp[..split]).to_ascii_lowercase();
    (head, resp[split + 4..].to_vec())
}

#[cfg(windows)]
fn link_dir(target: &Path, link: &Path) {
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .status()
        .expect("mklink");
    assert!(status.success());
}

#[cfg(unix)]
fn link_dir(target: &Path, link: &Path) {
    std::os::unix::fs::symlink(target, link).expect("symlink");
}

fn fixture_tree(name: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("t2a-local-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let root = base.join("root");
    fs::create_dir_all(root.join("tex")).expect("root");
    fs::create_dir_all(base.join("outside")).expect("outside");
    fs::write(root.join("tex/lace.webp"), [9u8, 8, 7]).expect("asset");
    fs::write(root.join("notes.txt"), b"private").expect("unlisted type");
    fs::write(base.join("secret.bin"), b"secret").expect("sibling");
    fs::write(base.join("outside/secret.bin"), b"secret").expect("linked");
    link_dir(&base.join("outside"), &root.join("jump"));
    (base, root)
}

#[tokio::test]
async fn local_route_serves_only_known_files_inside_the_chosen_root() {
    let (base, root) = fixture_tree("confined");
    let server = LoopbackServer::start().await.expect("start");
    let port = server.port();

    let (head, _) = get(port, "/local/tex/lace.webp").await;
    assert!(head.starts_with("http/1.1 404"), "closed until a root is chosen");

    server.set_local_root(&root).expect("root accepted");
    let (head, body) = get(port, "/local/tex/lace.webp").await;
    assert!(head.starts_with("http/1.1 200"));
    assert!(head.contains("content-type: image/webp"));
    assert_eq!(body, [9u8, 8, 7]);

    for escape in [
        "/local/..%2Fsecret.bin",
        "/local/tex/..%2F..%2Fsecret.bin",
        "/local/..%5Csecret.bin",
        "/local/jump/secret.bin",
        "/local/C:%2FWindows%2Fwin.ini",
        "/local/notes.txt",
        "/local/tex",
    ] {
        let (head, body) = get(port, escape).await;
        assert!(head.starts_with("http/1.1 404"), "{escape} answered {head}");
        assert!(!body.windows(6).any(|w| w == b"secret"), "{escape} leaked");
    }

    assert!(server.set_local_root(&base.join("missing")).is_err());
    fs::remove_dir(root.join("jump")).or_else(|_| fs::remove_file(root.join("jump"))).expect("unlink");
    let _ = fs::remove_dir_all(&base);
}
