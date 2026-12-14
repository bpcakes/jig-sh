use std::collections::HashSet;
use std::convert::Infallible;
use std::error::Error;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64_STANDARD};
use bytes::Bytes;
use http_body_util::{BodyExt, LengthLimitError, Limited, combinators::UnsyncBoxBody};
use hyper::body::Incoming;
use hyper::header::{CONNECTION, CONTENT_LENGTH, HeaderMap, HeaderName, HeaderValue, UPGRADE, VIA};
#[cfg(test)]
use hyper::header::{HOST, TRANSFER_ENCODING};
use hyper::{Method, Request, Response, StatusCode, Uri, Version};
use hyper_util::rt::TokioIo;
use sha1::{Digest as _, Sha1};
#[cfg(test)]
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
#[cfg(test)]
use tokio::net::TcpListener;
use tokio::net::TcpStream;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::timeout;

use crate::certs;
use crate::host::ip_is_loopback;
use crate::ports::{ProxyCapabilities, local_lan_ip_for_ipv4_listener};
use crate::state::StateStore;
use crate::types::{ProxySettings, Route};
mod backend;
mod cache;
mod error_page;
mod headers;
mod listener;
mod routing;
mod tls;
mod tunnel;

use self::backend::*;
use self::cache::{ProxyClient, RouteCache, TlsCache};
use self::error_page::*;
use self::headers::*;
use self::listener::{bind_listener, serve_listener};
use self::routing::*;
use self::tunnel::tunnel_websocket;

type ProxyBody = UnsyncBoxBody<Bytes, hyper::Error>;
type BoxBodyError = Box<dyn Error + Send + Sync>;
type ClientBody = UnsyncBoxBody<Bytes, BoxBodyError>;

#[derive(Clone)]
struct ProxyLimits {
    connections: Arc<Semaphore>,
    requests: Arc<Semaphore>,
    websockets: Arc<Semaphore>,
}

impl ProxyLimits {
    fn new() -> Self {
        Self {
            connections: Arc::new(Semaphore::new(MAX_CONCURRENT_CONNECTIONS)),
            requests: Arc::new(Semaphore::new(MAX_CONCURRENT_REQUESTS)),
            websockets: Arc::new(Semaphore::new(MAX_CONCURRENT_WEBSOCKET_TUNNELS)),
        }
    }
}

#[derive(Clone)]
struct RequestContext {
    remote_addr: SocketAddr,
    proxy_port: u16,
    tls: bool,
    local_ip: IpAddr,
    lan_ip: Option<IpAddr>,
    health_token: Arc<str>,
    capabilities: ProxyCapabilities,
}

#[derive(Clone)]
struct ListenerContext {
    proxy_port: u16,
    lan_ip: Option<IpAddr>,
    health_token: Arc<str>,
    capabilities: ProxyCapabilities,
}

const MAX_CONCURRENT_CONNECTIONS: usize = 256;
const MAX_CONCURRENT_REQUESTS: usize = 1024;
const MAX_CONCURRENT_WEBSOCKET_TUNNELS: usize = 64;
const MAX_BACKEND_HEADER_BYTES: usize = 64 * 1024;
const MAX_BACKEND_HEADER_COUNT: usize = 1024;
const MAX_BACKEND_REQUEST_BODY_BYTES: usize = 100 * 1024 * 1024;
const MAX_BACKEND_DRAIN_BODY_BYTES: usize = 10 * 1024 * 1024;
const MAX_CHUNK_HEADER_BYTES: usize = 8 * 1024;
const BACKEND_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const BACKEND_HTTP_RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
const BACKEND_BODY_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);
const WEBSOCKET_BACKEND_WRITE_TIMEOUT: Duration = Duration::from_secs(5);
const WEBSOCKET_UPGRADE_TIMEOUT: Duration = Duration::from_secs(5);
// Local HMR and dev-tool WebSockets can sit quiet for long stretches between
// edits, so the tunnel idle window is intentionally longer than HTTP waits.
const WEBSOCKET_TUNNEL_IDLE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const TLS_RELOAD_FILE_RETRY_DELAY: Duration = Duration::from_millis(25);
const TLS_RELOAD_FILE_ATTEMPTS: usize = 3;
const MAX_PROXY_HOPS: u8 = 8;
const TUNNEL_BUFFER_SIZE: usize = 16 * 1024;
const VIA_VALUE: &str = "1.1 jig";
const HEALTH_TOKEN_BYTES: usize = 64;

