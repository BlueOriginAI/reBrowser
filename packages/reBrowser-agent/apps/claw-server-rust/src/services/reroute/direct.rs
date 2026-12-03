use super::*;
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    net::{TcpListener, TcpStream},
    process::Command,
    sync::Semaphore,
};
use tokio_tungstenite::{
    WebSocketStream, accept_hdr_async,
    tungstenite::handshake::server::{Request, Response},
};

const MAX_ATTACHMENTS: usize = 32;
const MAX_BYTES: usize = 128 * 1024 * 1024;
type Outcome<T> = Result<T, String>;
fn message(e: impl std::fmt::Display) -> String {
    e.to_string()
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    sha256: String,
}
#[derive(Deserialize)]
struct Manifest {
    version: String,
    assets: HashMap<String, Asset>,
}
async fn executable(http: &reqwest::Client) -> Outcome<PathBuf> {
    if let Some(exe) = env::var_os("REMOCODE_CONNECT_PATH") {
        let path = PathBuf::from(exe);
        if !path.is_absolute() {
            return Err("Expected an absolute helper path".into());
        }
        return Ok(path);
    }
    let manifest: Manifest =
        serde_json::from_str(include_str!("connect-assets.json")).map_err(message)?;
    let os = match env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        s => s,
    };
    let arch = match env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        s => s,
    };
    let asset = manifest
        .assets
        .get(&format!("{os}-{arch}"))
        .ok_or("Unsupported host platform")?;
    let home = env::var_os("REMOCODE_CONNECT_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join(".remocode-connect")))
        .ok_or("Missing home directory")?;
    let dir = home.join("tools").join(&manifest.version);
    let path = dir.join(&asset.name);
    let valid = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes)) == asset.sha256;
    if let Ok(bytes) = tokio::fs::read(&path).await
        && valid(&bytes)
    {
        return Ok(path);
    }
    let mut resp = http
        .get(format!(
            "https://connect-assets.remocode.cc/{}/{}",
            manifest.version, asset.name
        ))
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(message)?
        .error_for_status()
        .map_err(message)?;
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(message)? {
        if bytes.len() + chunk.len() > 16 * 1024 * 1024 {
            return Err("Oversized host component".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    if !valid(&bytes) {
        return Err("Host component checksum mismatch".into());
    }
    tokio::fs::create_dir_all(&dir).await.map_err(message)?;
    let temp = dir.join(format!(".{}.install", Uuid::new_v4()));
    let installed = async {
        tokio::fs::write(&temp, &bytes).await.map_err(message)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            tokio::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o700))
                .await
                .map_err(message)?;
        }
        if let Err(err) = tokio::fs::rename(&temp, &path).await
            && !tokio::fs::read(&path).await.is_ok_and(|b| valid(&b))
        {
            return Err(message(err));
        }
        Ok(path)
    }
    .await;
    let _ = tokio::fs::remove_file(&temp).await;
    installed
}

