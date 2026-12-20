//! A small client for the Incus REST API: just the calls the platform needs.
//!
//! It reuses the incus CLI's login: the remote's addresses, the client
//! certificate and the server certificate pinned in `servercerts/`, all from
//! the incus config folder. No websockets: commands run with `record-output`
//! and their output is read back from the instance's log files. Following
//! logs live and interactive shells hand off to the `incus` CLI.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use reqwest::Method;
use reqwest::blocking::{Body, Client as Http, RequestBuilder};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use serde::Deserialize;
use serde_json::{Value, json};

/// The incus client's config folder: `$INCUS_CONF`, else the OS config
/// folder (`~/Library/Application Support/incus` on macOS,
/// `~/.config/incus` on Linux), like the incus CLI.
pub fn config_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("INCUS_CONF") {
        return Ok(dir.into());
    }
    Ok(dirs::config_dir().context("no config folder on this system")?.join("incus"))
}

#[derive(Deserialize)]
struct ConfigFile {
    #[serde(default)]
    remotes: BTreeMap<String, RemoteEntry>,
}

#[derive(Deserialize)]
struct RemoteEntry {
    addr: String,
    #[serde(default)]
    auth_type: Option<String>,
    #[serde(default)]
    last_working_address: Option<String>,
}

pub struct Client {
    http: Http,
    /// Addresses to try, the last one that worked first (a cluster remote
    /// lists every member).
    addrs: Vec<String>,
    project: String,
}

#[derive(Deserialize)]
struct Response {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    error: String,
    #[serde(default)]
    error_code: u16,
    #[serde(default)]
    operation: String,
    #[serde(default)]
    metadata: Value,
}