pub(crate) fn run_foreground(
    settings: ProxySettings,
    current_exe: std::path::PathBuf,
) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(run_async(settings, current_exe))
}

async fn run_async(settings: ProxySettings, current_exe: std::path::PathBuf) -> Result<()> {
    let store = StateStore::resolve(settings.state_dir.clone())?;
    let owns_runtime = Arc::new(AtomicBool::new(false));

    #[cfg(unix)]
    let result = {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .context("Failed to listen for SIGTERM")?;
        tokio::select! {
            result = run_bound(settings, store.clone(), current_exe, owns_runtime.clone()) => result,
            signal = tokio::signal::ctrl_c() => {
                clear_runtime_files_if_owned(&store, &owns_runtime);
                signal.context("Failed to listen for Ctrl-C")?;
                anyhow::bail!("Jig proxy interrupted");
            }
            _ = terminate.recv() => {
                clear_runtime_files_if_owned(&store, &owns_runtime);
                anyhow::bail!("Jig proxy terminated");
            }
        }
    };

    #[cfg(not(unix))]
    let result = tokio::select! {
        result = run_bound(settings, store.clone(), current_exe, owns_runtime.clone()) => result,
        signal = tokio::signal::ctrl_c() => {
            clear_runtime_files_if_owned(&store, &owns_runtime);
            signal.context("Failed to listen for Ctrl-C")?;
            anyhow::bail!("Jig proxy interrupted");
        }
    };
    result
}

async fn run_bound(
    settings: ProxySettings,
    store: StateStore,
    current_exe: std::path::PathBuf,
    owns_runtime: Arc<AtomicBool>,
) -> Result<()> {
    let bind_host = if settings.lan { "0.0.0.0" } else { "127.0.0.1" };
    let http_listener = bind_listener(bind_host, settings.http_port).await?;
    let http_port = http_listener.local_addr()?.port();

    let https_listener = if settings.https {
        certs::ensure(&settings)?;
        let port = settings.https_port.unwrap_or(1443);
        let listener = bind_listener(bind_host, port).await?;
        Some(listener)
    } else {
        None
    };
    let https_port = https_listener
        .as_ref()
        .map(|listener| listener.local_addr().map(|addr| addr.port()))
        .transpose()?;

    let health_token = match store.replace_runtime_files(&current_exe, http_port, https_port) {
        Ok(token) => token,
        Err(error) => {
            store.clear_runtime_files();
            return Err(error);
        }
    };
    let health_token: Arc<str> = Arc::from(health_token);
    owns_runtime.store(true, Ordering::SeqCst);
    let lan_ip = if settings.lan {
        local_lan_ip_for_ipv4_listener()
    } else {
        None
    };
    eprintln!("jig proxy listening on http://{bind_host}:{http_port}");
    if settings.lan {
        eprintln!(
            "jig proxy LAN mode exposes process-owned loopback routes to devices that can reach this host; aliases remain loopback-client only. Use it only on trusted networks."
        );
    }
    if settings.lan {
        if let Some(ip) = lan_ip {
            eprintln!("jig proxy LAN address: http://{ip}:{http_port}");
        } else {
            eprintln!(
                "jig proxy LAN mode enabled, but no non-loopback IPv4 LAN address was detected for the IPv4 listener"
            );
        }
    }
    if let Some(actual) = https_port {
        eprintln!("jig proxy listening on https://{bind_host}:{actual}");
        if settings.lan {
            if let Some(ip) = lan_ip {
                eprintln!("jig proxy LAN TLS address: https://{ip}:{actual}");
            } else {
                eprintln!(
                    "jig proxy LAN TLS mode enabled, but no non-loopback IPv4 LAN address was detected for the IPv4 listener"
                );
            }
        }
    }

    let runtime_store = store.clone();
    let route_cache = RouteCache::new(store.clone());
    let limits = ProxyLimits::new();
    let listener_context = ListenerContext {
        proxy_port: http_port,
        lan_ip,
        health_token,
        capabilities: ProxyCapabilities {
            pid: std::process::id(),
            lan: settings.lan,
            https: https_port.is_some(),
            http2: https_port.is_some() && settings.http2,
        },
    };
    let http = serve_listener(
        http_listener,
        None,
        route_cache.clone(),
        limits.clone(),
        listener_context.clone(),
    );
    let result = if let Some(listener) = https_listener {
        let https_port = https_port.unwrap_or(settings.https_port.unwrap_or(1443));
        let tls_cache = TlsCache::new(store, settings.http2);
        let https_context = ListenerContext {
            proxy_port: https_port,
            ..listener_context
        };
        tokio::select! {
            result = http => result,
            result = serve_listener(listener, Some(tls_cache), route_cache, limits, https_context) => result,
        }
    } else {
        http.await
    };
    clear_runtime_files_if_owned(&runtime_store, &owns_runtime);
    result
}

