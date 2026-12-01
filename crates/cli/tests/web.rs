use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
struct Web {
    child: Child,
    port: u16,
}
impl Drop for Web {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Web {
    fn start() -> Self {
        Self::start_root("fixtures/sessions-phase14")
    }
    fn start_root(root: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_multi-link"))
            .args([
                "web",
                "--port",
                "0",
                "--root",
                root,
                "--now",
                "2026-11-10T22:20:00Z",
            ])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
            .env("TZ", "UTC")
            .env("MULTI_LINK_HOME", format!("{root}/web-test-state"))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        assert!(
            line.starts_with("multi-link web: http://127.0.0.1:"),
            "{line}"
        );
        let port = line
            .trim()
            .trim_end_matches('/')
            .rsplit(':')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        Self { child, port }
    }
    fn connect(&self) -> TcpStream {
        let s = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s
    }
    fn request(&self, method: &str, path: &str, headers: &str) -> String {
        let mut s = self.connect();
        write!(
            s,
            "{method} {path} HTTP/1.1\r\n{headers}Connection: close\r\n\r\n"
        )
        .unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }
    fn get(&self, path: &str) -> String {
        self.request("GET", path, &format!("Host: 127.0.0.1:{}\r\n", self.port))
    }
}
fn check(response: &str, status: u16) {
    assert!(
        response.starts_with(&format!("HTTP/1.1 {status}")),
        "{response}"
    );
    let lower = response.to_lowercase();
    for header in [
        "cache-control: no-store",
        "x-content-type-options: nosniff",
        "referrer-policy: no-referrer",
        "content-security-policy: default-src 'self'; frame-ancestors 'none'; object-src 'none'; base-uri 'none'",
    ] {
        assert!(lower.contains(header), "{response}");
    }
    assert!(!lower.contains("access-control-allow"));
}
#[test]
fn served_icon_matches_app_icon() {
    let expected = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/menubar/Resources/AppIcon.svg"),
    )
    .unwrap();
    let web = Web::start();
    let response = web.get("/icon.svg");
    check(&response, 200);
    assert_eq!(
        response.split_once("\r\n\r\n").unwrap().1.as_bytes(),
        expected
    );
}

