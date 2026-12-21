//! HTTP/2 load path (`--http2`): multiplexes concurrent streams over shared
//! HTTP/2 connections per shard, using `h2` over `tokio-rustls` (ALPN `h2`)
//! for HTTPS and prior-knowledge `h2c` for plain HTTP.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use bytes::Bytes;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT, USER_AGENT};
use reqwest::{Method, StatusCode, Url, Version};
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::TlsConnector;

use crate::direct;
use crate::request::{ConnectTimes, Request};
use crate::response::{root_cause, ErrorKind, Failure};
use crate::trace::TRACEPARENT;

/// Default maximum concurrent HTTP/2 streams multiplexed on one connection
pub const DEFAULT_MAX_STREAMS: u32 = 100;

/// Initial HTTP/2 stream and connection receive windows (2 MiB) so large
/// response bodies don't stall waiting on window updates
const WINDOW_SIZE: u32 = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct OriginKey {
    https: bool,
    host: String,
    port: u16,
}

impl OriginKey {
    fn of(url: &Url) -> Result<Self, Failure> {
        let https = match url.scheme() {
            "https" => true,
            "http" => false,
            other => {
                return Err(Failure {
                    kind: ErrorKind::Other,
                    message: format!("HTTP/2 does not support scheme {other:?}"),
                });
            }
        };
        let host = url
            .host_str()
            .ok_or_else(|| Failure {
                kind: ErrorKind::Other,
                message: "URL has no host".to_string(),
            })?
            .trim_matches(|c| c == '[' || c == ']')
            .to_string();
        let port = url
            .port_or_known_default()
            .unwrap_or(if https { 443 } else { 80 });
        Ok(Self { https, host, port })
    }
}

struct ConnEntry {
    send: h2::client::SendRequest<Bytes>,
    in_flight: Arc<AtomicUsize>,
    closed: Arc<AtomicBool>,
    remote: Option<SocketAddr>,
}

