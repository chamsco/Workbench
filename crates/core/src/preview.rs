//! A web app a stream built, served from its folder so the in-app browser can run it (Charles,
//! 10 Dec: "make a Pong game" ends in a card with a Play button that starts the app beside the
//! stream).
//!
//! A plain `file://` page breaks as soon as it loads a module, fetches a file or asks for a
//! service worker, so the folder is served over http on 127.0.0.1, on a port the system picks.
//! Only files inside the folder are served. Dropping the [`Served`] stops the server.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// A folder being served. Stops when dropped.
pub struct Served {
    pub port: u16,
    pub dir: PathBuf,
    stop: Arc<AtomicBool>,
}

impl Served {
    /// The page to open: `entry` (a file in the folder) on this server.
    pub fn url(&self, entry: &str) -> String {
        format!("http://127.0.0.1:{}/{}", self.port, entry.trim_start_matches('/'))
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Wakes the accept loop so it sees the flag.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

/// Serves `dir` on 127.0.0.1 until the returned value is dropped.
pub fn serve(dir: &Path) -> std::io::Result<Served> {
    let dir = dir.canonicalize()?;
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let (root, flag) = (dir.clone(), stop.clone());
    std::thread::Builder::new().name(format!("preview:{port}")).spawn(move || {
        for conn in listener.incoming() {
            if flag.load(Ordering::Relaxed) {
                break;
            }
            let Ok(conn) = conn else { continue };
            let root = root.clone();
            std::thread::spawn(move || answer(conn, &root, port));
        }
    })?;
    Ok(Served { port, dir, stop })
}

/// The file a request path names inside `root`, or None when it would leave the folder.
pub fn resolve(root: &Path, path: &str) -> Option<PathBuf> {
    let path = path.split(['?', '#']).next().unwrap_or("");
    let path = decode(path);
    let mut out = root.to_path_buf();
    for c in Path::new(path.trim_start_matches('/')).components() {
        match c {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if out.is_dir() {
        out.push("index.html");
    }
    // A link inside the folder can still point out of it.
    let real = out.canonicalize().ok()?;
    real.starts_with(root).then_some(real)
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether a request's Host is this server, so a page elsewhere cannot reach it through a
/// rebound DNS name.
pub fn host_ok(host: &str, port: u16) -> bool {
    host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
}

fn answer(mut conn: TcpStream, root: &Path, port: u16) {
    let _ = conn.set_read_timeout(Some(Duration::from_secs(10)));
    let mut first = String::new();
    let mut host: Option<String> = None;
    {
        let mut r = BufReader::new(&conn);
        if r.read_line(&mut first).is_err() {
            return;
        }
        let mut line = String::new();
        while r.read_line(&mut line).is_ok_and(|n| n > 2) {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("host") {
                    host = Some(v.trim().to_string());
                }
            }
            line.clear();
        }
    }
    if !host.is_some_and(|h| host_ok(&h, port)) {
        let _ = conn.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    let mut it = first.split_whitespace();
    let (method, path) = (it.next().unwrap_or(""), it.next().unwrap_or("/"));
    if method != "GET" && method != "HEAD" {
        let _ = conn.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    let Some(file) = resolve(root, path) else {
        let _ = conn.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let Ok(body) = std::fs::read(&file) else {
        let _ = conn.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        crate::apps::mime_of(&file),
        body.len()
    );
    let _ = conn.write_all(head.as_bytes());
    if method == "GET" {
        let _ = conn.write_all(&body);
    }
}

/// Whether something answers at `url`'s host and port right now (a connect within 300 ms).
/// Every address the host resolves to is tried, IPv6 too: a dev server on `localhost` often
/// listens on `::1` only (Node 17+, macOS). `0.0.0.0` means this machine.
pub fn answers(url: &str) -> bool {
    use std::net::ToSocketAddrs;
    let rest = url.split("://").nth(1).unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let addr = if host.rsplit_once(':').is_some_and(|(_, p)| p.parse::<u16>().is_ok()) { host.to_string() } else { format!("{host}:80") };
    let addr = addr.replacen("0.0.0.0:", "localhost:", 1);
    addr.to_socket_addrs().is_ok_and(|mut a| a.any(|a| TcpStream::connect_timeout(&a, Duration::from_millis(300)).is_ok()))
}

/// The page's `<title>`, for the card's name.
pub fn title_of(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open = start + lower[start..].find('>')? + 1;
    let end = open + lower[open..].find("</title")?;
    let t = html[open..end].split_whitespace().collect::<Vec<_>>().join(" ");
    (!t.is_empty()).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The server answers whatever 127.0.0.1 asks, so a path that climbs out of the folder
    /// (raw or percent-encoded) must not read the user's other files.
    #[test]
    fn paths_out_of_the_folder_are_refused() {
        let base = std::env::temp_dir().join(format!("bs-preview-{}", crate::chat::now_ms()));
        let app = base.join("app");
        std::fs::create_dir_all(app.join("js")).unwrap();
        std::fs::write(app.join("index.html"), "<title>Pong</title>").unwrap();
        std::fs::write(app.join("js/game.js"), "").unwrap();
        std::fs::write(base.join("secret.txt"), "no").unwrap();
        let root = app.canonicalize().unwrap();
        assert_eq!(resolve(&root, "/"), Some(root.join("index.html")));
        assert_eq!(resolve(&root, "/js/game.js?v=2"), Some(root.join("js/game.js")));
        assert_eq!(resolve(&root, "/../secret.txt"), None);
        assert_eq!(resolve(&root, "/%2e%2e/secret.txt"), None);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The card's Running dot rests on this: a server on localhost (any family) answers, a closed
    /// port does not.
    #[test]
    fn a_listening_port_answers_by_any_local_name() {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        assert!(answers(&format!("http://localhost:{port}/")));
        assert!(answers(&format!("http://0.0.0.0:{port}")));
        // Held but not listening, so no other test's server can be given the port.
        let closed = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).unwrap();
        closed.bind(&std::net::SocketAddr::from(([127, 0, 0, 1], 0)).into()).unwrap();
        let port = closed.local_addr().unwrap().as_socket().unwrap().port();
        assert!(!answers(&format!("http://127.0.0.1:{port}/")));
    }
}