fn clear_runtime_files_if_owned(store: &StateStore, owns_runtime: &AtomicBool) {
    if owns_runtime.swap(false, Ordering::SeqCst) {
        store.clear_runtime_files();
    }
}

async fn handle_request(
    req: Request<Incoming>,
    context: RequestContext,
    route_cache: RouteCache,
    limits: ProxyLimits,
) -> Result<Response<ProxyBody>, Infallible> {
    let Ok(request_permit) = limits.requests.clone().try_acquire_owned() else {
        return Ok(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "Too many proxy requests are active.",
        ));
    };
    let response = match route_request(
        req,
        context.clone(),
        route_cache,
        request_permit,
        limits.websockets.clone(),
    )
    .await
    {
        Ok(response) => response,
        Err(error) => {
            eprintln!(
                "jig proxy request from {} failed: {error:#}",
                context.remote_addr
            );
            error_response(StatusCode::BAD_GATEWAY, "Bad gateway.")
        }
    };
    Ok(response)
}

async fn route_request(
    req: Request<Incoming>,
    context: RequestContext,
    route_cache: RouteCache,
    request_permit: OwnedSemaphorePermit,
    websocket_limit: Arc<Semaphore>,
) -> Result<Response<ProxyBody>> {
    if req.method() == Method::CONNECT {
        return Ok(error_response(
            StatusCode::METHOD_NOT_ALLOWED,
            "CONNECT requests are not supported by Jig proxy.",
        ));
    }
    if let Some(response) = internal_probe_response(&req, &context) {
        return Ok(response);
    }
    let host = match request_host_or_bad_request(&req) {
        Ok(host) => host,
        Err(response) => return Ok(*response),
    };
    let routes = route_cache.routes().await?;
    let Some(route) = find_route(&routes, &host).cloned() else {
        return Ok(not_found_response(
            &routes,
            &host,
            context.proxy_port,
            context.tls,
            ip_is_loopback(context.remote_addr.ip()),
        ));
    };
    if !route_allowed_for_remote_client(&route, context.remote_addr.ip()) {
        return Ok(not_found_response(
            &routes,
            &host,
            context.proxy_port,
            context.tls,
            false,
        ));
    }
    let proxy_ports = route_cache.proxy_listener_ports().await?;
    if route_targets_active_proxy_listener(&route, context.local_ip, context.lan_ip, &proxy_ports) {
        return Ok(error_response(
            StatusCode::BAD_GATEWAY,
            "Jig proxy loop detected.",
        ));
    }

    if is_websocket(req.headers()) {
        if req.method() != Method::GET {
            return Ok(error_response(
                StatusCode::METHOD_NOT_ALLOWED,
                "WebSocket proxying requires a GET upgrade request.",
            ));
        }
        if req.version() != Version::HTTP_11 {
            return Ok(error_response(
                StatusCode::BAD_REQUEST,
                "WebSocket proxying is supported for HTTP/1.1 upgrade requests only.",
            ));
        }
        // The request permit covers the HTTP upgrade handshake only. Once the
        // tunnel is established, the WebSocket semaphore tracks long-lived
        // upgraded connections so they cannot exhaust regular HTTP capacity.
        let version = req.version();
        return websocket(
            req,
            context.remote_addr,
            route,
            context.tls,
            version,
            websocket_limit,
        )
        .await;
    }

    proxy_http(
        req,
        context.remote_addr,
        route_cache.client(),
        route,
        context.tls,
        request_permit,
    )
    .await
}

