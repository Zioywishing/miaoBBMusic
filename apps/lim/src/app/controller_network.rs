//! Opt-in, per-activation networking. Requests never use the app's authenticated
//! client, cookie jar, gateway, proxy settings, headers, or redirect policy.
use super::*;
use futures_util::{SinkExt, StreamExt};
use reqwest::{Client, Url};
use std::net::{IpAddr, SocketAddr};
use tokio::{
    net::{TcpStream, lookup_host},
    runtime::Handle,
    sync::mpsc as channel,
    task::JoinHandle,
    time::timeout,
};
use tokio_tungstenite::{
    WebSocketStream, client_async_tls_with_config,
    tungstenite::{Message, protocol::WebSocketConfig},
};

const MAX_TEXT: usize = 8192;
const CONNECT: Duration = Duration::from_secs(12);
const MAX_AGE: Duration = Duration::from_secs(60);

fn destination(value: &str, ws: bool) -> Result<Url> {
    ensure!(
        value.len() <= 2048 && !value.chars().any(char::is_control),
        "地址无效"
    );
    let url = Url::parse(value).map_err(|_| anyhow!("无法识别网址"))?;
    ensure!(
        url.scheme() == if ws { "wss" } else { "https" }
            && url.port_or_known_default() == Some(443),
        "仅支持 HTTPS 或 WSS 默认端口"
    );
    ensure!(
        url.username().is_empty() && url.password().is_none() && url.fragment().is_none(),
        "地址不能包含凭据或片段"
    );
    let domain = url.domain().context("请输入公网域名")?;
    ensure!(
        domain.contains('.')
            && domain.len() <= 253
            && !domain.ends_with('.')
            && ![
                ".localhost",
                ".local",
                ".internal",
                ".lan",
                ".home",
                ".onion"
            ]
            .iter()
            .any(|suffix| domain.ends_with(suffix)),
        "仅支持公网域名"
    );
    Ok(url)
}

// Resolve once and pin the destination of this request. Exclude loopback,
// private, link-local, carrier NAT, multicast, documentation and other
// non-public ranges. This applies equally to HTTPS and secure WebSockets.
fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => !matches!(
            v.octets(),
            [0 | 10 | 127 | 224..=255, ..]
                | [100, 64..=127, ..]
                | [169, 254, ..]
                | [172, 16..=31, ..]
                | [192, 0, 0 | 2, _]
                | [192, 88, 99, _]
                | [192, 168, ..]
                | [198, 18 | 19, ..]
                | [198, 51, 100, _]
                | [203, 0, 113, _]
        ),
        IpAddr::V6(v) => {
            let [first, second, ..] = v.segments();
            (0x2000..0x4000).contains(&first)
                && first != 0x2002
                && !(first == 0x2001 && (second <= 0x01ff || second == 0x0db8))
                && !(first == 0x3fff && second <= 0x0fff)
        }
    }
}
async fn resolve(url: &Url) -> Result<Vec<SocketAddr>> {
    let domain = url.domain().context("缺少域名")?;
    let addresses: Vec<_> = lookup_host((domain, 443)).await?.take(8).collect();
    ensure!(
        !addresses.is_empty() && addresses.iter().all(|v| public(v.ip())),
        "目标地址不可用"
    );
    Ok(addresses)
}
fn client() -> reqwest::ClientBuilder {
    Client::builder()
        .no_proxy()
        .timeout(CONNECT)
        .redirect(reqwest::redirect::Policy::none())
}
async fn get_text(client: Client, url: Url) -> Result<Value> {
    let mut response = client.get(url).send().await?;
    ensure!(!response.status().is_redirection(), "不支持重定向");
    ensure!(
        response
            .content_length()
            .is_none_or(|n| n <= MAX_TEXT as u64),
        "响应过大"
    );
    let status = response.status().as_u16();
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(bytes.len() + chunk.len() <= MAX_TEXT, "响应过大");
        bytes.extend_from_slice(&chunk);
    }
    let text = String::from_utf8(bytes)?;
    Ok(json!({"type":"http","status":status,"text":text}))
}
async fn get(url: Url) -> Result<Value> {
    let addrs = resolve(&url).await?;
    let client = client()
        .https_only(true)
        .resolve_to_addrs(url.domain().unwrap(), &addrs)
        .build()?;
    get_text(client, url).await
}