pub(super) struct Host {
    pub identity: String,
    pub stop: CancellationToken,
    pub task: tokio::task::JoinHandle<()>,
}
impl RerouteService {
    async fn control(&self, op: &str, data: Value) -> Outcome<Value> {
        let bridge = self.account_bridge.read_snapshot().await;
        if !bridge.signed_in {
            return Err("Account signed out".into());
        }
        let (_, ticket) = self
            .resolve_relay_ticket(&bridge)
            .await
            .ok_or("Missing presence ticket")?;
        let base = env::var("REBROWSER_CONNECT_CONTROL_URL")
            .unwrap_or_else(|_| "https://control.rebrowser.remocode.cc/v1/shared".into());
        let response = self
            .http
            .post(format!("{}/{op}", base.trim_end_matches('/')))
            .bearer_auth(ticket)
            .json(&data)
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|_| "Host control unavailable")?;
        if !response.status().is_success() {
            return Err(format!("Host control {op} HTTP {}", response.status()));
        }
        response.json().await.map_err(message)
    }
    pub(super) async fn sync_direct_host(
        self: &Arc<Self>,
        bridge: &AccountBridgeSnapshot,
        shutdown: CancellationToken,
    ) {
        let mut current = self.shared_host.lock().await;
        let enabled = bridge.is_pro()
            && self.relay_connected.load(Ordering::SeqCst)
            && self.allow_incoming_reroute().await;
        let identity = format!("{}:{}", bridge.email, bridge.installation_id);
        if current
            .as_ref()
            .is_some_and(|h| enabled && h.identity == identity && !h.task.is_finished())
        {
            return;
        }
        if let Some(h) = current.take() {
            h.stop.cancel();
            let _ = h.task.await;
        }
        if !enabled {
            return;
        }
        let service = self.clone();
        let stop = shutdown.child_token();
        let life = stop.clone();
        let iid = bridge.installation_id.clone();
        let task = tokio::spawn(async move {
            if let Err(e) = service.run_direct_host(&iid, life).await {
                warn!(reason=%e,"shared browser host stopped");
            }
        });
        *current = Some(Host {
            identity,
            stop,
            task,
        });
    }
    async fn run_direct_host(self: &Arc<Self>, iid: &str, stop: CancellationToken) -> Outcome<()> {
        let exe = executable(&self.http).await?;
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.map_err(message)?;
        let port = listener.local_addr().map_err(message)?.port();
        let account = self.control("identity", json!({})).await?;
        let account = account["account"].as_str().ok_or("Missing account")?;
        let proof = Command::new(&exe)
            .args(["claim-v2", account, "rebrowser", iid, &port.to_string()])
            .kill_on_drop(true)
            .output()
            .await
            .map_err(message)?;
        if !proof.status.success() {
            return Err("Unable to sign host claim".into());
        }
        let claim: Value = serde_json::from_slice(&proof.stdout).map_err(message)?;
        let route = self
            .control("attach", json!({"port":port,"claim":claim}))
            .await?;
        let run = async {
            let mut worker = Command::new(exe)
                .args(["attach-v2", "managed", "auto"])
                .env(
                    "REMOCODE_CONNECT_GRANT",
                    route["grant"].as_str().ok_or("Missing grant")?,
                )
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .kill_on_drop(true)
                .spawn()
                .map_err(message)?;
            let mut lines =
                BufReader::new(worker.stdout.take().ok_or("Missing connector output")?).lines();
            let ready = tokio::time::timeout(Duration::from_secs(190), lines.next_line())
                .await
                .map_err(message)?
                .map_err(message)?;
            if ready.as_deref().and_then(|s| s.parse::<u32>().ok()) != worker.id() {
                return Err("Invalid connector acknowledgment".into());
            }
            let limit = Arc::new(Semaphore::new(16));
            let sessions = stop.child_token();
            let _guard = sessions.clone().drop_guard();
            loop {
                tokio::select! {
                 ()=stop.cancelled()=>return Ok(()),
                 _=worker.wait()=>return Err("Connector exited".into()),
                 socket=listener.accept()=>{let(socket,_)=socket.map_err(message)?;
                   let Ok(permit)=limit.clone().try_acquire_owned() else {continue};
                   let svc=self.clone();let life=sessions.child_token();
                   tokio::spawn(async move{let _permit=permit;tokio::select!{()=life.cancelled()=>{},_=tokio::time::timeout(Duration::from_secs(75),svc.serve_direct(socket,life.child_token()))=>{}}});
                 }
                }
            }
        };
        let result = tokio::select! {()=stop.cancelled()=>Ok(()),r=run=>r};
        let _ = self
            .control(
                "release",
                json!({"group":route["group"],"lease":route["lease"]}),
            )
            .await;
        result
    }
    async fn serve_direct(&self, socket: TcpStream, life: CancellationToken) -> Outcome<()> {
        let mut ws = accept_hdr_async(socket, |req: &Request, resp: Response| {
            if req.uri().path() == "/v1/mcp" && req.uri().query().is_none() {
                Ok(resp)
            } else {
                Err(Response::builder().status(404).body(None).unwrap())
            }
        })
        .await
        .map_err(message)?;
        let read = ws
            .next()
            .await
            .ok_or("connection closed")?
            .map_err(message)?;
        let Message::Text(text) = read else {
            return Err("Expected request".into());
        };
        if text.len() > 1024 * 1024 {
            return Err("Oversized request".into());
        }
        let raw: Value = serde_json::from_str(text.as_str()).map_err(message)?;
        let verified = self.control("redeem", json!({"pass":raw["pass"]})).await?;
        if !self.allow_incoming_reroute().await {
            return Err("Incoming MCP disabled".into());
        }
        let frame: RelayControlFrame =
            serde_json::from_value(raw["request"].clone()).map_err(message)?;
        if frame.frame_type != "mcp_request" {
            return Err("Invalid request".into());
        }
        let id = Uuid::new_v4().to_string();
        let req = IncomingToolRequest {
            req_id: id,
            src_iid: verified["source"].as_str().ok_or("Missing caller")?.into(),
            tool_name: frame.tool_name.ok_or("Missing tool")?,
            arguments: frame.arguments.unwrap_or(Value::Null),
            client_name: frame.client_name.unwrap_or_default(),
            session_id: frame.session_id.unwrap_or_default(),
        };
        let executor = self
            .tool_executor
            .read()
            .ok()
            .and_then(|f| f.clone())
            .ok_or("Missing tool executor")?;
        let _guard = life.clone().drop_guard();
        let outcome =
            tokio::select! {value=executor(req,life.clone())=>value,_=ws.next()=>return Ok(())};
        match outcome {
            Err(e) => ws
                .send(Message::text(json!({"error":e}).to_string()))
                .await
                .map_err(message)?,
            Ok(output) => {
                let mut descriptors = Vec::new();
                let mut size = 0usize;
                if output.attachment_paths.len() > MAX_ATTACHMENTS {
                    return Err("Too many attachments".into());
                }
                for path in output.attachment_paths {
                    let bytes = tokio::fs::read(&path).await.map_err(message)?;
                    size += bytes.len();
                    if size > MAX_BYTES {
                        return Err("Attachments too large".into());
                    }
                    let transfer = Uuid::new_v4();
                    for chunk in bytes.chunks(256 * 1024) {
                        let mut bin = Vec::from(*transfer.as_bytes());
                        bin.extend_from_slice(chunk);
                        ws.send(Message::Binary(bin.into()))
                            .await
                            .map_err(message)?;
                    }
                    descriptors.push(AttachmentDescriptor {
                        attachment_id: transfer.to_string(),
                        original_path: path.to_string_lossy().into_owned(),
                        filename: path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("output.bin")
                            .into(),
                        size: bytes.len() as i64,
                        mime_type: guess_mime(&path),
                    });
                }
                ws.send(Message::text(json!({"result":output.result_json,"isError":output.is_error,"attachments":descriptors}).to_string())).await.map_err(message)?;
            }
        }
        Ok(())
    }
    pub(super) async fn call_direct(&self, dst: &str, frame: RelayControlFrame) -> Outcome<Value> {
        let grant = self.control("session", json!({"target":dst})).await?;
        let url = grant["url"].as_str().ok_or("Missing host URL")?;
        if !url.starts_with("wss://") {
            return Err("A secure host URL is required".into());
        }
        let (mut ws, _) = connect_async(url)
            .await
            .map_err(|_| "Browser host unavailable")?;
        ws.send(Message::text(
            json!({"pass":grant["pass"],"request":frame}).to_string(),
        ))
        .await
        .map_err(message)?;
        self.read_direct(&mut ws).await
    }
    async fn read_direct<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
        &self,
        ws: &mut WebSocketStream<S>,
    ) -> Outcome<Value> {
        let mut chunks = HashMap::<Uuid, Vec<u8>>::new();
        let mut size = 0;
        while let Some(msg) = ws.next().await {
            match msg.map_err(message)? {
                Message::Binary(b) => {
                    if b.len() < 16 {
                        return Err("Invalid attachment frame".into());
                    }
                    let id = Uuid::from_slice(&b[..16]).map_err(message)?;
                    size += b.len() - 16;
                    if size > MAX_BYTES
                        || (!chunks.contains_key(&id) && chunks.len() >= MAX_ATTACHMENTS)
                    {
                        return Err("Attachment limit exceeded".into());
                    }
                    chunks.entry(id).or_default().extend_from_slice(&b[16..]);
                }
                Message::Text(s) => {
                    let obj: Value = serde_json::from_str(&s).map_err(message)?;
                    if let Some(err) = obj["error"].as_str() {
                        return Err(err.into());
                    }
                    let files: Vec<AttachmentDescriptor> =
                        serde_json::from_value(obj["attachments"].clone()).map_err(message)?;
                    if files.len() > MAX_ATTACHMENTS {
                        return Err("Too many attachments".into());
                    }
                    let mut value = obj["result"].clone();
                    self.materialize_direct_attachments(
                        &Uuid::new_v4().to_string(),
                        &files,
                        &mut chunks,
                        &mut value,
                    )
                    .await
                    .map_err(message)?;
                    if obj["isError"] == true {
                        return Err(value.to_string());
                    }
                    return Ok(value);
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
        Err("Browser host closed the connection".into())
    }
}