async fn proxy_http(
    req: Request<Incoming>,
    remote_addr: SocketAddr,
    client: ProxyClient,
    route: Route,
    tls: bool,
    request_permit: OwnedSemaphorePermit,
) -> Result<Response<ProxyBody>> {
    let (mut parts, body) = req.into_parts();
    let inbound_version = parts.version;
    let path = parts
        .uri
        .path_and_query()
        .map(hyper::http::uri::PathAndQuery::as_str)
        .unwrap_or("/");
    let uri: Uri = format!(
        "http://{}:{}{}",
        target_authority_host(&route.target_host),
        route.target_port,
        path
    )
    .parse()?;
    parts.uri = uri;
    // The legacy Hyper client is intentionally configured with `build_http()`,
    // so backend requests are normalized to HTTP/1.1 even when the client side
    // accepted HTTP/2 over TLS.
    parts.version = Version::HTTP_11;
    if let Err(error) = rewrite_proxy_headers(
        &mut parts.headers,
        remote_addr,
        &route,
        tls,
        inbound_version,
    ) {
        return Ok(error_response(
            StatusCode::BAD_REQUEST,
            &format!("Invalid Jig proxy headers: {error}"),
        ));
    }
    match request_content_length(&parts.headers) {
        Ok(Some(length)) if length > MAX_BACKEND_REQUEST_BODY_BYTES as u64 => {
            return Ok(error_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                "Request body exceeds Jig proxy forwarding limit.",
            ));
        }
        Ok(_) => {}
        Err(_) => {
            return Ok(error_response(
                StatusCode::BAD_REQUEST,
                "Invalid request Content-Length.",
            ));
        }
    }
    let body = limited_request_body(body);
    let proxied = Request::from_parts(parts, body);
    let response = match timeout(BACKEND_HTTP_RESPONSE_TIMEOUT, client.request(proxied)).await {
        Ok(Ok(response)) => response,
        Ok(Err(error)) if error_chain(&error).any(|cause| cause.is::<LengthLimitError>()) => {
            return Ok(error_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                "Request body exceeds Jig proxy forwarding limit.",
            ));
        }
        Ok(Err(error)) => return Err(error.into()),
        Err(_) => anyhow::bail!("Timed out waiting for backend response"),
    };
    let (mut parts, body) = response.into_parts();
    remove_hop_by_hop_headers(&mut parts.headers);
    remove_jig_proxy_headers(&mut parts.headers);
    append_via(&mut parts.headers, inbound_version);
    parts
        .headers
        .insert("x-jig-proxy", HeaderValue::from_static("1"));
    Ok(Response::from_parts(
        parts,
        body_with_request_permit(body, request_permit),
    ))
}

fn body_with_request_permit(body: Incoming, permit: OwnedSemaphorePermit) -> ProxyBody {
    let permit = Arc::new(permit);
    body.map_frame(move |frame| {
        let _permit = &permit;
        frame
    })
    .boxed_unsync()
}

fn limited_request_body(body: Incoming) -> ClientBody {
    Limited::new(body, MAX_BACKEND_REQUEST_BODY_BYTES).boxed_unsync()
}