/// Decrements a connection's in-flight stream counter whenever a stream ends
/// or is cancelled
struct InFlightGuard(Option<Arc<AtomicUsize>>);

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        if let Some(counter) = self.0.take() {
            counter.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

/// Per-shard HTTP/2 connection pool and settings
pub struct Pool {
    headers: HeaderMap,
    timeout: Duration,
    keepalive: bool,
    follow_redirects: bool,
    insecure: bool,
    max_streams: usize,
    tls: OnceLock<TlsConnector>,
    times: Option<Arc<ConnectTimes>>,
    origins: std::sync::Mutex<HashMap<OriginKey, Arc<tokio::sync::Mutex<Vec<ConnEntry>>>>>,
}

/// What became of an HTTP/2 request
pub enum Sent {
    Answered(Response),
    Redirected {
        status: StatusCode,
        location: String,
    },
}

/// An HTTP/2 response whose headers have arrived; its body streams out via
/// `chunk()`
pub struct Response {
    pub status: StatusCode,
    pub version: Version,
    pub headers: HeaderMap,
    pub remote_addr: Option<SocketAddr>,
    body: h2::RecvStream,
    deadline: tokio::time::Instant,
    held: Bytes,
    _guard: InFlightGuard,
}

impl Response {
    /// Next body chunk, releasing HTTP/2 flow-control capacity as it goes
    pub async fn chunk(&mut self) -> Result<Option<&[u8]>, Failure> {
        match tokio::time::timeout_at(self.deadline, self.body.data()).await {
            Ok(Some(Ok(bytes))) => {
                let _ = self.body.flow_control().release_capacity(bytes.len());
                self.held = bytes;
                Ok(Some(&self.held[..]))
            }
            Ok(Some(Err(e))) => Err(Failure {
                kind: ErrorKind::Other,
                message: root_cause(&e),
            }),
            Ok(None) => Ok(None),
            Err(_) => Err(Failure {
                kind: ErrorKind::Timeout,
                message: "request timed out".to_string(),
            }),
        }
    }
}

impl Pool {
    /// Build an HTTP/2 pool for a shard when `--http2` is enabled and no proxy
    /// is configured (proxied runs fall back to reqwest).
    pub fn new(request: &Request, times: Option<&Arc<ConnectTimes>>) -> Option<Self> {
        let settings = &request.settings;
        if !settings.http2 || settings.proxy.is_some() || proxy_in_environment() {
            return None;
        }
        let mut headers = HeaderMap::new();
        for (name, value) in &request.headers {
            if !is_h1_only_header(name) {
                headers.append(name.clone(), value.clone());
            }
        }
        if !headers.contains_key(USER_AGENT) {
            if let Ok(ua) = settings.user_agent.parse() {
                headers.insert(USER_AGENT, ua);
            }
        }
        if !headers.contains_key(ACCEPT) {
            headers.insert(ACCEPT, HeaderValue::from_static("*/*"));
        }
        Some(Self {
            headers,
            timeout: Duration::from_secs(settings.timeout as u64),
            keepalive: !settings.disable_keepalive,
            follow_redirects: !settings.disable_redirects,
            insecure: settings.insecure,
            max_streams: settings.http2_max_streams.max(1) as usize,
            tls: OnceLock::new(),
            times: times.cloned(),
            origins: std::sync::Mutex::new(HashMap::new()),
        })
    }

    pub fn headers(&self) -> &HeaderMap {
        &self.headers
    }

    /// Send one HTTP/2 request. `extra_headers` are layered on top of the
    /// run's default headers (e.g., per-endpoint or per-step headers).
    pub async fn send(
        &self,
        method: &Method,
        url: &Url,
        extra_headers: &HeaderMap,
        body: Option<Bytes>,
        start: Instant,
        trace: Option<(u64, u64)>,
    ) -> Result<Sent, Failure> {
        let deadline = tokio::time::Instant::from_std(start + self.timeout);
        let origin = OriginKey::of(url)?;
        let (send_req, remote_addr, guard) =
            tokio::time::timeout_at(deadline, self.acquire(&origin))
                .await
                .map_err(|_| timeout_failure())??;

        let req = build_http_request(method, url, &self.headers, extra_headers, trace)?;

        let mut ready = tokio::time::timeout_at(deadline, send_req.ready())
            .await
            .map_err(|_| timeout_failure())?
            .map_err(|e| Failure {
                kind: ErrorKind::Other,
                message: root_cause(&e),
            })?;

        let has_body = body.as_ref().is_some_and(|b| !b.is_empty());
        let (response_fut, send_stream) =
            ready.send_request(req, !has_body).map_err(|e| Failure {
                kind: ErrorKind::Other,
                message: root_cause(&e),
            })?;

        if let Some(body) = body.filter(|b| !b.is_empty()) {
            tokio::time::timeout_at(deadline, send_body(send_stream, body))
                .await
                .map_err(|_| timeout_failure())??;
        }

        let resp = tokio::time::timeout_at(deadline, response_fut)
            .await
            .map_err(|_| timeout_failure())?
            .map_err(|e| Failure {
                kind: ErrorKind::Other,
                message: root_cause(&e),
            })?;

        let (parts, recv_body) = resp.into_parts();
        if self.follow_redirects && matches!(parts.status.as_u16(), 301 | 302 | 303 | 307 | 308) {
            if let Some(location) = parts
                .headers
                .get(http::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
            {
                return Ok(Sent::Redirected {
                    status: parts.status,
                    location,
                });
            }
        }

        Ok(Sent::Answered(Response {
            status: parts.status,
            version: Version::HTTP_2,
            headers: parts.headers,
            remote_addr,
            body: recv_body,
            deadline,
            held: Bytes::new(),
            _guard: guard,
        }))
    }

    async fn acquire(
        &self,
        origin: &OriginKey,
    ) -> Result<
        (
            h2::client::SendRequest<Bytes>,
            Option<SocketAddr>,
            InFlightGuard,
        ),
        Failure,
    > {
        if !self.keepalive {
            let (send, remote, _closed) = self.dial(origin).await?;
            return Ok((send, remote, InFlightGuard(None)));
        }

        let bucket = {
            let mut map = self.origins.lock().expect("origins lock");
            map.entry(origin.clone())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(Vec::new())))
                .clone()
        };

        let mut entries = bucket.lock().await;
        entries.retain(|e| !e.closed.load(Ordering::Relaxed));

        if let Some(entry) = entries
            .iter()
            .find(|e| e.in_flight.load(Ordering::Relaxed) < self.max_streams)
        {
            entry.in_flight.fetch_add(1, Ordering::Relaxed);
            return Ok((
                entry.send.clone(),
                entry.remote,
                InFlightGuard(Some(entry.in_flight.clone())),
            ));
        }

        let (send, remote, closed) = self.dial(origin).await?;
        let in_flight = Arc::new(AtomicUsize::new(1));
        entries.push(ConnEntry {
            send: send.clone(),
            in_flight: in_flight.clone(),
            closed,
            remote,
        });
        Ok((send, remote, InFlightGuard(Some(in_flight))))
    }

    async fn dial(
        &self,
        origin: &OriginKey,
    ) -> Result<
        (
            h2::client::SendRequest<Bytes>,
            Option<SocketAddr>,
            Arc<AtomicBool>,
        ),
        Failure,
    > {
        let began = Instant::now();
        let tcp = direct::open_tcp(&origin.host, origin.port)
            .await
            .map_err(|e| Failure {
                kind: ErrorKind::Connect,
                message: root_cause(&e),
            })?;
        let _ = tcp.set_nodelay(true);
        let remote = tcp.peer_addr().ok();

        let mut builder = h2::client::Builder::new();
        builder
            .initial_window_size(WINDOW_SIZE)
            .initial_connection_window_size(WINDOW_SIZE);

        let closed = Arc::new(AtomicBool::new(false));
        let closed_driver = closed.clone();

        let send = if origin.https {
            let server_name = ServerName::try_from(origin.host.clone()).map_err(|e| Failure {
                kind: ErrorKind::Connect,
                message: e.to_string(),
            })?;
            let connector = self.tls.get_or_init(|| {
                TlsConnector::from(Arc::new(direct::tls_config_alpn(
                    self.insecure,
                    vec![b"h2".to_vec()],
                )))
            });
            let tls = connector
                .connect(server_name, tcp)
                .await
                .map_err(|e| Failure {
                    kind: ErrorKind::Connect,
                    message: root_cause(&e),
                })?;
            let alpn = tls.get_ref().1.alpn_protocol();
            if alpn != Some(b"h2") {
                let got = alpn
                    .map(|p| String::from_utf8_lossy(p).into_owned())
                    .unwrap_or_else(|| "none".to_string());
                return Err(Failure {
                    kind: ErrorKind::Connect,
                    message: format!("server did not negotiate HTTP/2 (ALPN: {got})"),
                });
            }
            if let Some(times) = &self.times {
                times.record(began.elapsed());
            }
            let (send, connection) = builder.handshake(tls).await.map_err(|e| Failure {
                kind: ErrorKind::Connect,
                message: root_cause(&e),
            })?;
            tokio::spawn(async move {
                let _ = connection.await;
                closed_driver.store(true, Ordering::Relaxed);
            });
            send
        } else {
            if let Some(times) = &self.times {
                times.record(began.elapsed());
            }
            let (send, connection) = builder.handshake(tcp).await.map_err(|e| Failure {
                kind: ErrorKind::Connect,
                message: root_cause(&e),
            })?;
            tokio::spawn(async move {
                let _ = connection.await;
                closed_driver.store(true, Ordering::Relaxed);
            });
            send
        };

        Ok((send, remote, closed))
    }
}