#[test]
fn routes_guards_and_snapshot_match_contract() {
    let web = Web::start();
    for (path, mime, embedded) in [
        (
            "/",
            "text/html; charset=utf-8",
            include_str!("../web/index.html"),
        ),
        (
            "/app.mjs",
            "text/javascript; charset=utf-8",
            include_str!("../web/app.mjs"),
        ),
        (
            "/main.mjs",
            "text/javascript; charset=utf-8",
            include_str!("../web/main.mjs"),
        ),
        (
            "/app.css",
            "text/css; charset=utf-8",
            include_str!("../web/app.css"),
        ),
        (
            "/icon.svg",
            "image/svg+xml",
            include_str!("../web/icon.svg"),
        ),
    ] {
        let r = web.get(&format!("{path}?ignored=yes"));
        check(&r, 200);
        assert!(r.contains(mime));
        assert_eq!(r.split_once("\r\n\r\n").unwrap().1, embedded, "{path}");
    }
    check(&web.get("/nope"), 404);
    for method in ["POST", "HEAD", "OPTIONS"] {
        let r = web.request(method, "/", &format!("Host: localhost:{}\r\n", web.port));
        check(&r, 405);
        assert!(r.contains("Allow: GET"));
    }
    for host in [
        String::new(),
        "Host: evil.test\r\n".into(),
        format!("Host: 127.0.0.1:{}.evil.test\r\n", web.port),
        "Host: 127.0.0.1:1\r\n".into(),
        format!(
            "Host: localhost:{}\r\nHost: localhost:{}\r\n",
            web.port, web.port
        ),
        format!("Host: localhost:{}\r\nHost: evil.test\r\n", web.port),
    ] {
        for (method, path) in [("GET", "/"), ("POST", "/nope"), ("GET", "/api/events")] {
            check(&web.request(method, path, &host), 421);
        }
    }
    check(
        &web.request(
            "GET",
            "/",
            &format!(
                "Host: localhost:{}\r\nOrigin: http://evil.test\r\n",
                web.port
            ),
        ),
        403,
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    let report = loop {
        let r = web.get("/api/menubar");
        if r.starts_with("HTTP/1.1 200") {
            break r.split_once("\r\n\r\n").unwrap().1.to_owned();
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(
        report,
        include_str!("../../../fixtures/expected/menubar/multi-repo.json")
    );
    let mut stream = web.connect();
    write!(
        stream,
        "GET /api/events HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
        web.port
    )
    .unwrap();
    let mut reader = BufReader::new(stream);
    let mut headers = String::new();
    loop {
        let mut l = String::new();
        reader.read_line(&mut l).unwrap();
        headers.push_str(&l);
        if l == "\r\n" {
            break;
        }
    }
    check(&headers, 200);
    let mut event = String::new();
    reader.read_line(&mut event).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(event.trim().strip_prefix("data: ").unwrap()).unwrap(),
        serde_json::from_str::<Value>(&report).unwrap()
    );
}

fn copy_tree(source: &std::path::Path, target: &std::path::Path) {
    std::fs::create_dir_all(target).unwrap();
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let to = target.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}
fn events(web: &Web) -> BufReader<TcpStream> {
    let mut stream = web.connect();
    write!(
        stream,
        "GET /api/events HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
        web.port
    )
    .unwrap();
    let mut reader = BufReader::new(stream);
    let mut headers = String::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        headers.push_str(&line);
        if line == "\r\n" {
            break;
        }
    }
    check(&headers, 200);
    reader
}
fn event(reader: &mut BufReader<TcpStream>) -> Value {
    loop {
        let mut line = String::new();
        assert_ne!(reader.read_line(&mut line).unwrap(), 0);
        if let Some(data) = line.trim().strip_prefix("data: ") {
            return serde_json::from_str(data).unwrap();
        }
    }
}
#[test]
fn fixture_change_reaches_sse_while_sixteen_clients_leave_gets_and_scans_live() {
    let temp = tempfile::tempdir().unwrap();
    copy_tree(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sessions-phase14"),
        temp.path(),
    );
    let web = Web::start_root(temp.path().to_str().unwrap());
    let mut clients: Vec<_> = (0..16).map(|_| events(&web)).collect();
    check(&web.get("/api/events"), 503);
    for client in &mut clients {
        while event(client).get("repos").is_none() {}
    }
    check(&web.get("/"), 200);
    let rollout=temp.path().join(".codex/sessions/2026/11/10/rollout-2026-11-10T21-40-04-14210000-0000-4000-8000-000000001421.jsonl");
    writeln!(std::fs::OpenOptions::new().append(true).open(rollout).unwrap(),"{}",serde_json::json!({"type":"event_msg","timestamp":"2026-11-10T22:19:59Z","payload":{"type":"task_complete","turn_id":"14210002-0000-4000-8000-000000021421","last_agent_message":"finished synthetic web"}})).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let line = event(&mut clients[0]);
        if line.to_string().contains("finished synthetic web") {
            assert!(line.get("repos").is_some());
            break;
        }
        assert!(
            Instant::now() < deadline,
            "fixture change never reached SSE"
        );
    }
    check(&web.get("/api/menubar"), 200);
    assert!(!temp.path().join("web-test-state/notified").exists());
    assert!(!temp.path().join("web-test-state/menubar.lock").exists());
    clients
        .pop()
        .unwrap()
        .get_ref()
        .shutdown(std::net::Shutdown::Both)
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let mut socket = web.connect();
        write!(
            socket,
            "GET /api/events HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
            web.port
        )
        .unwrap();
        let mut first = String::new();
        BufReader::new(socket).read_line(&mut first).unwrap();
        if first.starts_with("HTTP/1.1 200") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "failed writer did not free its slot"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}
#[test]
fn occupied_port_fails_and_sigterm_exits_zero() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let out = Command::new(env!("CARGO_BIN_EXE_multi-link"))
        .args(["web", "--port", &port.to_string()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!("multi-link web: port {port} is in use (try --port 0)\n")
    );
    for signal in ["-TERM", "-INT"] {
        let mut web = Web::start();
        assert!(
            Command::new("kill")
                .args([signal, &web.child.id().to_string()])
                .status()
                .unwrap()
                .success()
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(status) = web.child.try_wait().unwrap() {
                assert_eq!(status.code(), Some(0));
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