async fn websocket(
    req: Request<Incoming>,
    remote_addr: SocketAddr,
    route: Route,
    tls: bool,
    version: Version,
    websocket_limit: Arc<Semaphore>,
) -> Result<Response<ProxyBody>> {
    if websocket_request_has_body(req.headers()) {
        return Ok(error_response(
            StatusCode::BAD_REQUEST,
            "WebSocket upgrade requests with request bodies are not supported.",
        ));
    }
    let Ok(websocket_permit) = websocket_limit.try_acquire_owned() else {
        return Ok(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "Too many WebSocket tunnels are already open.",
        ));
    };
    let path = req
        .uri()
        .path_and_query()
        .map(hyper::http::uri::PathAndQuery::as_str)
        .unwrap_or("/");
    if path.chars().any(|ch| ch.is_control() || ch == ' ') {
        return Ok(error_response(
            StatusCode::BAD_REQUEST,
            "WebSocket request path contains invalid characters.",
        ));
    }
    let websocket_accept = match websocket_accept_for_request(req.headers()) {
        Ok(value) => value,
        Err(error) => {
            return Ok(error_response(
                StatusCode::BAD_REQUEST,
                &format!("Invalid WebSocket upgrade request: {error}"),
            ));
        }
    };
    let target_ip = route
        .target_host
        .parse::<IpAddr>()
        .with_context(|| format!("Route target '{}' must be an IP literal", route.target_host))?;
    let mut backend = timeout(
        BACKEND_CONNECT_TIMEOUT,
        TcpStream::connect(SocketAddr::new(target_ip, route.target_port)),
    )
    .await
    .context("Timed out connecting to WebSocket backend")??;
    let mut headers = req.headers().clone();
    if let Err(error) = rewrite_proxy_headers(&mut headers, remote_addr, &route, tls, version) {
        return Ok(error_response(
            StatusCode::BAD_REQUEST,
            &format!("Invalid Jig proxy headers: {error}"),
        ));
    }
    headers.remove(CONTENT_LENGTH);
    headers.insert(CONNECTION, HeaderValue::from_static("Upgrade"));
    headers.insert(UPGRADE, HeaderValue::from_static("websocket"));
    let mut raw = format!("{} {} HTTP/1.1\r\n", req.method(), path);
    for (name, value) in &headers {
        if let Ok(value) = value.to_str() {
            // This manual HTTP/1.1 upgrade request is assembled from hyper
            // values: Method is typed, path_and_query was parsed by hyper, and
            // copied header names are already validated HeaderName values.
            // HeaderValue::to_str rejects CR/LF before copied values are used.
            if value.contains('\r') || value.contains('\n') {
                continue;
            }
            raw.push_str(name.as_str());
            raw.push_str(": ");
            raw.push_str(value);
            raw.push_str("\r\n");
        }
    }
    raw.push_str("\r\n");
    timeout(
        WEBSOCKET_BACKEND_WRITE_TIMEOUT,
        backend.write_all(raw.as_bytes()),
    )
    .await
    .context("Timed out writing WebSocket upgrade request to backend")??;

    let (status, headers, buffered) = timeout(
        BACKEND_HTTP_RESPONSE_TIMEOUT,
        read_backend_headers(&mut backend),
    )
    .await
    .context("Timed out waiting for WebSocket backend response headers")??;
    if status != StatusCode::SWITCHING_PROTOCOLS {
        // Non-101 WebSocket responses are usually small auth/error pages.
        // Drain them with explicit byte and time bounds before replying.
        let body = match timeout(
            BACKEND_BODY_DRAIN_TIMEOUT,
            complete_backend_body(&mut backend, &headers, buffered),
        )
        .await
        {
            Ok(result) => result?,
            Err(_) => anyhow::bail!("Timed out draining backend non-upgrade WebSocket response"),
        };
        let connection_headers = raw_connection_header_names(&headers);
        let mut builder = Response::builder().status(status);
        for (name, value) in headers {
            if raw_header_is_hop_by_hop(&name, &connection_headers)
                || name == CONTENT_LENGTH
                || is_jig_proxy_header(&name)
            {
                continue;
            }
            builder = builder.header(name, value);
        }
        builder = builder
            .header(CONTENT_LENGTH, body.len().to_string())
            .header(VIA, via_value(version));
        let mut response = builder.body(full_body(body))?;
        response
            .headers_mut()
            .insert("x-jig-proxy", HeaderValue::from_static("1"));
        return Ok(response);
    }
    if !websocket_accept_matches(&headers, &websocket_accept) {
        return Ok(error_response(
            StatusCode::BAD_GATEWAY,
            "WebSocket backend returned an invalid upgrade response.",
        ));
    }
    if !websocket_extensions_allowed(req.headers(), &headers) {
        return Ok(error_response(
            StatusCode::BAD_GATEWAY,
            "WebSocket backend negotiated unsupported extensions.",
        ));
    }
    if !websocket_subprotocol_allowed(req.headers(), &headers) {
        return Ok(error_response(
            StatusCode::BAD_GATEWAY,
            "WebSocket backend negotiated an unsupported subprotocol.",
        ));
    }
    let upgrade = hyper::upgrade::on(req);
    tokio::spawn(async move {
        let _websocket_permit = websocket_permit;
        let upgraded = match timeout(WEBSOCKET_UPGRADE_TIMEOUT, upgrade).await {
            Ok(Ok(upgraded)) => upgraded,
            Ok(Err(error)) => {
                eprintln!("jig proxy websocket upgrade failed after 101 response: {error}");
                return;
            }
            Err(_) => {
                eprintln!("jig proxy websocket upgrade timed out after 101 response");
                return;
            }
        };
        let mut client = TokioIo::new(upgraded);
        if !buffered.is_empty() {
            match timeout(WEBSOCKET_BACKEND_WRITE_TIMEOUT, client.write_all(&buffered)).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    eprintln!(
                        "jig proxy websocket failed to flush buffered backend bytes: {error}"
                    );
                    return;
                }
                Err(_) => {
                    eprintln!("jig proxy websocket timed out flushing buffered backend bytes");
                    return;
                }
            }
        }
        tunnel_websocket(client, backend).await;
    });

    let connection_headers = raw_connection_header_names(&headers);
    let mut builder = Response::builder().status(status);
    for (name, value) in headers {
        if raw_header_is_hop_by_hop(&name, &connection_headers) || is_jig_proxy_header(&name) {
            continue;
        }
        builder = builder.header(name, value);
    }
    let mut response = builder.body(empty_body())?;
    let headers = response.headers_mut();
    headers.insert(CONNECTION, HeaderValue::from_static("Upgrade"));
    headers.insert(UPGRADE, HeaderValue::from_static("websocket"));
    headers.append(VIA, header_value_or_default(via_value(version), VIA_VALUE));
    headers.insert("x-jig-proxy", HeaderValue::from_static("1"));
    Ok(response)
}