fn build_http_request(
    method: &Method,
    url: &Url,
    defaults: &HeaderMap,
    extra: &HeaderMap,
    trace: Option<(u64, u64)>,
) -> Result<http::Request<()>, Failure> {
    let uri: http::Uri = url.as_str().parse().map_err(|e| Failure {
        kind: ErrorKind::Other,
        message: format!("invalid URI {url}: {e}"),
    })?;
    let mut builder = http::Request::builder().method(method.clone()).uri(uri);
    let headers = builder.headers_mut().expect("fresh request builder");
    for (name, value) in defaults {
        if !is_h1_only_header(name) {
            headers.append(name.clone(), value.clone());
        }
    }
    for (name, value) in extra {
        if !is_h1_only_header(name) {
            headers.insert(name.clone(), value.clone());
        }
    }
    if let Some((run, id)) = trace {
        let tp = crate::trace::traceparent(run, id);
        if let Ok(val) = HeaderValue::from_bytes(&tp) {
            headers.insert(TRACEPARENT, val);
        }
    }
    builder.body(()).map_err(|e| Failure {
        kind: ErrorKind::Other,
        message: e.to_string(),
    })
}

async fn send_body(mut stream: h2::SendStream<Bytes>, mut body: Bytes) -> Result<(), Failure> {
    while !body.is_empty() {
        stream.reserve_capacity(body.len());
        let cap = std::future::poll_fn(|cx| stream.poll_capacity(cx))
            .await
            .ok_or_else(|| Failure {
                kind: ErrorKind::Other,
                message: "HTTP/2 stream closed while sending body".to_string(),
            })?
            .map_err(|e| Failure {
                kind: ErrorKind::Other,
                message: root_cause(&e),
            })?;
        let chunk = body.split_to(cap.min(body.len()));
        stream
            .send_data(chunk, body.is_empty())
            .map_err(|e| Failure {
                kind: ErrorKind::Other,
                message: root_cause(&e),
            })?;
    }
    Ok(())
}

