//! Short-lived snapshots of route and TLS files used by the proxy.

use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use tokio_rustls::TlsAcceptor;

use super::tls::tls_acceptor;
use super::{BACKEND_CONNECT_TIMEOUT, ClientBody};
use crate::state::{FileSignature, StateStore, file_signature};
use crate::types::Route;

pub(super) type ProxyClient = Client<HttpConnector, ClientBody>;
type TlsSignature = (FileSignature, FileSignature);
type SharedSnapshot<S, V> = Arc<RwLock<Option<Snapshot<S, V>>>>;

// Bound reuse even when a same-size rewrite has the same coarse timestamp.
const MAX_AGE: Duration = Duration::from_millis(500);

struct Snapshot<S, V> {
    signature: S,
    loaded_at: Instant,
    value: V,
}

impl<S: PartialEq, V: Clone> Snapshot<S, V> {
    fn new(signature: S, value: V) -> Self {
        Self {
            signature,
            loaded_at: Instant::now(),
            value,
        }
    }

    fn get(&self, observed: &S) -> Option<V> {
        (&self.signature == observed && self.loaded_at.elapsed() <= MAX_AGE)
            .then(|| self.value.clone())
    }
}

#[derive(Clone)]
pub(super) struct RouteCache {
    store: StateStore,
    client: ProxyClient,
    inner: SharedSnapshot<FileSignature, Arc<Vec<Route>>>,
}

impl RouteCache {
    pub(super) fn new(store: StateStore) -> Self {
        let mut connector = HttpConnector::new();
        connector.set_connect_timeout(Some(BACKEND_CONNECT_TIMEOUT));
        let client = Client::builder(TokioExecutor::new())
            .pool_max_idle_per_host(0)
            .pool_idle_timeout(Duration::from_secs(30))
            .build(connector);
        Self {
            store,
            client,
            inner: Arc::default(),
        }
    }

    pub(super) fn client(&self) -> ProxyClient {
        self.client.clone()
    }

    pub(super) async fn proxy_listener_ports(&self) -> Result<Vec<u16>> {
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            let mut ports = Vec::new();
            if let Some(port) = store.read_http_port()? {
                ports.push(port);
            }
            if let Some(port) = store.read_https_port()? {
                ports.push(port);
            }
            ports.sort_unstable();
            ports.dedup();
            Ok::<_, anyhow::Error>(ports)
        })
        .await
        .context("Proxy listener port loading task failed")?
    }

    pub(super) async fn routes(&self) -> Result<Arc<Vec<Route>>> {
        let store = self.store.clone();
        let signature = tokio::task::spawn_blocking(move || store.routes_signature())
            .await
            .context("Route signature task failed")?;
        {
            let cache = self
                .inner
                .read()
                .map_err(|_| anyhow::anyhow!("jig proxy route cache read lock was poisoned"))?;
            if let Some(routes) = cache.as_ref().and_then(|entry| entry.get(&signature)) {
                return Ok(routes);
            }
        }

        let store = self.store.clone();
        let (routes, signature) =
            tokio::task::spawn_blocking(move || best_effort_routes_snapshot(&store))
                .await
                .context("Route loading task failed")??;
        {
            let mut cache = self
                .inner
                .write()
                .map_err(|_| anyhow::anyhow!("jig proxy route cache write lock was poisoned"))?;
            if let Some(routes) = cache.as_ref().and_then(|entry| entry.get(&signature)) {
                return Ok(routes);
            }
            // An absent or unstable signature invalidates the previous snapshot.
            *cache = signature
                .is_some()
                .then(|| Snapshot::new(signature, Arc::clone(&routes)));
        }
        Ok(routes)
    }
}

fn best_effort_routes_snapshot(store: &StateStore) -> Result<(Arc<Vec<Route>>, FileSignature)> {
    let mut signature = store.routes_signature();
    let mut routes = Arc::new(store.read_routes(true)?);
    let after_read = store.routes_signature();
    if after_read != signature {
        signature = after_read;
        routes = Arc::new(store.read_routes(true)?);
        if store.routes_signature() != signature {
            // Route writes raced both reads. Return the latest routes but no
            // signature so callers can serve this request without caching a
            // snapshot whose freshness was not proven.
            return Ok((routes, None));
        }
    }
    Ok((routes, signature))
}

