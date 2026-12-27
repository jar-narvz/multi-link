//! Loopback-only HTTP projection and bounded, nonblocking SSE fan-out.
use crate::{
    menubar::MenubarSource,
    rows::{WatchError, WatchState},
};
use clap::Args;
use multi_link_model::Timestamp;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{self, Write},
    net::{Ipv4Addr, TcpListener},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};
use tiny_http::{Header, Request, Response, Server};

#[derive(Args)]
pub struct WebArgs {
    #[arg(long, default_value_t = 4747)]
    port: u16,
    #[arg(long)]
    root: Option<PathBuf>,
    #[arg(long)]
    now: Option<Timestamp>,
    #[arg(long)]
    open: bool,
}
const HEADERS: [(&str, &str); 4] = [
    ("Cache-Control", "no-store"),
    ("X-Content-Type-Options", "nosniff"),
    ("Referrer-Policy", "no-referrer"),
    (
        "Content-Security-Policy",
        "default-src 'self'; frame-ancestors 'none'; object-src 'none'; base-uri 'none'",
    ),
];
const PING: Duration = Duration::from_secs(15);
#[derive(Default)]
struct Hub {
    projection: Option<Value>,
    error: Option<String>,
    state: WatchState,
    next_id: u64,
    subscribers: HashMap<u64, SyncSender<String>>,
}
impl Hub {
    fn snapshot(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(value) = &self.projection {
            lines.push(value.to_string());
        }
        if let Some(error) = &self.error {
            lines.push(json!({"v":1,"error":error}).to_string());
        }
        if lines.is_empty() {
            lines.push(json!({"v":1,"error":"starting"}).to_string());
        }
        lines
    }
    fn subscribe(&mut self) -> Option<(u64, Receiver<String>)> {
        if self.subscribers.len() >= 16 {
            return None;
        }
        let (tx, rx) = mpsc::sync_channel(32);
        for line in self.snapshot() {
            tx.try_send(line).expect("snapshot fits queue");
        }
        let id = self.next_id;
        self.next_id += 1;
        self.subscribers.insert(id, tx);
        Some((id, rx))
    }
    fn scanned(&mut self, result: Result<(Timestamp, Value), WatchError>) {
        let line = match result {
            Ok((now, report)) => {
                self.projection = Some(report.clone());
                self.error = None;
                self.state.step(now, report)
            }
            Err(error) => {
                self.error = Some(error.to_string());
                self.state.error(error)
            }
        }
        .to_string();
        // Full/failed queues relinquish their slots without waiting on writers.
        self.subscribers
            .retain(|_, tx| tx.try_send(line.clone()).is_ok());
    }
}
// The same clock seam drives production sleeps and deterministic loop tests.
fn scan_loop(
    runtime: &mut impl crate::rows::WatchRuntime,
    mut keep_running: impl FnMut() -> bool,
    hub: &Arc<Mutex<Hub>>,
    mut pass: impl FnMut(Timestamp) -> Result<Value, WatchError>,
) {
    while keep_running() {
        let start = runtime.elapsed();
        let result = runtime
            .now()
            .and_then(|now| pass(now).map(|report| (now, report)));
        let period = {
            let mut hub = hub.lock().unwrap();
            hub.scanned(result);
            hub.state.period()
        };
        runtime.wait(period.saturating_sub(runtime.elapsed() - start));
    }
}