/// An error from the Incus API, with its HTTP status.
#[derive(Debug)]
pub struct ApiError {
    pub code: u16,
    pub message: String,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ApiError {}

pub fn is_not_found(err: &anyhow::Error) -> bool {
    err.downcast_ref::<ApiError>().is_some_and(|e| e.code == 404)
}

/// The result of a command run in an instance.
pub struct Output {
    pub code: i64,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Client {
    pub fn connect(remote: &str, project: &str) -> Result<Client> {
        let dir = config_dir()?;
        let config: ConfigFile = serde_saphyr::from_str(
            &std::fs::read_to_string(dir.join("config.yml"))
                .with_context(|| format!("can't read {}", dir.join("config.yml").display()))?,
        )
        .context("can't parse the incus config")?;
        let entry = config
            .remotes
            .get(remote)
            .ok_or_else(|| anyhow!("no incus remote called {remote}"))?;
        if entry.auth_type.as_deref().unwrap_or("tls") != "tls" {
            bail!("the incus remote {remote} doesn't use a TLS client certificate");
        }
        let mut addrs: Vec<String> = entry.addr.split(',').map(|a| a.trim().to_string()).collect();
        if let Some(last) = &entry.last_working_address
            && let Some(i) = addrs.iter().position(|a| a == last)
        {
            let last = addrs.remove(i);
            addrs.insert(0, last);
        }
        if addrs.iter().any(|a| !a.starts_with("https://")) {
            bail!("the incus remote {remote} isn't reached over HTTPS");
        }

        let server_cert = CertificateDer::from_pem_file(dir.join("servercerts").join(format!("{remote}.crt")))
            .with_context(|| format!("no pinned server certificate for {remote} in {}", dir.join("servercerts").display()))?;
        let client_certs: Vec<CertificateDer> = CertificateDer::pem_file_iter(dir.join("client.crt"))
            .context("can't read the incus client certificate")?
            .collect::<Result<_, _>>()
            .context("can't parse the incus client certificate")?;
        let client_key =
            PrivateKeyDer::from_pem_file(dir.join("client.key")).context("can't read the incus client key")?;

        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let tls = rustls::ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Pinned { cert: server_cert, provider }))
            .with_client_auth_cert(client_certs, client_key)
            .context("the incus client certificate and key don't match")?;
        let http = Http::builder()
            .tls_backend_preconfigured(tls)
            .connect_timeout(Duration::from_secs(5))
            .timeout(None)
            .user_agent(concat!("vibe-at-home/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Client { http, addrs, project: project.to_string() })
    }

    /// Send a request to the first address that answers.
    fn send(&self, build: impl Fn(&str) -> RequestBuilder) -> Result<reqwest::blocking::Response> {
        let mut last = None;
        for addr in &self.addrs {
            match build(addr).send() {
                Ok(resp) => return Ok(resp),
                Err(e) if e.is_connect() => last = Some(e),
                Err(e) => return Err(e.into()),
            }
        }
        Err(anyhow!("can't reach the homelab ({}): {}", self.addrs.join(", "), last.map(|e| e.to_string()).unwrap_or_default()))
    }

    fn url(&self, addr: &str, path: &str) -> String {
        let sep = if path.contains('?') { '&' } else { '?' };
        format!("{addr}{path}{sep}project={}", self.project)
    }

    fn parse(resp: reqwest::blocking::Response) -> Result<Response> {
        let status = resp.status();
        let body: Response = resp.json().with_context(|| format!("unexpected answer from Incus (HTTP {status})"))?;
        if body.kind == "error" {
            return Err(ApiError { code: body.error_code, message: body.error }.into());
        }
        Ok(body)
    }

    /// A synchronous call: returns the metadata.
    pub fn call(&self, method: Method, path: &str, body: Option<Value>) -> Result<Value> {
        let resp = self.send(|addr| {
            let req = self.http.request(method.clone(), self.url(addr, path));
            match &body {
                Some(b) => req.json(b),
                None => req,
            }
        })?;
        let resp = Self::parse(resp)?;
        if resp.kind == "async" {
            return self.wait(&resp.operation);
        }
        Ok(resp.metadata)
    }

    pub fn get(&self, path: &str) -> Result<Value> {
        self.call(Method::GET, path, None)
    }

    /// Wait for an operation to end; its metadata on success.
    pub fn wait(&self, operation: &str) -> Result<Value> {
        loop {
            let op = self.wait_for(operation, 30)?;
            match op["status"].as_str() {
                Some("Success") => return Ok(op["metadata"].clone()),
                Some("Failure") | Some("Cancelled") => bail!("{}", op["err"].as_str().unwrap_or("the operation failed")),
                _ => continue,
            }
        }
    }

    /// Wait at most `seconds` for an operation; returns it, finished or not.
    fn wait_for(&self, operation: &str, seconds: u32) -> Result<Value> {
        let path = format!("{operation}/wait?timeout={seconds}");
        Ok(Self::parse(self.send(|addr| self.http.get(self.url(addr, &path)))?)?.metadata)
    }

    pub fn instance(&self, name: &str) -> Result<Value> {
        self.get(&format!("/1.0/instances/{name}"))
    }

    pub fn instance_exists(&self, name: &str) -> Result<bool> {
        match self.instance(name) {
            Ok(_) => Ok(true),
            Err(e) if is_not_found(&e) => Ok(false),
            Err(e) => Err(e),
        }
    }

    pub fn set_state(&self, name: &str, action: &str, force: bool) -> Result<()> {
        self.call(
            Method::PUT,
            &format!("/1.0/instances/{name}/state"),
            Some(json!({ "action": action, "force": force, "timeout": 60 })),
        )?;
        Ok(())
    }

    /// Write a file in an instance, owned by root unless said otherwise.
    pub fn push_file(&self, name: &str, path: &str, mode: u32, content: Vec<u8>) -> Result<()> {
        let url_path = format!("/1.0/instances/{name}/files?path={path}");
        let resp = self.send(|addr| {
            self.http
                .post(self.url(addr, &url_path))
                .header("X-Incus-uid", "0")
                .header("X-Incus-gid", "0")
                .header("X-Incus-mode", format!("{mode:04o}"))
                .header("X-Incus-type", "file")
                .header("X-Incus-write", "overwrite")
                .header("Content-Type", "application/octet-stream")
                .body(Body::from(content.clone()))
        })?;
        Self::parse(resp)?;
        Ok(())
    }

    /// Run a command in an instance and collect its output.
    pub fn exec(&self, name: &str, command: &[&str]) -> Result<Output> {
        self.exec_with(name, command, |_, _| {})
    }

    /// Run a command; `progress` gets new output (stream 1 or 2) while it runs.
    pub fn exec_with(&self, name: &str, command: &[&str], mut progress: impl FnMut(u8, &[u8])) -> Result<Output> {
        let resp = Self::parse(self.send(|addr| {
            self.http.post(self.url(addr, &format!("/1.0/instances/{name}/exec"))).json(&json!({
                "command": command,
                "environment": { "HOME": "/root", "LANG": "C.UTF-8", "PATH": "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin" },
                "interactive": false,
                "wait-for-websocket": false,
                "record-output": true,
            }))
        })?)?;
        let operation = resp.operation;
        // The log files are only named once the operation is done, so the
        // output while it runs comes from the files under their known names.
        let mut seen = [0usize; 2];
        let mut buf: [Vec<u8>; 2] = [Vec::new(), Vec::new()];
        let op = loop {
            let op = self.wait_for(&operation, 1)?;
            let done = !matches!(op["status"].as_str(), Some("Running") | Some("Pending"));
            if let Some(output) = op["metadata"]["output"].as_object() {
                for (i, stream) in ["1", "2"].iter().enumerate() {
                    if let Some(path) = output.get(*stream).and_then(|p| p.as_str()) {
                        let data = self.read_raw(path).unwrap_or_default();
                        if data.len() > seen[i] {
                            progress(i as u8 + 1, &data[seen[i]..]);
                            seen[i] = data.len();
                        }
                        buf[i] = data;
                    }
                }
            }
            if done {
                break op;
            }
        };
        if op["status"].as_str() != Some("Success") {
            bail!("{}", op["err"].as_str().unwrap_or("running the command failed"));
        }
        // Leave no output files behind in the instance's logs.
        if let Some(output) = op["metadata"]["output"].as_object() {
            for path in output.values().filter_map(|p| p.as_str()) {
                let _ = self.call(Method::DELETE, path, None);
            }
        }
        let [stdout, stderr] = buf;
        Ok(Output { code: op["metadata"]["return"].as_i64().unwrap_or(-1), stdout, stderr })
    }

    /// Read a file from an instance.
    pub fn get_file(&self, name: &str, path: &str) -> Result<Vec<u8>> {
        self.read_raw(&format!("/1.0/instances/{name}/files?path={path}"))
    }

    /// GET a raw file (an exec log, a file in an instance); not JSON.
    fn read_raw(&self, path: &str) -> Result<Vec<u8>> {
        let resp = self.send(|addr| self.http.get(self.url(addr, path)))?;
        if !resp.status().is_success() {
            bail!("HTTP {}", resp.status());
        }
        Ok(resp.bytes()?.to_vec())
    }
}

/// Trust exactly the server certificate the incus CLI pinned, nothing else
/// (Incus servers use self-signed certificates).
#[derive(Debug)]
struct Pinned {
    cert: CertificateDer<'static>,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer,
        _intermediates: &[CertificateDer],
        _server_name: &ServerName,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if end_entity.as_ref() == self.cert.as_ref() {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("the server's certificate isn't the one pinned in incus's servercerts/".into()))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}
