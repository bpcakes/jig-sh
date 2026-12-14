//! Accept and serve bounded proxy connections on the HTTP and HTTPS listeners.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use hyper::service::service_fn;
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout};
use tokio_rustls::server::TlsStream;

use super::{
    ListenerContext, ProxyLimits, RequestContext, RouteCache, TlsCache, handle_request,
    is_disconnect_error,
};

const HTTP2_MAX_CONCURRENT_STREAMS: u32 = 64;
const HTTP2_MAX_FRAME_SIZE: u32 = 16 * 1024;
const HTTP2_MAX_HEADER_LIST_SIZE: u32 = 64 * 1024;
const HTTP2_KEEP_ALIVE_INTERVAL: Duration = Duration::from_secs(10);
const HTTP2_KEEP_ALIVE_TIMEOUT: Duration = Duration::from_secs(5);
const HTTP1_HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);
const TLS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const ACCEPT_ERROR_BACKOFF: Duration = Duration::from_millis(100);
const MAX_CONSECUTIVE_ACCEPT_ERRORS: u32 = 10;

pub(super) async fn bind_listener(bind_host: &str, port: u16) -> Result<TcpListener> {
    TcpListener::bind((bind_host, port))
        .await
        .map_err(|error| {
            if port < 1024 && port != 0 && error.kind() == std::io::ErrorKind::PermissionDenied {
                anyhow::anyhow!(
                    "Failed to bind privileged port {port}: {error}. Choose a port >= 1024, run the proxy as a root-owned service, or grant the Jig binary bind privileges first. On Linux, use `sudo setcap 'cap_net_bind_service=+ep' <path-to-jig>` for the installed binary; on macOS, use a root LaunchDaemon or a local port-forward from 80/443 to an unprivileged Jig proxy port."
                )
            } else {
                error.into()
            }
        })
}

pub(super) async fn serve_listener(
    listener: TcpListener,
    tls: Option<TlsCache>,
    route_cache: RouteCache,
    limits: ProxyLimits,
    context: ListenerContext,
) -> Result<()> {
    let scheme = if tls.is_some() { "https" } else { "http" };
    let mut consecutive_accept_errors = 0u32;
    loop {
        // Leave excess sockets in the OS backlog until capacity is available.
        let Ok(permit) = limits.connections.clone().acquire_owned().await else {
            bail!("jig proxy {scheme} connection limiter closed")
        };
        let (stream, remote_addr) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(error) => {
                drop(permit);
                consecutive_accept_errors += 1;
                eprintln!("jig proxy {scheme} accept error: {error}");
                if consecutive_accept_errors >= MAX_CONSECUTIVE_ACCEPT_ERRORS {
                    bail!(
                        "jig proxy {scheme} listener failed {consecutive_accept_errors} consecutive accepts; exiting"
                    );
                }
                sleep(ACCEPT_ERROR_BACKOFF).await;
                continue;
            }
        };
        consecutive_accept_errors = 0;
        let request_context = RequestContext {
            remote_addr,
            proxy_port: context.proxy_port,
            tls: tls.is_some(),
            local_ip: stream
                .local_addr()
                .map(|addr| addr.ip())
                .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
            lan_ip: context.lan_ip,
            health_token: context.health_token.clone(),
            capabilities: context.capabilities,
        };
        let route_cache = route_cache.clone();
        let limits = limits.clone();
        let tls = tls.clone();
        tokio::spawn(async move {
            // Hold the permit through certificate loading, handshake, and serving.
            let _permit = permit;
            if let Some(tls) = tls {
                if let Some(stream) = accept_tls(&tls, stream, remote_addr).await {
                    serve_connection(stream, request_context, route_cache, limits, tls.http2).await;
                }
            } else {
                serve_connection(stream, request_context, route_cache, limits, false).await;
            }
        });
    }
}

async fn accept_tls(
    cache: &TlsCache,
    stream: TcpStream,
    remote_addr: SocketAddr,
) -> Option<TlsStream<TcpStream>> {
    // Bound both certificate reload and the wait for the first ClientHello.
    let handshake = async {
        let tls = cache
            .acceptor()
            .await
            .context("failed to load TLS certificate")?;
        tls.accept(stream).await.context("TLS handshake failed")
    };
    match timeout(TLS_HANDSHAKE_TIMEOUT, handshake).await {
        Ok(Ok(stream)) => Some(stream),
        Ok(Err(error)) => {
            eprintln!("jig proxy TLS handshake from {remote_addr} failed: {error}");
            None
        }
        Err(_) => {
            eprintln!("jig proxy TLS handshake timed out");
            None
        }
    }
}

async fn serve_connection<S>(
    stream: S,
    context: RequestContext,
    route_cache: RouteCache,
    limits: ProxyLimits,
    http2: bool,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let scheme = if context.tls { "https" } else { "http" };
    let service = service_fn(move |req| {
        handle_request(req, context.clone(), route_cache.clone(), limits.clone())
    });
    let io = TokioIo::new(stream);
    // Keep HTTP/1 single-request so idle clients cannot pin connection permits.
    let result = if http2 {
        let mut builder = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new());
        builder
            .http1()
            .timer(TokioTimer::new())
            .header_read_timeout(HTTP1_HEADER_READ_TIMEOUT)
            .keep_alive(false);
        builder
            .http2()
            .timer(TokioTimer::new())
            .max_concurrent_streams(Some(HTTP2_MAX_CONCURRENT_STREAMS))
            .keep_alive_interval(Some(HTTP2_KEEP_ALIVE_INTERVAL))
            .keep_alive_timeout(HTTP2_KEEP_ALIVE_TIMEOUT)
            .max_frame_size(Some(HTTP2_MAX_FRAME_SIZE))
            .max_header_list_size(HTTP2_MAX_HEADER_LIST_SIZE);
        builder.serve_connection_with_upgrades(io, service).await
    } else {
        let mut builder = hyper::server::conn::http1::Builder::new();
        builder
            .timer(TokioTimer::new())
            .header_read_timeout(HTTP1_HEADER_READ_TIMEOUT)
            .keep_alive(false);
        builder
            .serve_connection(io, service)
            .with_upgrades()
            .await
            .map_err(Into::into)
    };
    if let Err(error) = result
        && !is_disconnect_error(error.as_ref())
    {
        eprintln!("jig proxy {scheme} connection error: {error}");
    }
}