fn respond(request: Request, status: u16, mime: &str, body: String) {
    let mut response = Response::from_string(body)
        .with_status_code(status)
        .with_header(Header::from_bytes("Content-Type", mime).unwrap());
    for (key, value) in HEADERS {
        response.add_header(Header::from_bytes(key, value).unwrap());
    }
    if status == 405 {
        response.add_header(Header::from_bytes("Allow", "GET").unwrap());
    }
    let _ = request.respond(response);
}
fn error(request: Request, status: u16, message: &str) {
    respond(
        request,
        status,
        "application/json",
        format!("{}\n", json!({"v":1,"error":message})),
    );
}
/// Every event and idle heartbeat must cross tiny_http's buffered writer immediately.
fn stream(mut writer: impl Write, rx: Receiver<String>, ping: Duration) -> io::Result<()> {
    write!(
        writer,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n"
    )?;
    for (key, value) in HEADERS {
        write!(writer, "{key}: {value}\r\n")?;
    }
    writer.write_all(b"\r\n")?;
    writer.flush()?;
    loop {
        match rx.recv_timeout(ping) {
            Ok(line) => write!(writer, "data: {line}\n\n")?,
            Err(mpsc::RecvTimeoutError::Timeout) => writer.write_all(b": ping\n\n")?,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
        }
        writer.flush()?;
    }
}
fn route(request: Request, port: u16, hub: &Arc<Mutex<Hub>>) {
    let hosts: Vec<_> = request
        .headers()
        .iter()
        .filter(|h| h.field.equiv("Host"))
        .collect();
    let allowed = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    if hosts.len() != 1 || !allowed.iter().any(|h| hosts[0].value.as_str() == h) {
        return error(request, 421, "wrong host");
    }
    if request
        .headers()
        .iter()
        .filter(|h| h.field.equiv("Origin"))
        .any(|h| {
            !allowed
                .iter()
                .any(|host| h.value.as_str() == format!("http://{host}"))
        })
    {
        return error(request, 403, "wrong origin");
    }
    let path = request.url().split('?').next().unwrap();
    let asset = match path {
        "/" => Some((
            "text/html; charset=utf-8",
            include_str!("../web/index.html"),
        )),
        "/app.mjs" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../web/app.mjs"),
        )),
        "/main.mjs" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../web/main.mjs"),
        )),
        "/app.css" => Some(("text/css; charset=utf-8", include_str!("../web/app.css"))),
        "/icon.svg" => Some(("image/svg+xml", include_str!("../web/icon.svg"))),
        "/api/menubar" | "/api/events" => None,
        _ => return error(request, 404, "not found"),
    };
    if request.method().as_str() != "GET" {
        return error(request, 405, "method not allowed");
    }
    if let Some((mime, body)) = asset {
        return respond(request, 200, mime, body.into());
    }
    if path == "/api/menubar" {
        let (projection, status) = {
            let hub = hub.lock().unwrap();
            (hub.projection.clone(), hub.error.clone())
        };
        if let Some(value) = &projection {
            respond(
                request,
                200,
                "application/json",
                format!("{}\n", serde_json::to_string_pretty(value).unwrap()),
            );
        } else {
            error(request, 503, status.as_deref().unwrap_or("starting"));
        }
        return;
    }
    let subscription = hub.lock().unwrap().subscribe();
    match subscription {
        None => error(request, 503, "too many clients"),
        Some((id, rx)) => {
            let hub = Arc::clone(hub);
            thread::spawn(move || {
                // tiny_http Response's chunked body buffers SSE; write HTTP by hand.
                let _ = stream(request.into_writer(), rx, PING);
                hub.lock().unwrap().subscribers.remove(&id);
            });
        }
    }
}
static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: i32) {
    STOP.store(true, Ordering::Relaxed);
}
fn signals() {
    // Only atomic storage in the signal handler. Both signals have these numbers on
    // the supported macOS/Linux targets; no sockets or locks are touched here.
    unsafe extern "C" {
        fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
    }
    unsafe {
        signal(2, stop);
        signal(15, stop);
    }
}
fn bind_loopback(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port))
}