fn websocket_accept_for_request(headers: &HeaderMap) -> Result<String> {
    let mut keys = headers.get_all("sec-websocket-key").iter();
    let key = match (keys.next(), keys.next()) {
        (Some(key), None) => key,
        (None, _) => bail!("WebSocket request missing Sec-WebSocket-Key"),
        (Some(_), Some(_)) => bail!("WebSocket request has conflicting Sec-WebSocket-Key headers"),
    }
    .to_str()
    .context("WebSocket request has non-UTF8 Sec-WebSocket-Key")?;
    Ok(websocket_accept_for_key(key))
}

fn websocket_accept_for_key(key: &str) -> String {
    let mut sha1 = Sha1::new();
    sha1.update(key.as_bytes());
    sha1.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    BASE64_STANDARD.encode(sha1.finalize())
}

fn websocket_accept_matches(headers: &[(HeaderName, HeaderValue)], expected: &str) -> bool {
    let mut actual = None;
    for (_, value) in headers
        .iter()
        .filter(|(name, _)| name.as_str().eq_ignore_ascii_case("sec-websocket-accept"))
    {
        let Ok(value) = value.to_str() else {
            return false;
        };
        if actual.replace(value.trim()).is_some() {
            return false;
        }
    }
    actual == Some(expected)
}

fn websocket_extensions_allowed(
    request_headers: &HeaderMap,
    response_headers: &[(HeaderName, HeaderValue)],
) -> bool {
    let requested = websocket_extension_names(
        request_headers
            .get_all("sec-websocket-extensions")
            .iter()
            .filter_map(|value| value.to_str().ok()),
    );
    response_headers
        .iter()
        .filter(|(name, _)| {
            name.as_str()
                .eq_ignore_ascii_case("sec-websocket-extensions")
        })
        .all(|(_, value)| {
            value.to_str().ok().is_some_and(|value| {
                websocket_extension_names(std::iter::once(value))
                    .iter()
                    .all(|extension| requested.contains(extension))
            })
        })
}

fn websocket_extension_names<'a>(values: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
    values
        .into_iter()
        .flat_map(|value| value.split(','))
        .filter_map(|extension| extension.split(';').next())
        .map(str::trim)
        .filter(|extension| !extension.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

fn websocket_subprotocol_allowed(
    request_headers: &HeaderMap,
    response_headers: &[(HeaderName, HeaderValue)],
) -> bool {
    let requested = websocket_token_values(
        request_headers
            .get_all("sec-websocket-protocol")
            .iter()
            .filter_map(|value| value.to_str().ok()),
    );
    let mut selected = Vec::new();
    for (_, value) in response_headers
        .iter()
        .filter(|(name, _)| name.as_str().eq_ignore_ascii_case("sec-websocket-protocol"))
    {
        let Ok(value) = value.to_str() else {
            return false;
        };
        selected.extend(websocket_token_values(std::iter::once(value)));
    }
    match selected.as_slice() {
        [] => true,
        [protocol] => requested.iter().any(|item| item == protocol),
        _ => false,
    }
}

fn websocket_token_values<'a>(values: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    values
        .into_iter()
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

fn error_chain<'a>(
    error: &'a (dyn Error + 'static),
) -> impl Iterator<Item = &'a (dyn Error + 'static)> {
    std::iter::successors(Some(error), |&cause| cause.source())
}

fn is_disconnect_error(error: &(dyn Error + 'static)) -> bool {
    use std::io::ErrorKind;
    error_chain(error)
        .filter_map(|cause| cause.downcast_ref::<std::io::Error>())
        .any(|cause| {
            matches!(
                cause.kind(),
                ErrorKind::BrokenPipe | ErrorKind::ConnectionAborted | ErrorKind::ConnectionReset
            )
        })
}

#[cfg(test)]
mod tests;