#[derive(Clone)]
pub(super) struct TlsCache {
    store: StateStore,
    pub(super) http2: bool,
    inner: SharedSnapshot<TlsSignature, TlsAcceptor>,
}

impl TlsCache {
    pub(super) fn new(store: StateStore, http2: bool) -> Self {
        Self {
            store,
            http2,
            inner: Arc::default(),
        }
    }

    pub(super) async fn acceptor(&self) -> Result<TlsAcceptor> {
        // Even when one certificate file is absent, the pair is an observation.
        let store = self.store.clone();
        let signature = tokio::task::spawn_blocking(move || {
            (
                file_signature(&store.leaf_path()),
                file_signature(&store.leaf_key_path()),
            )
        })
        .await
        .context("TLS certificate signature task failed")?;
        {
            let cache = self
                .inner
                .read()
                .map_err(|_| anyhow::anyhow!("jig proxy TLS cache read lock was poisoned"))?;
            if let Some(acceptor) = cache.as_ref().and_then(|entry| entry.get(&signature)) {
                return Ok(acceptor);
            }
        }
        {
            let cache = self
                .inner
                .write()
                .map_err(|_| anyhow::anyhow!("jig proxy TLS cache write lock was poisoned"))?;
            if let Some(acceptor) = cache.as_ref().and_then(|entry| entry.get(&signature)) {
                return Ok(acceptor);
            }
        }
        let store = self.store.clone();
        let http2 = self.http2;
        let acceptor = tokio::task::spawn_blocking(move || tls_acceptor(&store, http2))
            .await
            .context("TLS certificate loading task failed")??;
        {
            let mut cache = self
                .inner
                .write()
                .map_err(|_| anyhow::anyhow!("jig proxy TLS cache write lock was poisoned"))?;
            *cache = Some(Snapshot::new(signature, acceptor.clone()));
        }
        Ok(acceptor)
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use super::{Duration, Instant, MAX_AGE, TlsCache};
    use super::{RouteCache, StateStore};
    use crate::state::now_ms;
    use crate::test_tempdir as tempdir;
    #[cfg(unix)]
    use crate::types::ProxySettings;
    use crate::types::{Route, RouteMode};

    #[cfg(unix)]
    #[tokio::test]
    async fn tls_cache_reloads_after_freshness_ttl() {
        let temp = tempdir().unwrap();
        let settings = ProxySettings {
            state_dir: Some(temp.path().to_path_buf()),
            https: true,
            ..ProxySettings::default()
        };
        crate::certs::ensure_for_hosts(&settings, &["web.demo.localhost".into()]).unwrap();
        let store = StateStore::resolve(settings.state_dir.clone()).unwrap();
        let cache = TlsCache::new(store, true);
        cache.acceptor().await.unwrap();

        let stale_loaded_at = Instant::now() - MAX_AGE - Duration::from_millis(1);
        {
            let mut inner = cache.inner.write().unwrap();
            inner.as_mut().unwrap().loaded_at = stale_loaded_at;
        }

        cache.acceptor().await.unwrap();
        assert!(cache.inner.read().unwrap().as_ref().unwrap().loaded_at > stale_loaded_at);
    }

    #[tokio::test]
    async fn route_cache_invalidates_after_route_file_changes() {
        let temp = tempdir().unwrap();
        let store = StateStore::resolve(Some(temp.path().to_path_buf())).unwrap();
        let cache = RouteCache::new(store.clone());

        assert!(cache.routes().await.unwrap().is_empty());

        store
            .add_route(Route {
                hostname: "cache.demo.localhost".into(),
                target_host: "127.0.0.1".into(),
                target_port: 4000,
                owner_pid: None,
                owner_start_token: None,
                mode: RouteMode::Alias,
                created_at_ms: now_ms(),
            })
            .unwrap();

        let routes = cache.routes().await.unwrap();
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].hostname, "cache.demo.localhost");

        // An absent file must clear the last proven snapshot, even within the TTL.
        assert!(cache.inner.read().unwrap().is_some());
        std::fs::remove_file(temp.path().join("routes.json")).unwrap();
        assert!(cache.routes().await.unwrap().is_empty());
        assert!(cache.inner.read().unwrap().is_none());
    }
}