struct Events {
    tx: mpsc::SyncSender<Value>,
    wake: Box<dyn Fn() + Send + Sync>,
}
impl Events {
    fn emit(&self, value: Value) -> Result<()> {
        self.tx
            .try_send(value)
            .map_err(|_| anyhow!("网络消息过多"))?;
        (self.wake)();
        Ok(())
    }
}
async fn pump<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + Unpin>(
    mut socket: WebSocketStream<S>,
    mut input: channel::Receiver<String>,
    events: &Events,
) -> Result<()> {
    events.emit(json!({"type":"open"}))?;
    let mut interval = tokio::time::interval(Duration::from_millis(125));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            send = input.recv() => {
                let Some(text)=send else {break;};
                timeout(Duration::from_secs(5),socket.send(Message::Text(text.into()))).await??;
            },
            frame = socket.next() => match frame.transpose()? {
                Some(Message::Text(message)) => {
                    ensure!(message.len()<=MAX_TEXT,"消息过长");
                    interval.tick().await;
                    events.emit(json!({"type":"message","text":message.as_str()}))?;
                }
                Some(Message::Close(_)) | None => break,
                Some(Message::Ping(_)) => {socket.flush().await?;},
                Some(Message::Binary(_)) => return Err(anyhow!("仅支持文字消息")),
                _=>{}
            }
        }
    }
    let _ = timeout(Duration::from_secs(1), socket.close(None)).await;
    Ok(())
}

async fn connect(url: Url, input: channel::Receiver<String>, events: &Events) -> Result<()> {
    let socket = timeout(CONNECT, async {
        let addresses = resolve(&url).await?;
        let tcp = TcpStream::connect(addresses.as_slice()).await?;
        let config = WebSocketConfig::default()
            .max_message_size(Some(MAX_TEXT))
            .max_frame_size(Some(MAX_TEXT));
        let (socket, _) =
            client_async_tls_with_config(url.as_str(), tcp, Some(config), None).await?;
        Ok::<_, anyhow::Error>(socket)
    })
    .await??;
    timeout(Duration::from_secs(300), pump(socket, input, events)).await??;
    Ok(())
}

struct Proposal {
    ticket: u64,
    url: Url,
    created: Instant,
}
struct Connection {
    task: JoinHandle<()>,
    input: Option<channel::Sender<String>>,
    rx: mpsc::Receiver<Value>,
}
impl Drop for Connection {
    fn drop(&mut self) {
        self.task.abort();
    }
}
#[derive(Default)]
pub(super) struct Network {
    pending: Option<Proposal>,
    active: Option<Connection>,
}