/// Headers prohibited on HTTP/2 requests (RFC 9113 §8.2.2) or carried in `:authority`
fn is_h1_only_header(name: &HeaderName) -> bool {
    matches!(
        name.as_str(),
        "connection" | "keep-alive" | "proxy-connection" | "transfer-encoding" | "upgrade" | "host"
    )
}

fn timeout_failure() -> Failure {
    Failure {
        kind: ErrorKind::Timeout,
        message: "request timed out".to_string(),
    }
}

fn proxy_in_environment() -> bool {
    [
        "HTTP_PROXY",
        "http_proxy",
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
    ]
    .iter()
    .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::RequestSettings;
    use tokio::net::TcpListener;

    async fn spawn_h2c_server() -> (SocketAddr, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let connections = Arc::new(AtomicUsize::new(0));
        let conns_clone = connections.clone();

        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                conns_clone.fetch_add(1, Ordering::Relaxed);
                tokio::spawn(async move {
                    let Ok(mut conn) = h2::server::handshake(socket).await else {
                        return;
                    };
                    while let Some(Ok((req, mut respond))) = conn.accept().await {
                        tokio::spawn(async move {
                            let path = req.uri().path().to_string();
                            let mut body_bytes = Vec::new();
                            let mut recv = req.into_body();
                            while let Some(Ok(chunk)) = recv.data().await {
                                let _ = recv.flow_control().release_capacity(chunk.len());
                                body_bytes.extend_from_slice(&chunk);
                            }
                            if path == "/redirect" {
                                let resp = http::Response::builder()
                                    .status(302)
                                    .header("location", "/ok")
                                    .body(())
                                    .unwrap();
                                let _ = respond.send_response(resp, true);
                                return;
                            }
                            let payload = if body_bytes.is_empty() {
                                Bytes::from_static(b"hello-h2")
                            } else {
                                Bytes::from(body_bytes)
                            };
                            let resp = http::Response::builder().status(200).body(()).unwrap();
                            if let Ok(mut send) = respond.send_response(resp, false) {
                                let _ = send.send_data(payload, true);
                            }
                        });
                    }
                });
            }
        });

        (addr, connections)
    }

    fn settings(max_streams: u32) -> RequestSettings {
        RequestSettings {
            timeout: 5,
            insecure: false,
            disable_compression: false,
            disable_keepalive: false,
            disable_redirects: false,
            proxy: None,
            user_agent: "pepe-test".to_string(),
            idle_connections: 4,
            allowed_hosts: Vec::new(),
            sse: false,
            assertions: Default::default(),
            http2: true,
            http2_max_streams: max_streams,
        }
    }

    #[tokio::test]
    async fn multiplexes_streams_over_one_h2c_connection() {
        let (addr, connections) = spawn_h2c_server().await;
        let url_str = format!("http://{addr}/ok");
        let req = Request::new(url_str.clone(), "GET".into(), None, &[], settings(10)).unwrap();
        let pool = Arc::new(Pool::new(&req, None).expect("h2 pool"));
        let url = Url::parse(&url_str).unwrap();

        let mut handles = Vec::new();
        for _ in 0..8 {
            let pool = pool.clone();
            let url = url.clone();
            handles.push(tokio::spawn(async move {
                let sent = pool
                    .send(
                        &Method::GET,
                        &url,
                        &HeaderMap::new(),
                        None,
                        Instant::now(),
                        None,
                    )
                    .await
                    .unwrap();
                let Sent::Answered(mut resp) = sent else {
                    panic!("expected answer");
                };
                assert_eq!(resp.status, StatusCode::OK);
                assert_eq!(resp.version, Version::HTTP_2);
                let mut body = Vec::new();
                while let Some(chunk) = resp.chunk().await.unwrap() {
                    body.extend_from_slice(chunk);
                }
                assert_eq!(body, b"hello-h2");
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
        assert_eq!(connections.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn opens_more_connections_when_concurrency_exceeds_max_streams() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let connections = Arc::new(AtomicUsize::new(0));
        let conns_clone = connections.clone();

        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                conns_clone.fetch_add(1, Ordering::Relaxed);
                tokio::spawn(async move {
                    let Ok(mut conn) = h2::server::handshake(socket).await else {
                        return;
                    };
                    while let Some(Ok((_req, mut respond))) = conn.accept().await {
                        tokio::spawn(async move {
                            tokio::time::sleep(Duration::from_millis(40)).await;
                            let resp = http::Response::builder().status(200).body(()).unwrap();
                            let _ = respond.send_response(resp, true);
                        });
                    }
                });
            }
        });

        let url_str = format!("http://{addr}/slow");
        let req = Request::new(url_str.clone(), "GET".into(), None, &[], settings(2)).unwrap();
        let pool = Arc::new(Pool::new(&req, None).unwrap());
        let url = Url::parse(&url_str).unwrap();

        let mut handles = Vec::new();
        for _ in 0..6 {
            let pool = pool.clone();
            let url = url.clone();
            handles.push(tokio::spawn(async move {
                let sent = pool
                    .send(
                        &Method::GET,
                        &url,
                        &HeaderMap::new(),
                        None,
                        Instant::now(),
                        None,
                    )
                    .await
                    .unwrap();
                let Sent::Answered(mut resp) = sent else {
                    panic!("expected answer");
                };
                assert_eq!(resp.status, StatusCode::OK);
                while resp.chunk().await.unwrap().is_some() {}
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
        assert!(
            connections.load(Ordering::Relaxed) >= 3,
            "expected at least 3 connections for 6 concurrent requests with max_streams=2, got {}",
            connections.load(Ordering::Relaxed)
        );
    }

    #[tokio::test]
    async fn echoes_post_body_and_reports_redirect() {
        let (addr, _) = spawn_h2c_server().await;
        let post_url = Url::parse(&format!("http://{addr}/echo")).unwrap();
        let req =
            Request::new(post_url.to_string(), "POST".into(), None, &[], settings(10)).unwrap();
        let pool = Pool::new(&req, None).unwrap();

        let sent = pool
            .send(
                &Method::POST,
                &post_url,
                &HeaderMap::new(),
                Some(Bytes::from_static(b"payload-123")),
                Instant::now(),
                None,
            )
            .await
            .unwrap();
        let Sent::Answered(mut resp) = sent else {
            panic!("expected answer");
        };
        let mut got = Vec::new();
        while let Some(chunk) = resp.chunk().await.unwrap() {
            got.extend_from_slice(chunk);
        }
        assert_eq!(got, b"payload-123");

        let redir_url = Url::parse(&format!("http://{addr}/redirect")).unwrap();
        let sent = pool
            .send(
                &Method::GET,
                &redir_url,
                &HeaderMap::new(),
                None,
                Instant::now(),
                None,
            )
            .await
            .unwrap();
        match sent {
            Sent::Redirected { status, location } => {
                assert_eq!(status, StatusCode::FOUND);
                assert_eq!(location, "/ok");
            }
            Sent::Answered(_) => panic!("expected redirect"),
        }
    }
}