pub fn run(args: WebArgs) -> Result<(), WatchError> {
    let listener = match bind_loopback(args.port) {
        Ok(listener) => listener,
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
            eprintln!(
                "multi-link web: port {} is in use (try --port 0)",
                args.port
            );
            std::process::exit(1);
        }
        Err(error) => return Err(error.into()),
    };
    let port = listener.local_addr()?.port();
    let server = Server::from_listener(listener, None).map_err(io::Error::other)?;
    let url = format!("http://127.0.0.1:{port}/");
    signals();
    println!("multi-link web: {url}");
    io::stdout().flush()?;
    if args.open {
        std::process::Command::new("/usr/bin/open")
            .arg(&url)
            .spawn()?;
    }
    let hub = Arc::new(Mutex::new(Hub::default()));
    let scans = Arc::clone(&hub);
    thread::spawn(move || {
        let mut source = MenubarSource::new(args.root);
        let mut runtime = crate::rows::Runtime {
            start: Instant::now(),
            fixed_now: args.now,
        };
        scan_loop(
            &mut runtime,
            || !STOP.load(Ordering::Relaxed),
            &scans,
            |now| match &mut source {
                Ok(source) => source.pass(now, false).map(|(report, _)| report),
                Err(error) => Err(io::Error::other(error.to_string()).into()),
            },
        );
    });
    while !STOP.load(Ordering::Relaxed) {
        if let Some(request) = server.recv_timeout(Duration::from_millis(50))? {
            let hub = Arc::clone(&hub);
            thread::spawn(move || route(request, port, &hub));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Read},
        net::TcpStream,
    };

    #[test]
    fn web_loop_scripted_clock_quiet_work_change_error_and_recovery() {
        struct Clock {
            elapsed: Duration,
            waits: Vec<Duration>,
        }
        impl crate::rows::WatchRuntime for Clock {
            fn parent(&self) -> u32 {
                42
            }
            fn elapsed(&self) -> Duration {
                self.elapsed
            }
            fn now(&self) -> Result<Timestamp, WatchError> {
                Ok(at(self.elapsed.as_millis() as i64))
            }
            fn wait(&mut self, wait: Duration) {
                self.waits.push(wait);
                self.elapsed += wait;
            }
        }
        let mut clock = Clock {
            elapsed: Duration::ZERO,
            waits: vec![],
        };
        let hub = Arc::new(Mutex::new(Hub::default()));
        let count = std::cell::Cell::new(0);
        scan_loop(
            &mut clock,
            || count.get() < 29,
            &hub,
            |now| {
                let n = count.get();
                count.set(n + 1);
                if n == 26 {
                    return Err(io::Error::other("scripted error").into());
                }
                Ok(
                    json!({"v":1,"now":now,"running": n == 12 || n == 13,"repos":[],"phrase":n.to_string()}),
                )
            },
        );
        let mut expected = vec![Duration::from_secs(3); 29];
        for n in [10, 11, 24, 25] {
            expected[n] = Duration::from_secs(10);
        }
        assert_eq!(clock.waits, expected);
        assert_eq!(
            hub.lock().unwrap().projection.as_ref().unwrap()["now"],
            json!(at(112_000))
        );
    }

    #[test]
    fn production_listener_binds_only_loopback() {
        let listener = bind_loopback(0).unwrap();
        assert_eq!(
            listener.local_addr().unwrap().ip(),
            Ipv4Addr::new(127, 0, 0, 1)
        );
    }

    fn at(ms: i64) -> Timestamp {
        Timestamp::from_epoch_ms(ms).unwrap()
    }
    fn report(now: i64, phrase: &str) -> Value {
        json!({"v":1,"now":at(now),"waiting":0,"running":false,"repos":[{"rows":[{"phrase":phrase,"children":[{"phrase":phrase}]}]}]})
    }
    #[test]
    fn unchanged_scan_refreshes_projection_and_error_recovery_forces_report() {
        let mut hub = Hub::default();
        let (_, rx) = hub.subscribe().unwrap();
        assert_eq!(rx.recv().unwrap(), r#"{"v":1,"error":"starting"}"#);
        hub.scanned(Ok((at(0), report(0, "now"))));
        assert_eq!(rx.recv().unwrap(), report(0, "now").to_string());
        hub.scanned(Ok((at(3000), report(3000, "3s"))));
        assert_eq!(
            rx.recv().unwrap(),
            r#"{"v":1,"tick":"1970-01-01T00:00:03.000Z"}"#
        );
        let (_, fresh) = hub.subscribe().unwrap();
        assert_eq!(fresh.recv().unwrap(), report(3000, "3s").to_string());
        hub.scanned(Err(io::Error::other("scan failed").into()));
        assert_eq!(rx.recv().unwrap(), r#"{"v":1,"error":"scan failed"}"#);
        let (_, reconnect) = hub.subscribe().unwrap();
        assert_eq!(reconnect.recv().unwrap(), report(3000, "3s").to_string());
        assert_eq!(
            reconnect.recv().unwrap(),
            r#"{"v":1,"error":"scan failed"}"#
        );
        hub.scanned(Ok((at(9000), report(9000, "9s"))));
        assert_eq!(rx.recv().unwrap(), report(9000, "9s").to_string());
        let (_, recovered) = hub.subscribe().unwrap();
        assert_eq!(recovered.recv().unwrap(), report(9000, "9s").to_string());
        assert!(recovered.try_recv().is_err());
    }
    #[test]
    fn full_or_failed_queues_free_slots_without_blocking_scans() {
        let mut hub = Hub::default();
        let mut receivers = Vec::new();
        for _ in 0..16 {
            receivers.push(hub.subscribe().unwrap().1);
        }
        assert!(hub.subscribe().is_none());
        // Snapshot occupies one slot, 31 published lines fill the remaining slots.
        for ms in 0..31 {
            hub.scanned(Ok((at(ms), json!({"v":1,"now":at(ms),"repos":[]}))));
        }
        assert_eq!(hub.subscribers.len(), 16);
        hub.scanned(Ok((at(32), json!({"v":1,"now":at(32),"repos":[]}))));
        assert_eq!(hub.subscribers.len(), 0);
        let (_, rx) = hub.subscribe().unwrap();
        drop(rx);
        hub.scanned(Err(io::Error::other("failed").into()));
        assert_eq!(hub.subscribers.len(), 0);
    }
    #[test]
    fn raw_sse_flushes_headers_events_and_idle_ping_on_deadline() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::sync_channel(32);
        tx.send(r#"{"v":1,"error":"starting"}"#.into()).unwrap();
        let worker = thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            stream(io::BufWriter::new(socket), rx, Duration::from_millis(20)).unwrap();
        });
        let socket = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut reader = BufReader::new(socket);
        let mut text = String::new();
        while !text.ends_with("\r\n\r\n") {
            let mut l = String::new();
            reader.read_line(&mut l).unwrap();
            text.push_str(&l);
        }
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, "data: {\"v\":1,\"error\":\"starting\"}\n");
        line.clear();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, "\n");
        line.clear();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, ": ping\n");
        drop(tx);
        worker.join().unwrap();
    }
    #[test]
    fn http_events_preserve_starting_snapshot_tick_error_and_recovery_order() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = Server::from_listener(listener, None).unwrap();
        let hub = Arc::new(Mutex::new(Hub::default()));
        let routes = Arc::clone(&hub);
        let worker = thread::spawn(move || {
            for _ in 0..5 {
                route(server.recv().unwrap(), port, &routes);
            }
        });
        let connect = |path| {
            let mut socket = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            write!(
                socket,
                "GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            let mut reader = BufReader::new(socket);
            let mut headers = String::new();
            loop {
                let mut line = String::new();
                assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                headers.push_str(&line);
                if line == "\r\n" {
                    break;
                }
            }
            (headers, reader)
        };
        let next = |reader: &mut BufReader<TcpStream>| -> Value {
            loop {
                let mut line = String::new();
                assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                if let Some(data) = line.trim().strip_prefix("data: ") {
                    return serde_json::from_str(data).unwrap();
                }
            }
        };
        let (headers, mut api) = connect("/api/menubar");
        assert!(headers.starts_with("HTTP/1.1 503"));
        let mut body = String::new();
        api.read_to_string(&mut body).unwrap();
        assert_eq!(body, "{\"v\":1,\"error\":\"starting\"}\n");
        let (_, mut first) = connect("/api/events");
        assert_eq!(next(&mut first), json!({"v":1,"error":"starting"}));
        hub.lock().unwrap().scanned(Ok((at(0), report(0, "now"))));
        assert_eq!(next(&mut first), report(0, "now"));
        hub.lock()
            .unwrap()
            .scanned(Ok((at(3000), report(3000, "3s"))));
        assert_eq!(next(&mut first), json!({"v":1,"tick":at(3000)}));
        let (_, mut fresh) = connect("/api/events");
        assert_eq!(next(&mut fresh), report(3000, "3s"));
        hub.lock()
            .unwrap()
            .scanned(Err(io::Error::other("scan failed").into()));
        assert_eq!(next(&mut first), json!({"v":1,"error":"scan failed"}));
        let (_, mut reconnect) = connect("/api/events");
        assert_eq!(next(&mut reconnect), report(3000, "3s"));
        assert_eq!(next(&mut reconnect), json!({"v":1,"error":"scan failed"}));
        let (headers, mut api) = connect("/api/menubar");
        assert!(headers.starts_with("HTTP/1.1 200"));
        let mut body = String::new();
        api.read_to_string(&mut body).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            report(3000, "3s")
        );
        hub.lock()
            .unwrap()
            .scanned(Ok((at(9000), report(9000, "9s"))));
        assert_eq!(next(&mut reconnect), report(9000, "9s"));
        hub.lock().unwrap().subscribers.clear();
        worker.join().unwrap();
    }

    #[test]
    fn reconnect_after_failed_first_scan_gets_error_over_http() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = Server::from_listener(listener, None).unwrap();
        let hub = Arc::new(Mutex::new(Hub::default()));
        hub.lock()
            .unwrap()
            .scanned(Err(io::Error::other("unreadable").into()));
        let worker = thread::spawn(move || route(server.recv().unwrap(), port, &hub));
        let mut socket = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        write!(
            socket,
            "GET /api/menubar HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 503"));
        assert_eq!(
            response.split_once("\r\n\r\n").unwrap().1,
            "{\"v\":1,\"error\":\"unreadable\"}\n"
        );
        worker.join().unwrap();
    }
}