impl Controllers {
    pub(crate) fn propose(&mut self, req: &Request) -> Result<(String, Value)> {
        ensure!(req.current() && req.gesture, "请通过插件操作发起联网请求");
        let entry = self
            .entries
            .get_mut(req.id())
            .filter(|e| e.key.token == req.key.token)
            .context("控制器已停用")?;
        let ws = req.data["command"] == "connect";
        let url = destination(text(&req.data["url"]), ws)?;
        let origin = format!("{}://{}", url.scheme(), url.domain().unwrap());
        self.serial = self.serial.wrapping_add(1);
        entry.network.pending = Some(Proposal {
            ticket: self.serial,
            url,
            created: Instant::now(),
        });
        let mut target = req.target();
        target["approveNetwork"] = json!(self.serial);
        Ok((origin, target))
    }
    pub(crate) fn approve_network(
        &mut self,
        data: &Value,
        runtime: &Handle,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<()> {
        let entry = self
            .entries
            .get_mut(text(&data["id"]))
            .context("控制器已停用")?;
        ensure!(
            entry.key.revision == data["revision"] && entry.error.is_none(),
            "控制器版本已变更"
        );
        let network = &mut entry.network;
        ensure!(
            network.pending.as_ref().is_some_and(
                |p| data["approveNetwork"] == p.ticket && p.created.elapsed() < MAX_AGE
            ),
            "联网确认已过期，请重试"
        );
        let url = network.pending.take().unwrap().url;
        let ws = url.scheme() == "wss";
        let (tx, rx) = mpsc::sync_channel(8);
        let events = Events {
            tx,
            wake: Box::new(wake),
        };
        let (outgoing, input) = channel::channel(8);
        let task = runtime.spawn(async move {
            let result = if ws {
                connect(url, input, &events)
                    .await
                    .map(|()| json!({"type":"close"}))
            } else {
                match timeout(CONNECT, get(url)).await {
                    Ok(res) => res,
                    Err(_) => Err(anyhow!("timeout")),
                }
            };
            // Raw transport errors can include the URL and headers. Scripts
            // only receive a generic failure event.
            let _ = events.emit(result.unwrap_or_else(|_| json!({"type":"error"})));
        });
        network.active = Some(Connection {
            task,
            rx,
            input: ws.then_some(outgoing),
        });
        Ok(())
    }
    pub(crate) fn socket_command(&mut self, req: &Request) -> &'static str {
        let Some(entry) = self
            .entries
            .get_mut(req.id())
            .filter(|e| e.key.token == req.key.token)
        else {
            return "stale";
        };
        if req.data["command"] == "close" {
            entry.network = Network::default();
            self.emit(&req.key, "network", json!({"type":"close"}));
            return "accepted";
        }
        let Some(input) = entry.network.active.as_ref().and_then(|c| c.input.as_ref()) else {
            return "unavailable";
        };
        let Some(msg) = req.data["text"].as_str().filter(|v| v.len() <= 4096) else {
            return "invalid";
        };
        if input.try_send(msg.to_string()).is_ok() {
            "accepted"
        } else {
            "busy"
        }
    }
    pub(crate) fn poll_network(&mut self) {
        for entry in self.entries.values_mut() {
            let network = &mut entry.network;
            if network
                .pending
                .as_ref()
                .is_some_and(|p| p.created.elapsed() >= MAX_AGE)
            {
                network.pending = None;
                if entry.subscriptions.contains("network") && entry.events.len() < 8 {
                    entry
                        .events
                        .push(json!({"type":"network","data":{"type":"error"}}));
                }
            }
            if let Some(conn) = &network.active {
                let mut finished = false;
                while entry.events.len() < 4 {
                    match conn.rx.try_recv() {
                        Ok(data) => {
                            if entry.subscriptions.contains("network") {
                                entry.events.push(json!({"type":"network","data":data}));
                            }
                        }
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            finished = true;
                            break;
                        }
                    }
                }
                if finished {
                    network.active = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{item, player, wait};
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio_tungstenite::tungstenite::protocol::Role;

    #[test]
    fn destination_rejects_private_or_credentialed_endpoints() {
        for bad in [
            "http://serve.example/test",
            "https://serve.example:8080/",
            "https://name@serve.example/",
            "https://serve.example/#frag",
            "https://127.0.0.1/",
            "https://[::1]/",
            "https://intranet/",
            "https://service.local/",
            "https://h.internal/",
            "https://h.localhost/",
            "https://host.lan/",
            "https://host.home/",
            "https://site.onion/",
        ] {
            assert!(destination(bad, false).is_err(), "{bad}");
        }
        assert!(destination("https://serve.example/text", false).is_ok());
        assert!(destination("wss://serve.example/socket", true).is_ok());
        assert!(destination("https://serve.example/socket", true).is_err());
        for ip in [
            "0.0.0.0",
            "127.0.0.1",
            "192.168.1.5",
            "10.1.2.3",
            "172.16.1.2",
            "100.78.1.2",
            "169.254.169.254",
            "198.18.1.2",
            "203.0.113.1",
            "224.0.0.1",
            "::",
            "::1",
            "::ffff:127.0.0.1",
            "fc00::1",
            "fe80::1",
            "2001:db8::1",
            "2002::1",
        ] {
            assert!(!public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[tokio::test]
    async fn proposals_are_per_gesture_short_lived_and_revoked_on_disable() {
        let script = r#"globalThis.__mbxActivate = c => {
          const url='https://serve.example/text';
          c.publish({blocked:!c.network.get(url)});
          c.player.action('read','读取',()=>c.network.get(url));
        }"#;
        let dir = tempfile::tempdir().unwrap();
        let id = "dev.test.proposal";
        let extension = item(id, "r1");
        let mut c = Controllers::default();
        c.sync(
            dir.path(),
            std::slice::from_ref(&extension),
            || {},
            |_| Ok(script.into()),
        );
        c.update(Instant::now(), &player());
        assert!(wait(&mut c).is_empty());
        assert_eq!(c.state(id)["blocked"], true);
        c.invoke(&json!({"id":id,"revision":"r1","action":"read"}), &player())
            .unwrap();
        let mut request = wait(&mut c).pop().unwrap();
        assert!(request.gesture);
        request.gesture = false;
        assert!(c.propose(&request).is_err());
        request.gesture = true;
        let (origin, target) = c.propose(&request).unwrap();
        assert_eq!(origin, "https://serve.example");
        let mut stale = target.clone();
        stale["approveNetwork"] = json!(0);
        let handle = Handle::current();
        assert!(c.approve_network(&stale, &handle, || {}).is_err());
        assert!(c.entries[id].network.active.is_none());
        c.entries
            .get_mut(id)
            .unwrap()
            .network
            .pending
            .as_mut()
            .unwrap()
            .created -= MAX_AGE;
        assert!(c.approve_network(&target, &handle, || {}).is_err());
        c.poll_network();
        assert!(c.entries[id].network.pending.is_none());
        let (_, revoked) = c.propose(&request).unwrap();
        c.sync(dir.path(), &[], || {}, |_| unreachable!());
        assert!(c.approve_network(&revoked, &handle, || {}).is_err());
        assert!(!request.current());
    }

    // Only the transport helper is exercised with a loopback fixture. The
    // production proposal and DNS stages above always reject loopback.
    async fn local_response(status: &str, body: &[u8]) -> Result<Value> {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let addr = listener.local_addr()?;
        let mut reply = format!(
            "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
            body.len()
        )
        .into_bytes();
        reply.extend_from_slice(body);
        let server = tokio::spawn(async move {
            let (mut conn, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                assert!(request.len() < 4096);
                request.push(conn.read_u8().await.unwrap());
            }
            conn.write_all(&reply).await.unwrap();
            String::from_utf8(request).unwrap().to_ascii_lowercase()
        });
        let url = Url::parse(&format!("http://{addr}/fixture"))?;
        let result = get_text(client().build()?, url).await;
        let headers = timeout(Duration::from_secs(2), server).await??;
        assert!(headers.starts_with("get /fixture http/1.1\r\n"));
        for name in ["cookie:", "authorization:", "referer:", "x-api-key:"] {
            assert!(!headers.contains(name));
        }
        result
    }

    #[tokio::test]
    async fn http_reads_bounded_utf8_without_auth_and_does_not_redirect() {
        assert_eq!(
            local_response("200 OK", "测试文本".as_bytes())
                .await
                .unwrap(),
            json!({"type":"http","status":200,"text":"测试文本"})
        );
        assert!(
            local_response("302 Found\r\nLocation: /redirect", b"")
                .await
                .unwrap_err()
                .to_string()
                .contains("重定向")
        );
        assert!(local_response("200 OK", &[0xff]).await.is_err());
        assert!(
            local_response("200 OK", &vec![b'a'; MAX_TEXT + 1])
                .await
                .unwrap_err()
                .to_string()
                .contains("过大")
        );
    }

    #[tokio::test]
    async fn websocket_events_reach_the_enabled_script_and_stop_on_disable() {
        let dir = tempfile::tempdir().unwrap();
        let id = "dev.test.text";
        let mut c = Controllers::default();
        let script = r#"globalThis.__mbxActivate = c => {
            c.on('network',event=>{
                c.publish({type:event.type});
                if (event.type==='message') c.network.send('已收到 '+event.text);
            });
        }"#;
        c.sync(dir.path(), &[item(id, "r1")], || {}, |_| Ok(script.into()));
        c.update(Instant::now(), &player());
        wait(&mut c);
        let (stream, peer) = tokio::io::duplex(16 * 1024);
        let client = WebSocketStream::from_raw_socket(stream, Role::Client, None).await;
        let mut server = WebSocketStream::from_raw_socket(peer, Role::Server, None).await;
        let (outgoing, input) = channel::channel(8);
        let (tx, rx) = mpsc::sync_channel(8);
        let events = Events {
            tx,
            wake: Box::new(|| {}),
        };
        let task = tokio::spawn(async move {
            let _ = pump(client, input, &events).await;
        });
        let abort = task.abort_handle();
        c.entries.get_mut(id).unwrap().network.active = Some(Connection {
            task,
            input: Some(outgoing),
            rx,
        });
        server.send(Message::Text("练习".into())).await.unwrap();
        timeout(Duration::from_secs(3), async {
            let send = loop {
                tokio::task::yield_now().await;
                c.poll_network();
                if c.due(Instant::now()) {
                    c.update(Instant::now(), &player());
                    if let Some(req) = wait(&mut c).pop() {
                        break req;
                    }
                }
            };
            assert_eq!(c.state(id)["type"], "message");
            assert_eq!(c.socket_command(&send), "accepted");
            assert_eq!(
                server.next().await.unwrap().unwrap(),
                Message::Text("已收到 练习".into())
            );
            c.sync(dir.path(), &[], || {}, |_| unreachable!());
            while !abort.is_finished() {
                tokio::task::yield_now().await;
            }
            assert!(!send.current());
            assert_eq!(c.socket_command(&send), "stale");
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn websocket_uses_text_frames_and_shuts_down_on_disconnect() {
        timeout(Duration::from_secs(3), async {
            let (stream, peer) = tokio::io::duplex(16 * 1024);
            let client = WebSocketStream::from_raw_socket(stream, Role::Client, None).await;
            let mut server = WebSocketStream::from_raw_socket(peer, Role::Server, None).await;
            let (outgoing, input) = channel::channel(8);
            let (tx, rx) = mpsc::sync_channel(8);
            let events = Events {
                tx,
                wake: Box::new(|| {}),
            };
            let task = tokio::spawn(async move { pump(client, input, &events).await });
            outgoing.send("本地消息".into()).await.unwrap();
            assert_eq!(
                server.next().await.unwrap().unwrap(),
                Message::Text("本地消息".into())
            );
            server.send(Message::Text("回包".into())).await.unwrap();
            server.close(None).await.unwrap();
            task.await.unwrap().unwrap();
            assert_eq!(
                rx.try_iter().collect::<Vec<_>>(),
                vec![
                    json!({"type":"open"}),
                    json!({"type":"message","text":"回包"})
                ]
            );
            assert!(outgoing.send("已离线".into()).await.is_err());
        })
        .await
        .unwrap();
    }
}
