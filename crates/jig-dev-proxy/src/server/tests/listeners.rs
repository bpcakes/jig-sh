use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::time::timeout;

use super::test_capabilities;
use crate::server::{ListenerContext, ProxyLimits, RouteCache, TlsCache, serve_listener};
use crate::state::StateStore;
use crate::test_tempdir as tempdir;

fn context(listener: &TcpListener, https: bool, http2: bool) -> ListenerContext {
    ListenerContext {
        proxy_port: listener.local_addr().unwrap().port(),
        lan_ip: None,
        health_token: Arc::from("test-health-token"),
        capabilities: test_capabilities(https, http2),
    }
}

#[tokio::test]
async fn both_listeners_check_the_connection_limit_before_accepting() {
    let temp = tempdir().unwrap();
    let store = StateStore::resolve(Some(temp.path().to_path_buf())).unwrap();
    for https in [false, true] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let limits = ProxyLimits::new();
        limits.connections.close();
        let tls = https.then(|| TlsCache::new(store.clone(), false));
        let context = context(&listener, https, false);

        // No client connects. Waiting for accept before the permit would hang here.
        let result = timeout(
            Duration::from_secs(2),
            serve_listener(
                listener,
                tls,
                RouteCache::new(store.clone()),
                limits,
                context,
            ),
        )
        .await
        .expect("closed connection limit must stop the listener");
        let scheme = if https { "https" } else { "http" };
        assert_eq!(
            result.unwrap_err().to_string(),
            format!("jig proxy {scheme} connection limiter closed")
        );
    }
}

#[tokio::test]
async fn request_limit_exhaustion_returns_service_unavailable() {
    let temp = tempdir().unwrap();
    let store = StateStore::resolve(Some(temp.path().to_path_buf())).unwrap();
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let context = context(&listener, false, false);
    let server = tokio::spawn(serve_listener(
        listener,
        None,
        RouteCache::new(store),
        ProxyLimits {
            connections: Arc::new(Semaphore::new(8)),
            requests: Arc::new(Semaphore::new(0)),
            websockets: Arc::new(Semaphore::new(8)),
        },
        context,
    ));

    let mut client = TcpStream::connect(addr).await.unwrap();
    client
        .write_all(b"GET / HTTP/1.1\r\nHost: web.demo.localhost\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut received = Vec::new();
    timeout(Duration::from_secs(2), client.read_to_end(&mut received))
        .await
        .unwrap()
        .unwrap();
    let response = String::from_utf8_lossy(&received);

    assert!(response.contains("503 Service Unavailable"));
    assert!(response.contains("Too many proxy requests are active."));
    server.abort();
}

#[cfg(unix)]
#[tokio::test]
async fn https_proxy_serves_h2_requests() {
    check_https_request(true).await;
}

#[cfg(unix)]
#[tokio::test]
async fn https_proxy_serves_http1_without_h2() {
    check_https_request(false).await;
}

#[cfg(unix)]
async fn check_https_request(http2: bool) {
    use std::io::BufReader;

    use crate::state::now_ms;
    use crate::types::{ProxySettings, Route, RouteMode};
    use bytes::Bytes;
    use http_body_util::{BodyExt, Empty};
    use hyper::header::HOST;
    use hyper::{Request, StatusCode};
    use hyper_util::rt::{TokioExecutor, TokioIo};
    use rustls::pki_types::ServerName;
    use tokio_rustls::TlsConnector;

    let temp = tempdir().unwrap();
    let settings = ProxySettings {
        state_dir: Some(temp.path().to_path_buf()),
        https: true,
        http2,
        ..ProxySettings::default()
    };
    let hostname = "web.demo.localhost";
    crate::certs::ensure_for_hosts(&settings, &[hostname.to_string()]).unwrap();
    let store = StateStore::resolve(settings.state_dir.clone()).unwrap();
    let backend = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let backend_port = backend.local_addr().unwrap().port();
    let backend_task = tokio::spawn(async move {
        let (mut stream, _) = backend.accept().await.unwrap();
        let mut request = [0u8; 1024];
        let _ = stream.read(&mut request).await.unwrap();
        stream
            .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 6\r\n\r\nproxy\n")
            .await
            .unwrap();
    });
    store
        .add_route(Route {
            hostname: hostname.into(),
            target_host: "127.0.0.1".into(),
            target_port: backend_port,
            owner_pid: None,
            owner_start_token: None,
            mode: RouteMode::Alias,
            created_at_ms: now_ms(),
        })
        .unwrap();

    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let route_cache = RouteCache::new(store.clone());
    let tls_cache = TlsCache::new(store.clone(), http2);
    let context = context(&listener, true, http2);
    let server = tokio::spawn(serve_listener(
        listener,
        Some(tls_cache),
        route_cache,
        ProxyLimits::new(),
        context,
    ));

    let mut roots = rustls::RootCertStore::empty();
    let cert_file = std::fs::File::open(store.ca_path()).unwrap();
    for cert in rustls_pemfile::certs(&mut BufReader::new(cert_file)) {
        roots.add(cert.unwrap()).unwrap();
    }
    let mut client_config = rustls::ClientConfig::builder_with_provider(
        rustls::crypto::aws_lc_rs::default_provider().into(),
    )
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    client_config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];

    let connector = TlsConnector::from(Arc::new(client_config));
    let server_name = ServerName::try_from(hostname).unwrap().to_owned();
    let stream = TcpStream::connect(addr).await.unwrap();
    let tls = connector.connect(server_name, stream).await.unwrap();
    let protocol = if http2 {
        b"h2".as_slice()
    } else {
        b"http/1.1".as_slice()
    };
    assert_eq!(tls.get_ref().1.alpn_protocol(), Some(protocol));
    let request = Request::builder()
        .uri(format!("https://{hostname}/"))
        .header(HOST, hostname)
        .body(Empty::<Bytes>::new())
        .unwrap();
    let io = TokioIo::new(tls);
    let response = if http2 {
        let (mut sender, connection) =
            hyper::client::conn::http2::handshake(TokioExecutor::new(), io)
                .await
                .unwrap();
        tokio::spawn(connection);
        sender.send_request(request).await.unwrap()
    } else {
        let (mut sender, connection) = hyper::client::conn::http1::handshake(io).await.unwrap();
        tokio::spawn(connection);
        sender.send_request(request).await.unwrap()
    };
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(body, Bytes::from_static(b"proxy\n"));
    backend_task.await.unwrap();
    server.abort();
}
