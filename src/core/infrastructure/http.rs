use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;

use rustls::{ClientConfig, RootCertStore};

const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_POOL_MAX_IDLE_PER_HOST: usize = 6;
const DEFAULT_TCP_KEEPALIVE: Duration = Duration::from_secs(15);
const DEFAULT_TCP_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(5);
const DEFAULT_TCP_KEEPALIVE_RETRIES: u32 = 2;
#[cfg(any(target_os = "android", target_os = "fuchsia", target_os = "linux"))]
const DEFAULT_TCP_USER_TIMEOUT: Duration = Duration::from_secs(12);

fn webpki_roots_store() -> Arc<RootCertStore> {
    static ROOTS: OnceLock<Arc<RootCertStore>> = OnceLock::new();
    Arc::clone(ROOTS.get_or_init(|| {
        Arc::new(RootCertStore::from_iter(
            webpki_roots::TLS_SERVER_ROOTS.iter().cloned(),
        ))
    }))
}

/// Creates an HTTP client builder that uses the bundled Mozilla root set and
/// bounded timeouts / keep-alive defaults suitable for mobile network handoffs.
///
/// Reqwest's platform verifier dynamically links Android system ICU APIs that
/// are unavailable on some supported API levels. A preconfigured rustls client
/// keeps certificate and hostname verification enabled without that private
/// platform dependency.
pub fn webpki_client_builder() -> reqwest::ClientBuilder {
    let mut tls = ClientConfig::builder()
        .with_root_certificates(webpki_roots_store())
        .with_no_client_auth();
    // Advertise HTTP/2 via ALPN so CDN image/API fetches multiplex over one
    // connection while falling back cleanly to HTTP/1.1 when unsupported.
    tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    let builder = reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .connect_timeout(DEFAULT_CONNECT_TIMEOUT)
        .pool_idle_timeout(DEFAULT_POOL_IDLE_TIMEOUT)
        .pool_max_idle_per_host(DEFAULT_POOL_MAX_IDLE_PER_HOST)
        .tcp_keepalive(DEFAULT_TCP_KEEPALIVE)
        .tcp_keepalive_interval(DEFAULT_TCP_KEEPALIVE_INTERVAL)
        .tcp_keepalive_retries(DEFAULT_TCP_KEEPALIVE_RETRIES);
    #[cfg(any(target_os = "android", target_os = "fuchsia", target_os = "linux"))]
    let builder = builder.tcp_user_timeout(DEFAULT_TCP_USER_TIMEOUT);
    builder
}

struct ResettableClientInner {
    current: RwLock<reqwest::Client>,
    build: Box<dyn Fn() -> Result<reqwest::Client, reqwest::Error> + Send + Sync>,
}

/// Thread-safe `reqwest::Client` holder that can atomically swap in a fresh
/// client (with an empty connection pool and fresh TLS session state) when the
/// underlying OS network changes (e.g. Android Wi-Fi <-> cellular handoff).
#[derive(Clone)]
pub struct ResettableClient {
    inner: Arc<ResettableClientInner>,
}

impl ResettableClient {
    pub fn new(
        build: impl Fn() -> Result<reqwest::Client, reqwest::Error> + Send + Sync + 'static,
    ) -> Result<Self, reqwest::Error> {
        let initial = build()?;
        Ok(Self {
            inner: Arc::new(ResettableClientInner {
                current: RwLock::new(initial),
                build: Box::new(build),
            }),
        })
    }

    pub fn current(&self) -> reqwest::Client {
        self.inner
            .current
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn reset(&self) -> Result<(), reqwest::Error> {
        let fresh = (self.inner.build)()?;
        let mut slot = self
            .inner
            .current
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *slot = fresh;
        Ok(())
    }

    pub fn get<U: reqwest::IntoUrl>(&self, url: U) -> reqwest::RequestBuilder {
        self.current().get(url)
    }

    pub fn post<U: reqwest::IntoUrl>(&self, url: U) -> reqwest::RequestBuilder {
        self.current().post(url)
    }

    pub fn head<U: reqwest::IntoUrl>(&self, url: U) -> reqwest::RequestBuilder {
        self.current().head(url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn resettable_client_evicts_pooled_keepalive_connections_on_reset() {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let accepts = Arc::new(AtomicUsize::new(0));
        let accepts_server = Arc::clone(&accepts);
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                accepts_server.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    loop {
                        match socket.read(&mut buf).await {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {
                                let reply = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: keep-alive\r\n\r\nok";
                                if socket.write_all(reply).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                });
            }
        });

        let client = ResettableClient::new(|| webpki_client_builder().no_proxy().build()).unwrap();
        let url = format!("http://{addr}/ping");
        assert_eq!(client.get(&url).send().await.unwrap().text().await.unwrap(), "ok");
        assert_eq!(accepts.load(Ordering::SeqCst), 1);

        // Second request reuses the pooled keep-alive socket.
        assert_eq!(client.get(&url).send().await.unwrap().text().await.unwrap(), "ok");
        assert_eq!(accepts.load(Ordering::SeqCst), 1);

        // After reset (e.g. Wi-Fi -> cellular switch), a brand-new TCP connection must be opened.
        client.reset().unwrap();
        assert_eq!(client.get(&url).send().await.unwrap().text().await.unwrap(), "ok");
        assert_eq!(accepts.load(Ordering::SeqCst), 2);
    }
}
