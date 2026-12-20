//! # server
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::{
    api::{Request, Response},
    config::ServerConfig,
    login_throttle::LoginThrottle,
    session_management::SessionManagement,
    tls,
    user_management::{AuthenticationStatus, UserManagement},
};
use log::{error, info, warn};
use rustls::{ServerConnection, StreamOwned};
use std::{
    collections::HashMap,
    io::{self, Read, Write},
    net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use tungstenite::{Message, WebSocket, protocol::WebSocketConfig};

/// Time a client has from connecting (TLS and WebSocket handshakes
/// included) until it is logged in; after that the connection is closed.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(10);
/// Largest message the server takes: logins and the worker's `Hello` are
/// small (the worker takes no more either), everything after `Hello` is
/// copied to the worker without being read as messages.
const MESSAGE_LIMIT: usize = 64 * 1024;
/// Connections being told "busy" at once; beyond, they're just closed.
const MAX_REFUSING: usize = 16;

enum State {
    WaitingForLogin,
    WaitingForCommands,
}

pub type SessionId = u64;

/// What the server knows about one open WebSocket connection.
pub struct SessionInfo {
    pub _peer: SocketAddr,
    pub _connected_at: SystemTime,
    /// ID of the logged-in user ([`crate::user_management::User::user_id`]),
    /// set once the client logged in.
    pub user_id: Option<String>,
}

/// All open connections, shared between the connection threads.
pub type Sessions = Arc<Mutex<HashMap<SessionId, SessionInfo>>>;

/// A client's socket, until it is logged in with a deadline: every read
/// and write waits at most until then, so a client sending (or receiving)
/// one byte at a time can't hold its connection open either.
struct DeadlineStream {
    tcp: TcpStream,
    deadline: Option<Instant>,
}

impl DeadlineStream {
    fn new(tcp: TcpStream, deadline: Option<Instant>) -> Self {
        Self { tcp, deadline }
    }

    /// Time left until the deadline; an error once it has passed.
    fn time_left(&self) -> io::Result<Option<Duration>> {
        let Some(deadline) = self.deadline else {
            return Ok(None);
        };
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "not logged in in time",
            ));
        }
        Ok(Some(left))
    }

    fn set_deadline(&mut self, deadline: Option<Instant>) -> io::Result<()> {
        self.deadline = deadline;
        if deadline.is_none() {
            self.tcp.set_read_timeout(None)?;
            self.tcp.set_write_timeout(None)?;
        }
        Ok(())
    }
}

impl Read for DeadlineStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(left) = self.time_left()? {
            self.tcp.set_read_timeout(Some(left))?;
        }
        self.tcp.read(buf)
    }
}

impl Write for DeadlineStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Some(left) = self.time_left()? {
            self.tcp.set_write_timeout(Some(left))?;
        }
        self.tcp.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.tcp.flush()
    }
}

/// A client's connection: TLS-encrypted (`wss://`) or plain (`ws://`).
enum ClientStream {
    Plain(DeadlineStream),
    Tls(Box<StreamOwned<ServerConnection, DeadlineStream>>),
}

impl ClientStream {
    /// `tcp`, encrypted with `tls` if given, with `deadline` for every read
    /// and write.
    fn new(
        tcp: TcpStream,
        tls: Option<&Arc<rustls::ServerConfig>>,
        deadline: Instant,
    ) -> Result<Self, rustls::Error> {
        let stream = DeadlineStream::new(tcp, Some(deadline));
        Ok(match tls {
            None => Self::Plain(stream),
            Some(config) => Self::Tls(Box::new(StreamOwned::new(
                ServerConnection::new(Arc::clone(config))?,
                stream,
            ))),
        })
    }

    fn set_deadline(&mut self, deadline: Option<Instant>) -> io::Result<()> {
        match self {
            Self::Plain(stream) => stream.set_deadline(deadline),
            Self::Tls(stream) => stream.sock.set_deadline(deadline),
        }
    }
}

impl Read for ClientStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.read(buf),
            Self::Tls(stream) => stream.read(buf),
        }
    }
}

impl Write for ClientStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.write(buf),
            Self::Tls(stream) => stream.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Plain(stream) => stream.flush(),
            Self::Tls(stream) => stream.flush(),
        }
    }
}

struct Server {
    /// `None`: clients connect without encryption (`tls.enabled = false`).
    tls: Option<Arc<rustls::ServerConfig>>,
    /// `limits.max_connections`: logged-in connections.
    max_connections: Option<usize>,
    /// `limits.max_pending_logins`: connections not logged in (yet).
    max_pending_logins: usize,
    /// Failed logins per client address.
    throttle: Arc<LoginThrottle>,
    /// Connections being told "busy" right now.
    refusing: Arc<AtomicUsize>,
    user_management: Arc<dyn UserManagement>,
    session_management: Arc<SessionManagement>,
    sessions: Sessions,
    next_session_id: AtomicU64,
}

/// One per client: owned by the connection's thread.
struct Connection {
    session_id: SessionId,
    /// The client's address, for the login throttle.
    peer: IpAddr,
    /// When the client has to be logged in by; `None` once it is.
    login_deadline: Option<Instant>,
    /// `limits.max_connections`, checked again at login.
    max_connections: Option<usize>,
    throttle: Arc<LoginThrottle>,
    sessions: Sessions,
    user_management: Arc<dyn UserManagement>,
    session_management: Arc<SessionManagement>,
    state: State,
    /// ID of the logged-in user.
    user_id: Option<String>,
    /// Session this connection logged into.
    session_token: Option<String>,
    /// Port of the session's worker on 127.0.0.1.
    worker_port: Option<u16>,
}

/// `evanalyzer server`: listens on `config.listen`, logs users in through
/// the configured user source, keeps its state in `config.data_dir` and
/// starts workers logging at `config.log_level`.
pub fn serve(config: ServerConfig) -> std::io::Result<()> {
    info!("Data folder: {}", config.data_dir().display());
    let session_store = config.session_store();
    let tls = tls::load(&config.tls, &config.self_signed_dir())?;
    match &tls {
        Some(tls) => info!(
            "Clients connect with wss:// - certificate fingerprint {}",
            tls.fingerprint
        ),
        None if is_loopback(&config.listen) => {
            info!("TLS is off: clients connect with ws://")
        }
        None => warn!(
            "TLS is off and {} is reachable from the network: passwords and data \
             travel unencrypted. Set tls.enabled = true unless something else encrypts.",
            config.listen
        ),
    }
    let mut session_management = SessionManagement::new(session_store, config.log_level.clone())?;
    session_management.worker_idle_timeout_minutes = Some(config.workers.idle_timeout_minutes);
    session_management.worker_ai_devices = config.workers.ai_devices.clone();
    session_management.worker_gpu_slots = config.workers.gpu_slots;
    session_management.worker_max_threads = config.workers.max_threads;
    session_management.worker_max_ram_mb = config.workers.max_ram_mb;
    session_management.worker_max_job_minutes = config.workers.max_job_minutes;
    session_management.worker_scripts = config.workers.allow_scripts.then(|| {
        (
            config.workers.rscript.clone(),
            config.workers.python.clone(),
        )
    });
    session_management.max_workers = config.limits.max_workers;
    Server {
        tls: tls.map(|tls| tls.config),
        max_connections: config.limits.max_connections,
        max_pending_logins: config.limits.max_pending_logins,
        throttle: Arc::default(),
        refusing: Arc::default(),
        user_management: config.user_management()?,
        session_management: Arc::new(session_management),
        sessions: Arc::default(),
        next_session_id: AtomicU64::new(1),
    }
    .serve(&config.listen)
}

impl Server {
    /// Tells a client over the limits why it can't come in - in the
    /// WebSocket it expects, as the answer to its first command. Beyond
    /// [`MAX_REFUSING`] at once (a flood) the connection is just closed.
    fn refuse(&self, stream: TcpStream, reason: String) {
        if self.refusing.fetch_add(1, Ordering::Relaxed) >= MAX_REFUSING {
            self.refusing.fetch_sub(1, Ordering::Relaxed);
            return;
        }
        let refusing = Arc::clone(&self.refusing);
        let tls = self.tls.clone();
        thread::spawn(move || {
            // A client that never speaks holds the thread for no longer.
            let deadline = Instant::now() + LOGIN_TIMEOUT;
            if let Ok(stream) = ClientStream::new(stream, tls.as_ref(), deadline)
                && let Ok(mut socket) = accept(stream)
            {
                let json =
                    serde_json::to_string(&Response::error(reason)).expect("Response serializes");
                let _ = socket.read();
                let _ = socket.send(Message::text(json));
                let _ = socket.close(None);
                let _ = socket.flush();
            }
            refusing.fetch_sub(1, Ordering::Relaxed);
        });
    }

    pub fn serve(&self, listen: &str) -> std::io::Result<()> {
        let listener = TcpListener::bind(listen)?;
        let scheme = if self.tls.is_some() { "wss" } else { "ws" };
        let local = listener.local_addr()?;
        info!("Starting server on {scheme}://{local}");
        log_connect_addresses(scheme, local);
        for stream in listener.incoming().flatten() {
            let Ok(peer) = stream.peer_addr() else {
                continue;
            };
            let session_id = self.next_session_id.fetch_add(1, Ordering::Relaxed);
            let (logged_in, pending) = count_sessions(&self.sessions, None);
            if let Some(max) = self.max_connections.filter(|max| logged_in >= *max) {
                warn!("Session {session_id}: {peer} refused, {max} connections open already");
                self.refuse(
                    stream,
                    format!("The server is busy ({max} connections open) - try again later"),
                );
                continue;
            }
            if pending >= self.max_pending_logins {
                warn!(
                    "Session {session_id}: {peer} refused, {pending} connections are \
                     logging in already"
                );
                self.refuse(
                    stream,
                    "The server is busy (too many logins at once) - try again later".into(),
                );
                continue;
            }
            self.sessions.lock().unwrap().insert(
                session_id,
                SessionInfo {
                    _peer: peer,
                    _connected_at: SystemTime::now(),
                    user_id: None,
                },
            );
            info!(
                "Session {session_id}: {peer} connected ({})",
                if self.tls.is_some() {
                    "encrypted, TLS"
                } else {
                    "NOT encrypted"
                }
            );
            // Dropping `connection` removes the session again (see `Drop`).
            let login_deadline = Instant::now() + LOGIN_TIMEOUT;
            let mut connection = Connection {
                session_id,
                peer: peer.ip(),
                login_deadline: Some(login_deadline),
                max_connections: self.max_connections,
                throttle: Arc::clone(&self.throttle),
                sessions: Arc::clone(&self.sessions),
                user_management: Arc::clone(&self.user_management),
                session_management: Arc::clone(&self.session_management),
                state: State::WaitingForLogin,
                user_id: None,
                session_token: None,
                worker_port: None,
            };
            let stream = match ClientStream::new(stream, self.tls.as_ref(), login_deadline) {
                Ok(stream) => stream,
                Err(err) => {
                    warn!("Session {session_id}: cannot start TLS: {err}");
                    continue;
                }
            };
            thread::spawn(move || {
                // The TLS handshake runs inside the WebSocket handshake.
                let mut socket = match accept(stream) {
                    Ok(socket) => socket,
                    Err(err) => return warn!("Session {session_id}: handshake failed: {err}"),
                };
                // Greet the client right after it connected.
                if socket
                    .send(Message::text("Welcome to EVAnalyzer server."))
                    .is_err()
                {
                    return;
                }
                while let Some(message) = Self::listen_for_data(&mut socket) {
                    // Text messages are commands for this server; the first
                    // binary message (the remote protocol's `Hello`) hands
                    // the connection over to the user's worker.
                    let Message::Text(text) = message else {
                        match connection.worker_port {
                            Some(port) => {
                                let id = connection.session_id;
                                info!("Session {id}: forwarding to worker on port {port}");
                                if let Err(err) = forward_to_worker(socket, port, message) {
                                    warn!("Session {id}: forwarding to worker failed: {err}");
                                }
                                return;
                            }
                            None => {
                                let answer = Response::error("Log in first");
                                let json =
                                    serde_json::to_string(&answer).expect("Response serializes");
                                if socket.send(Message::text(json)).is_err() {
                                    break;
                                }
                                continue;
                            }
                        }
                    };
                    let command = text.trim().to_string();
                    // Never log the content: login messages carry passwords.
                    log::debug!(
                        "Session {}: received {} bytes",
                        connection.session_id,
                        command.len()
                    );
                    let answer = connection.state_machine(command);
                    let json = serde_json::to_string(&answer).expect("Response serializes");
                    if socket.send(Message::text(json)).is_err() {
                        break;
                    }
                    // Logged in: no deadline; logged out: a new one.
                    if socket
                        .get_mut()
                        .set_deadline(connection.login_deadline)
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
        Ok(())
    }

    /// Waits for the next text or binary message. `None` when the client
    /// disconnected.
    fn listen_for_data(socket: &mut WebSocket<ClientStream>) -> Option<Message> {
        loop {
            match socket.read().ok()? {
                message @ (Message::Text(_) | Message::Binary(_)) => return Some(message),
                Message::Close(_) => return None,
                _ => {} // ping/pong are handled by tungstenite
            }
        }
    }
}

impl Connection {
    /// Handles one command from the client and returns the answer to send.
    pub fn state_machine(&mut self, command: String) -> Response {
        let request = match serde_json::from_str::<Request>(&command) {
            Ok(request) => request,
            Err(err) => return Response::error(format!("Invalid request: {err}")),
        };
        match (&self.state, request) {
            (State::WaitingForLogin, Request::Login { .. } | Request::Resume { .. })
                if let Some(wait) = self.throttle.wait(self.peer, Instant::now()) =>
            {
                warn!(
                    "Session {}: login refused, too many failed tries from {}",
                    self.session_id, self.peer
                );
                Response::error(format!(
                    "Too many failed logins - try again in {} s",
                    wait.as_secs().max(1)
                ))
            }
            (State::WaitingForLogin, Request::Login { username, password }) => {
                match self.user_management.login(username.clone(), password) {
                    AuthenticationStatus::Authenticated(user) => {
                        self.throttle.succeeded(self.peer);
                        if let Some(busy) = self.over_connection_limit() {
                            return busy;
                        }
                        info!(
                            "Session {}: logged in as {} (id {})",
                            self.session_id, user.username, user.user_id
                        );
                        if let Some(info) = self.sessions.lock().unwrap().get_mut(&self.session_id)
                        {
                            info.user_id = Some(user.user_id.clone());
                        }
                        let session = match self.session_management.open_or_create_session(&user) {
                            Ok(session) => session,
                            Err(err) if err.kind() == io::ErrorKind::QuotaExceeded => {
                                return Response::error(err.to_string());
                            }
                            Err(err) => {
                                error!("Cannot start EVAnalyzer for {}: {err}", user.username);
                                return Response::error("Could not start EVAnalyzer for this user");
                            }
                        };
                        self.user_id = Some(user.user_id);
                        self.worker_port = Some(session.port);
                        self.session_token = Some(session.session_token.clone());
                        self.state = State::WaitingForCommands;
                        self.login_deadline = None;
                        Response {
                            session_token: Some(session.session_token),
                            ..Response::accepted("Logged in")
                        }
                    }
                    // Same answer for both, so clients can't probe which
                    // usernames exist.
                    AuthenticationStatus::PasswordWrong => {
                        self.throttle.failed(self.peer, Instant::now());
                        warn!(
                            "Session {}: failed login for {} from {}",
                            self.session_id,
                            loggable(&username),
                            self.peer
                        );
                        Response::error("Invalid username or password")
                    }
                }
            }
            (State::WaitingForLogin, Request::Resume { session_token }) => {
                match self.session_management.resume_session(&session_token) {
                    Some(session) => {
                        self.throttle.succeeded(self.peer);
                        if let Some(busy) = self.over_connection_limit() {
                            return busy;
                        }
                        info!(
                            "Session {}: resumed the session of user {}",
                            self.session_id, session.user_id
                        );
                        if let Some(info) = self.sessions.lock().unwrap().get_mut(&self.session_id)
                        {
                            info.user_id = Some(session.user_id.clone());
                        }
                        self.user_id = Some(session.user_id);
                        self.worker_port = Some(session.port);
                        self.session_token = Some(session.session_token.clone());
                        self.state = State::WaitingForCommands;
                        self.login_deadline = None;
                        Response {
                            session_token: Some(session.session_token),
                            ..Response::accepted("Resumed")
                        }
                    }
                    None => {
                        self.throttle.failed(self.peer, Instant::now());
                        warn!(
                            "Session {}: resume with an unknown session from {}",
                            self.session_id, self.peer
                        );
                        Response::error("The session has ended - log in again")
                    }
                }
            }
            (State::WaitingForCommands, Request::Login { .. } | Request::Resume { .. }) => {
                Response::error("Already logged in")
            }
            (State::WaitingForCommands, Request::Exit) => self.exit(),
            (State::WaitingForLogin, Request::Exit) => Response::error("Not logged in"),
        }
    }
}

impl Connection {
    /// Logs this connection out. The user's worker keeps running - a
    /// running analysis must not end because one client logged out - and
    /// stops by itself once idle (`workers.idle_timeout_minutes`). The
    /// WebSocket stays open for a new login.
    fn exit(&mut self) -> Response {
        self.session_token = None;
        info!(
            "Session {}: user {} logged out",
            self.session_id,
            self.user_id.as_deref().unwrap_or_default()
        );
        if let Some(info) = self.sessions.lock().unwrap().get_mut(&self.session_id) {
            info.user_id = None;
        }
        self.user_id = None;
        self.worker_port = None;
        self.state = State::WaitingForLogin;
        self.login_deadline = Some(Instant::now() + LOGIN_TIMEOUT);
        Response::accepted("Logged out")
    }

    /// The answer for a login beyond `limits.max_connections` - checked
    /// again here, as clients that connected together may log in together.
    fn over_connection_limit(&self) -> Option<Response> {
        let max = self.max_connections?;
        let (logged_in, _) = count_sessions(&self.sessions, Some(self.session_id));
        (logged_in >= max).then(|| {
            warn!(
                "Session {}: login refused, {max} connections open already",
                self.session_id
            );
            Response::error(format!(
                "The server is busy ({max} connections open) - try again later"
            ))
        })
    }
}

/// Logged-in and not (yet) logged-in connections, without `except`.
fn count_sessions(sessions: &Sessions, except: Option<SessionId>) -> (usize, usize) {
    let sessions = sessions.lock().unwrap();
    let logged_in = sessions
        .iter()
        .filter(|(id, info)| Some(**id) != except && info.user_id.is_some())
        .count();
    (logged_in, sessions.len() - logged_in)
}

/// The WebSocket handshake with a new client (TLS first, if encrypted),
/// taking messages up to [`MESSAGE_LIMIT`].
fn accept(stream: ClientStream) -> Result<WebSocket<ClientStream>, String> {
    let config = WebSocketConfig::default()
        .max_message_size(Some(MESSAGE_LIMIT))
        .max_frame_size(Some(MESSAGE_LIMIT));
    tungstenite::accept_with_config(stream, Some(config)).map_err(|err| err.to_string())
}

/// A name a client sent, safe to log: at most 64 characters, control
/// characters (a forged log line) escaped.
fn loggable(name: &str) -> String {
    let short: String = name.chars().take(64).collect();
    let cut = if short.len() < name.len() { "…" } else { "" };
    format!("{:?}{cut}", short)
}

/// Hands the client's connection over to its worker: opens a WebSocket to
/// the worker, passes on the client's first binary message (the remote
/// protocol's `Hello`, whose token the worker checks) and from then on copies
/// raw bytes both ways until one side closes.
///
/// Copying bytes works because the frames already have the form the other
/// side expects: the client's frames are masked, as a server (the worker)
/// requires from its client, and the worker's frames are unmasked, as the
/// client requires from its server. The client sends nothing after `Hello`
/// until the worker answered, so tungstenite holds no unread data when the
/// raw copying starts (nor does rustls, for an encrypted client).
fn forward_to_worker(client: WebSocket<ClientStream>, port: u16, hello: Message) -> io::Result<()> {
    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    stream.set_nodelay(true).ok();
    let (mut worker, _) = tungstenite::client(format!("ws://127.0.0.1:{port}/"), stream)
        .map_err(|e| io::Error::other(format!("handshake with worker failed: {e}")))?;
    worker.send(hello).map_err(io::Error::other)?;
    let worker = worker.get_ref().try_clone()?;
    match client.into_inner() {
        ClientStream::Plain(client) => pipe(client.tcp, worker),
        ClientStream::Tls(client) => {
            let StreamOwned { conn, sock } = *client;
            pipe_tls(conn, sock.tcp, worker)
        }
    }
}

/// Logs the addresses clients can connect to: `0.0.0.0` (every network) is
/// none, so for it this machine's host name and IP addresses are listed.
fn log_connect_addresses(scheme: &str, local: SocketAddr) {
    // Without them (an unsupported system) only what is known is listed.
    let ips = match sysinfo::Networks::new_with_refreshed_list() {
        Ok(networks) => networks
            .values()
            .flat_map(|network| network.ip_networks().iter().map(|net| net.addr))
            .collect(),
        Err(e) => {
            warn!("This machine's IP addresses are unknown: {e}");
            Vec::new()
        }
    };
    let urls = connect_urls(scheme, local, sysinfo::System::host_name().ok(), ips);
    if local.ip().is_loopback() {
        info!(
            "Only clients on this machine can connect, with {}",
            urls.join(", ")
        );
    } else {
        info!("Clients connect with {}", urls.join(", "));
    }
}

/// The URLs clients can reach a server listening on `local` with. Listening
/// on a single address: that one. Listening on every address (`0.0.0.0`,
/// or `[::]` for IPv6 too): the host name, then every IP address of this
/// machine (`ips`) - without loopback and IPv6 link-local addresses, which
/// other machines can't use as is.
fn connect_urls(
    scheme: &str,
    local: SocketAddr,
    host_name: Option<String>,
    ips: Vec<IpAddr>,
) -> Vec<String> {
    let port = local.port();
    let url = |ip: IpAddr| match ip {
        IpAddr::V4(ip) => format!("{scheme}://{ip}:{port}"),
        IpAddr::V6(ip) => format!("{scheme}://[{ip}]:{port}"),
    };
    if !local.ip().is_unspecified() {
        return vec![url(local.ip())];
    }
    let mut addrs: Vec<IpAddr> = ips
        .into_iter()
        .filter(|ip| {
            !ip.is_loopback()
                && !ip.is_unspecified()
                && (local.is_ipv6() || ip.is_ipv4())
                && !matches!(ip, IpAddr::V6(v6) if v6.is_unicast_link_local())
        })
        .collect();
    addrs.sort_by_key(|ip| (ip.is_ipv6(), *ip));
    addrs.dedup();
    let mut urls: Vec<String> = host_name
        .filter(|name| !name.trim().is_empty())
        .map(|name| format!("{scheme}://{name}:{port}"))
        .into_iter()
        .collect();
    urls.extend(addrs.into_iter().map(url));
    if urls.is_empty() {
        urls.push(url(local.ip()));
    }
    urls
}

/// Is `listen` an address only this machine can reach?
fn is_loopback(listen: &str) -> bool {
    listen
        .parse::<SocketAddr>()
        .is_ok_and(|addr| addr.ip().is_loopback())
}

/// Copies bytes between both sockets in both directions until either side
/// closes, then closes the other one too.
fn pipe(client: TcpStream, worker: TcpStream) -> io::Result<()> {
    client.set_read_timeout(None)?;
    client.set_write_timeout(None)?;
    worker.set_read_timeout(None)?;
    let (mut client_read, mut worker_write) = (client.try_clone()?, worker.try_clone()?);
    let upstream = thread::spawn(move || {
        let _ = io::copy(&mut client_read, &mut worker_write);
        let _ = worker_write.shutdown(Shutdown::Both);
    });
    let (mut worker_read, mut client_write) = (worker, client);
    let _ = io::copy(&mut worker_read, &mut client_write);
    // Also ends the upstream copy if the worker went away first.
    let _ = client_write.shutdown(Shutdown::Both);
    let _ = upstream.join();
    Ok(())
}

/// [`pipe`] for an encrypted client: decrypts what the client sends for the
/// worker and encrypts the worker's answers.
///
/// Like `pipe`, one thread per direction, so neither waits for the other: a
/// client and worker that both send large messages at once can't block each
/// other. The two threads share the TLS state (`tls`) but never hold it
/// while waiting on a socket. `client_writer` serializes writes to the
/// client socket: encrypted records must go out in the order they were
/// encrypted, so it is taken before `tls` and held until they're sent.
fn pipe_tls(tls: ServerConnection, client: TcpStream, worker: TcpStream) -> io::Result<()> {
    client.set_read_timeout(None)?;
    client.set_write_timeout(None)?;
    worker.set_read_timeout(None)?;
    let tls = Arc::new(Mutex::new(tls));
    let client_writer = Arc::new(Mutex::new(client.try_clone()?));

    let upstream = {
        let (tls, client_writer) = (Arc::clone(&tls), Arc::clone(&client_writer));
        let (mut client_read, mut worker_write) = (client.try_clone()?, worker.try_clone()?);
        thread::spawn(move || {
            let _ = decrypt_to_worker(&mut client_read, &tls, &client_writer, &mut worker_write);
            let _ = worker_write.shutdown(Shutdown::Both);
        })
    };

    let mut worker_read = worker;
    let _ = encrypt_to_client(&mut worker_read, &tls, &client_writer);
    // Tell the client we're done, then end the upstream copy as well.
    if let Ok(mut client) = client_writer.lock() {
        let mut records = Vec::new();
        if let Ok(mut tls) = tls.lock() {
            tls.send_close_notify();
            let _ = tls.write_tls(&mut records);
        }
        let _ = client.write_all(&records);
        let _ = client.shutdown(Shutdown::Both);
    }
    let _ = upstream.join();
    Ok(())
}

/// Client to worker: reads TLS records from the client, decrypts them and
/// writes the plaintext to the worker, until the client closes.
fn decrypt_to_worker(
    client: &mut TcpStream,
    tls: &Mutex<ServerConnection>,
    client_writer: &Mutex<TcpStream>,
    worker: &mut TcpStream,
) -> io::Result<()> {
    // What rustls already decrypted before the handover. (Nothing, as the
    // client waits for the worker's answer - but cheap to be sure.)
    let mut plaintext = Vec::new();
    let _ = tls.lock().unwrap().reader().read_to_end(&mut plaintext);
    worker.write_all(&plaintext)?;

    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = client.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        plaintext.clear();
        let (closed, has_records) = {
            let mut tls = tls.lock().unwrap();
            let mut received = &buf[..n];
            let mut closed = false;
            while !received.is_empty() {
                tls.read_tls(&mut received)?;
                // Decrypt everything buffered; rustls stops at its
                // plaintext limit until that has been read.
                loop {
                    let state = tls.process_new_packets().map_err(io::Error::other)?;
                    let available = state.plaintext_bytes_to_read();
                    if available == 0 {
                        closed = state.peer_has_closed();
                        break;
                    }
                    let start = plaintext.len();
                    plaintext.resize(start + available, 0);
                    tls.reader().read_exact(&mut plaintext[start..])?;
                }
            }
            (closed, tls.wants_write())
        };
        // TLS messages of its own (e.g. a key update reply) for the client.
        if has_records {
            let mut client = client_writer.lock().unwrap();
            let mut records = Vec::new();
            {
                let mut tls = tls.lock().unwrap();
                while tls.wants_write() {
                    tls.write_tls(&mut records)?;
                }
            }
            client.write_all(&records)?;
        }
        worker.write_all(&plaintext)?;
        if closed {
            return Ok(());
        }
    }
}

/// Worker to client: reads plaintext from the worker, encrypts it and sends
/// it to the client, until the worker closes.
fn encrypt_to_client(
    worker: &mut TcpStream,
    tls: &Mutex<ServerConnection>,
    client_writer: &Mutex<TcpStream>,
) -> io::Result<()> {
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = worker.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        let mut client = client_writer.lock().unwrap();
        let mut records = Vec::new();
        {
            let mut tls = tls.lock().unwrap();
            // rustls buffers a limited amount of encrypted output: encrypt
            // piecewise, draining it in between.
            let mut rest = &buf[..n];
            while !rest.is_empty() {
                let taken = tls.writer().write(rest)?;
                if taken == 0 && !tls.wants_write() {
                    return Err(io::ErrorKind::WriteZero.into());
                }
                rest = &rest[taken..];
                while tls.wants_write() {
                    tls.write_tls(&mut records)?;
                }
            }
        }
        // Sent without holding `tls`, so decrypting the client's data goes
        // on even while a slow client takes its time to receive this.
        client.write_all(&records)?;
    }
}

impl Drop for Connection {
    /// Runs when the connection's thread ends, also after a panic.
    fn drop(&mut self) {
        // `lock()` fails only if another thread panicked while holding it.
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.remove(&self.session_id);
        }
        info!("Session {} closed", self.session_id);
    }
}

#[cfg(test)]
mod connect_url_tests {
    use super::connect_urls;
    use std::net::{IpAddr, SocketAddr};

    fn ips(list: &[&str]) -> Vec<IpAddr> {
        list.iter().map(|ip| ip.parse().unwrap()).collect()
    }

    fn addr(text: &str) -> SocketAddr {
        text.parse().unwrap()
    }

    #[test]
    fn listening_everywhere_lists_the_host_name_and_every_usable_ipv4_address() {
        let urls = connect_urls(
            "wss",
            addr("0.0.0.0:7400"),
            Some("labserver".into()),
            ips(&[
                "127.0.0.1",
                "192.168.1.20",
                "10.0.0.5",
                "::1",
                "fe80::1",
                "2001:db8::7",
            ]),
        );
        assert_eq!(
            urls,
            [
                "wss://labserver:7400",
                "wss://10.0.0.5:7400",
                "wss://192.168.1.20:7400",
            ],
            "no loopback; IPv6 isn't reachable on 0.0.0.0"
        );
    }

    #[test]
    fn listening_on_every_ipv6_address_includes_ipv6_but_not_link_local() {
        let urls = connect_urls(
            "ws",
            addr("[::]:7400"),
            None,
            ips(&["192.168.1.20", "fe80::1", "2001:db8::7"]),
        );
        assert_eq!(urls, ["ws://192.168.1.20:7400", "ws://[2001:db8::7]:7400"]);
    }

    #[test]
    fn listening_on_one_address_names_just_that_one() {
        for (listen, expected) in [
            ("127.0.0.1:7400", "ws://127.0.0.1:7400"),
            ("192.168.1.20:7400", "ws://192.168.1.20:7400"),
            ("[::1]:7400", "ws://[::1]:7400"),
        ] {
            let urls = connect_urls("ws", addr(listen), Some("host".into()), ips(&["10.0.0.5"]));
            assert_eq!(urls, [expected]);
        }
    }

    #[test]
    fn without_any_known_address_the_listen_address_is_named() {
        let urls = connect_urls("ws", addr("0.0.0.0:7400"), Some(" ".into()), vec![]);
        assert_eq!(urls, ["ws://0.0.0.0:7400"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::ClientConnection;
    use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use rustls::pki_types::{CertificateDer, ServerName, UnixTime};

    /// A self-signed server certificate in `dir`, as a server without a
    /// configured certificate makes it.
    pub(super) fn test_tls(dir: &std::path::Path) -> tls::Tls {
        tls::load(&crate::config::TlsConfig::default(), &dir.join("tls"))
            .unwrap()
            .unwrap()
    }

    /// Accepts exactly the certificate with this fingerprint - what the real
    /// client does with `--remote-fingerprint`.
    #[derive(Debug)]
    struct Pinned(String, Arc<rustls::crypto::CryptoProvider>);

    impl ServerCertVerifier for Pinned {
        fn verify_server_cert(
            &self,
            end_entity: &CertificateDer<'_>,
            _: &[CertificateDer<'_>],
            _: &ServerName<'_>,
            _: &[u8],
            _: UnixTime,
        ) -> Result<ServerCertVerified, rustls::Error> {
            if tls::fingerprint(end_entity) == self.0 {
                Ok(ServerCertVerified::assertion())
            } else {
                Err(rustls::Error::General("wrong certificate".into()))
            }
        }

        fn verify_tls12_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &rustls::DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls12_signature(
                message,
                cert,
                dss,
                &self.1.signature_verification_algorithms,
            )
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &rustls::DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls13_signature(
                message,
                cert,
                dss,
                &self.1.signature_verification_algorithms,
            )
        }

        fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
            self.1.signature_verification_algorithms.supported_schemes()
        }
    }

    pub(super) type TlsClient = WebSocket<StreamOwned<ClientConnection, TcpStream>>;

    /// A `wss://` connection to `addr` that trusts the certificate with
    /// `fingerprint`.
    pub(super) fn connect_tls(addr: SocketAddr, fingerprint: &str) -> TlsClient {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(Arc::clone(&provider))
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Pinned(fingerprint.into(), provider)))
            .with_no_client_auth();
        let tls = ClientConnection::new(
            Arc::new(config),
            ServerName::try_from("evanalyzer-server").unwrap(),
        )
        .unwrap();
        let stream = StreamOwned::new(tls, TcpStream::connect(addr).unwrap());
        tungstenite::client(format!("wss://{addr}/"), stream)
            .unwrap()
            .0
    }

    /// The server side of [`connect_tls`]'s connection.
    fn accept_tls(stream: TcpStream, tls: &tls::Tls) -> WebSocket<ClientStream> {
        let conn = ServerConnection::new(Arc::clone(&tls.config)).unwrap();
        tungstenite::accept(ClientStream::Tls(Box::new(StreamOwned::new(
            conn,
            DeadlineStream::new(stream, None),
        ))))
        .unwrap()
    }

    /// A worker that answers every binary message with its bytes reversed.
    fn reversing_worker() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            while let Ok(Message::Binary(bytes)) = ws.read() {
                let reversed: Vec<u8> = bytes.iter().rev().copied().collect();
                ws.send(Message::binary(reversed)).unwrap();
            }
        });
        port
    }

    #[test]
    fn forwarded_connection_reaches_the_worker_both_ways() {
        let worker_port = reversing_worker();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut socket =
                tungstenite::accept(ClientStream::Plain(DeadlineStream::new(stream, None)))
                    .unwrap();
            let hello = socket.read().unwrap();
            forward_to_worker(socket, worker_port, hello).unwrap();
        });

        let (mut client, _) = tungstenite::connect(url).unwrap();
        client.send(Message::binary(vec![1, 2, 3])).unwrap();
        assert_eq!(client.read().unwrap().into_data().as_ref(), &[3, 2, 1]);
        // Large messages and many frames pass the raw copy unchanged.
        let big: Vec<u8> = (0..1_000_000u32).map(|i| i as u8).collect();
        for _ in 0..3 {
            client.send(Message::binary(big.clone())).unwrap();
            let back = client.read().unwrap().into_data();
            assert!(back.iter().eq(big.iter().rev()));
        }

        client.close(None).unwrap();
        let _ = client.read();
        server.join().unwrap();
    }

    #[test]
    fn an_encrypted_connection_is_forwarded_to_the_worker_both_ways() {
        let dir = tempfile::tempdir().unwrap();
        let tls = test_tls(dir.path());
        let fingerprint = tls.fingerprint.clone();
        let worker_port = reversing_worker();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut socket = accept_tls(stream, &tls);
            let hello = socket.read().unwrap();
            forward_to_worker(socket, worker_port, hello).unwrap();
        });

        let mut client = connect_tls(addr, &fingerprint);
        client.send(Message::binary(vec![1, 2, 3])).unwrap();
        assert_eq!(client.read().unwrap().into_data().as_ref(), &[3, 2, 1]);
        // Much larger than a TLS record and rustls' buffers.
        let big: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7) as u8).collect();
        for _ in 0..3 {
            client.send(Message::binary(big.clone())).unwrap();
            let back = client.read().unwrap().into_data();
            assert!(back.iter().eq(big.iter().rev()));
        }

        client.close(None).unwrap();
        let _ = client.read();
        server.join().unwrap();
    }

    #[test]
    fn forwarding_to_a_missing_worker_fails() {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let socket =
                tungstenite::accept(ClientStream::Plain(DeadlineStream::new(stream, None)))
                    .unwrap();
            forward_to_worker(socket, port, Message::binary(vec![0]))
        });
        let (_client, _) = tungstenite::connect(url).unwrap();
        assert!(server.join().unwrap().is_err());
    }

    // -- the whole conversation, through the real accept loop ---------------

    #[cfg(unix)]
    mod conversation {
        use super::super::*;
        use crate::session_management::tests::fake_worker;
        use crate::user_management::single_user::SingleUser;
        use std::net::TcpStream;
        use tungstenite::stream::MaybeTlsStream;

        type Client = WebSocket<MaybeTlsStream<TcpStream>>;

        /// A server on a free port with the single "admin/1234" user and
        /// workers replaced by a stand-in that just listens.
        fn start_server(dir: &std::path::Path) -> String {
            start_server_with(dir, None).0
        }

        /// [`start_server`] taking at most `max` connections at once.
        fn start_limited_server(dir: &std::path::Path, max: usize) -> String {
            start_server_on(dir, None, Some(max)).0
        }

        /// [`start_server`], encrypting with `tls` if given. Also returns
        /// the address.
        fn start_server_with(
            dir: &std::path::Path,
            tls: Option<&tls::Tls>,
        ) -> (String, SocketAddr) {
            start_server_on(dir, tls, None)
        }

        fn start_server_on(
            dir: &std::path::Path,
            tls: Option<&tls::Tls>,
            max_connections: Option<usize>,
        ) -> (String, SocketAddr) {
            start_server_limited(dir, tls, max_connections, 32)
        }

        /// A server with both connection limits.
        fn start_server_limited(
            dir: &std::path::Path,
            tls: Option<&tls::Tls>,
            max_connections: Option<usize>,
            max_pending_logins: usize,
        ) -> (String, SocketAddr) {
            let port = TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port();
            let home = dir.join("home");
            std::fs::create_dir_all(&home).unwrap();
            let server = Server {
                tls: tls.map(|tls| Arc::clone(&tls.config)),
                max_connections,
                max_pending_logins,
                throttle: Arc::default(),
                refusing: Arc::default(),
                // At home in the test's folder: the server's thread runs on
                // after the test (it never drops its user), the folder goes
                // with the test.
                user_management: Arc::new(SingleUser::new(
                    "admin".into(),
                    "plain:1234".into(),
                    home,
                    vec!["{home}".into()],
                )),
                session_management: Arc::new(
                    SessionManagement::with_store(dir.join("sessions.json"), fake_worker(dir))
                        .unwrap(),
                ),
                sessions: Arc::default(),
                next_session_id: AtomicU64::new(1),
            };
            let listen = format!("127.0.0.1:{port}");
            thread::spawn(move || server.serve(&listen));
            let url = format!("ws://127.0.0.1:{port}");
            let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
            for _ in 0..200 {
                if TcpStream::connect(addr).is_ok() {
                    return (url, addr);
                }
                thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("server did not start");
        }

        fn connect(url: &str) -> Client {
            let (mut client, _) = tungstenite::connect(url).unwrap();
            let greeting = client.read().unwrap().into_text().unwrap();
            assert!(greeting.starts_with("Welcome"), "{greeting}");
            client
        }

        /// A WebSocket connection without reading the greeting.
        fn connect_any(url: &str) -> Client {
            tungstenite::connect(url).unwrap().0
        }

        fn ask<S: Read + Write>(client: &mut WebSocket<S>, message: Message) -> serde_json::Value {
            client.send(message).unwrap();
            let reply = client.read().unwrap().into_text().unwrap();
            serde_json::from_str(&reply).unwrap()
        }

        fn text(json: &str) -> Message {
            Message::text(json.to_string())
        }

        #[test]
        fn login_exit_and_the_errors_in_between() {
            let dir = tempfile::tempdir().unwrap();
            let url = start_server(dir.path());
            let mut client = connect(&url);

            let reply = ask(&mut client, Message::binary(vec![1, 2, 3]));
            assert_eq!(reply["msg"], "Log in first");
            let reply = ask(&mut client, text("not json"));
            assert_eq!(reply["response"], "Error");
            assert!(
                reply["msg"]
                    .as_str()
                    .unwrap()
                    .starts_with("Invalid request")
            );
            let reply = ask(&mut client, text(r#"{"cmd":"exit"}"#));
            assert_eq!(reply["msg"], "Not logged in");
            let reply = ask(
                &mut client,
                text(r#"{"cmd":"login","username":"admin","password":"nope"}"#),
            );
            assert_eq!(reply["msg"], "Invalid username or password");

            let reply = ask(
                &mut client,
                text(r#"{"cmd":"login","username":"admin","password":"1234"}"#),
            );
            assert_eq!(reply["response"], "Accepted");
            let token = reply["session_token"].as_str().unwrap().to_string();
            assert_eq!(token.len(), 48);

            let reply = ask(
                &mut client,
                text(r#"{"cmd":"login","username":"admin","password":"1234"}"#),
            );
            assert_eq!(reply["msg"], "Already logged in");

            // A second connection of the same user gets the same session.
            let mut second = connect(&url);
            let reply = ask(
                &mut second,
                text(r#"{"cmd":"login","username":"admin","password":"1234"}"#),
            );
            assert_eq!(reply["session_token"], token.as_str());

            let reply = ask(&mut client, text(r#"{"cmd":"exit"}"#));
            assert_eq!(reply["msg"], "Logged out");
            // Logged out again: commands need a new login.
            let reply = ask(&mut client, text(r#"{"cmd":"exit"}"#));
            assert_eq!(reply["msg"], "Not logged in");
            client.close(None).unwrap();
        }

        /// `max_connections` counts logged-in connections: the next client
        /// gets the refusal as the answer to its first command; a client
        /// connected before the limit was reached can't log in past it.
        #[test]
        fn connections_beyond_the_limit_are_refused_with_a_reason() {
            let dir = tempfile::tempdir().unwrap();
            let url = start_limited_server(dir.path(), 1);
            let mut first = connect(&url);
            let mut waiting = connect(&url);
            let reply = ask(&mut first, text(LOGIN));
            assert_eq!(reply["response"], "Accepted");

            let (mut refused, _) = tungstenite::connect(url.as_str()).unwrap();
            let reply = ask(&mut refused, text(LOGIN));
            assert_eq!(reply["response"], "Error");
            assert!(
                reply["msg"].as_str().unwrap().contains("try again later"),
                "{reply}"
            );
            let reply = ask(&mut waiting, text(LOGIN));
            assert!(
                reply["msg"].as_str().unwrap().contains("try again later"),
                "{reply}"
            );

            // Logged out, the slot is free again.
            let reply = ask(&mut first, text(r#"{"cmd":"exit"}"#));
            assert_eq!(reply["msg"], "Logged out");
            let reply = ask(&mut waiting, text(LOGIN));
            assert_eq!(reply["response"], "Accepted");
        }

        /// Connections that don't log in can't use up the server: beyond
        /// `max_pending_logins` new ones are refused, logged-in ones don't
        /// count.
        #[test]
        fn connections_that_never_log_in_are_capped() {
            let dir = tempfile::tempdir().unwrap();
            let (url, _) = start_server_limited(dir.path(), None, None, 2);
            // The start-up probe may still count for a moment, so a try can
            // be refused. A refusal waits for the client to speak first: a
            // try that only reads would wait up to the login timeout, long
            // enough for the first idle connection's own deadline to pass
            // (the server drops it, and the "refused" one below gets its
            // place). So each try waits briefly for the greeting.
            let mut idle = Vec::new();
            let started = Instant::now();
            while idle.len() < 2 && started.elapsed() < Duration::from_secs(5) {
                let mut client = connect_any(&url);
                if let MaybeTlsStream::Plain(stream) = client.get_ref() {
                    stream
                        .set_read_timeout(Some(Duration::from_millis(500)))
                        .unwrap();
                }
                // Refused, reset or no greeting in time: try again.
                if client
                    .read()
                    .ok()
                    .and_then(|m| m.into_text().ok())
                    .is_some_and(|t| t.starts_with("Welcome"))
                {
                    if let MaybeTlsStream::Plain(stream) = client.get_ref() {
                        stream.set_read_timeout(None).unwrap();
                    }
                    idle.push(client);
                } else {
                    thread::sleep(Duration::from_millis(10));
                }
            }
            assert_eq!(idle.len(), 2, "both places taken");
            let mut refused = connect_any(&url);
            refused.send(text(LOGIN)).unwrap();
            let reply = refused.read().unwrap().into_text().unwrap();
            assert!(reply.contains("too many logins at once"), "{reply}");

            // Logging in frees a place for the next one.
            let reply = ask(&mut idle[0], text(LOGIN));
            assert_eq!(reply["response"], "Accepted");
            let mut next = connect(&url);
            let reply = ask(&mut next, text(LOGIN));
            assert_eq!(reply["response"], "Accepted");
        }

        /// A client that doesn't log in within the login timeout is
        /// disconnected, even one that keeps sending a byte now and then;
        /// a logged-in one stays.
        #[test]
        fn a_client_that_does_not_log_in_in_time_is_disconnected() {
            let dir = tempfile::tempdir().unwrap();
            let (_, addr) = start_server_with(dir.path(), None);
            let started = Instant::now();
            // Half an HTTP request, then a byte a second.
            let mut slow = TcpStream::connect(addr).unwrap();
            slow.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n").unwrap();
            let mut logged_in = connect(&format!("ws://{addr}"));
            assert_eq!(ask(&mut logged_in, text(LOGIN))["response"], "Accepted");
            let mut closed = false;
            while started.elapsed() < LOGIN_TIMEOUT + Duration::from_secs(5) {
                thread::sleep(Duration::from_secs(1));
                if slow.write_all(b"X").is_err() {
                    closed = true;
                    break;
                }
                let mut probe = [0u8; 1];
                slow.set_read_timeout(Some(Duration::from_millis(10)))
                    .unwrap();
                if matches!(slow.read(&mut probe), Ok(0)) {
                    closed = true;
                    break;
                }
            }
            assert!(closed, "still open after {:?}", started.elapsed());
            assert!(started.elapsed() >= LOGIN_TIMEOUT - Duration::from_secs(1));
            // The logged-in client outlived the timeout.
            let reply = ask(&mut logged_in, text(LOGIN));
            assert_eq!(reply["msg"], "Already logged in");
        }

        /// Before a client is logged in, a message over 64 KiB ends its
        /// connection instead of being buffered.
        #[test]
        fn a_huge_message_before_login_ends_the_connection() {
            let dir = tempfile::tempdir().unwrap();
            let url = start_server(dir.path());
            let mut client = connect(&url);
            let huge = format!(
                r#"{{"cmd":"login","username":"{}","password":"x"}}"#,
                "a".repeat(MESSAGE_LIMIT)
            );
            let _ = client.send(text(&huge));
            assert!(client.read().is_err(), "closed");
            // A normal client is unaffected.
            let mut normal = connect(&url);
            assert_eq!(ask(&mut normal, text(LOGIN))["response"], "Accepted");
        }

        /// After five wrong passwords from one address, its next tries are
        /// refused without checking the password - the right one too.
        #[test]
        fn repeated_wrong_passwords_have_to_wait() {
            let dir = tempfile::tempdir().unwrap();
            let url = start_server(dir.path());
            let mut client = connect(&url);
            let wrong = text(r#"{"cmd":"login","username":"admin","password":"nope"}"#);
            for _ in 0..5 {
                let reply = ask(&mut client, wrong.clone());
                assert_eq!(reply["msg"], "Invalid username or password");
            }
            let reply = ask(&mut client, text(LOGIN));
            assert!(
                reply["msg"]
                    .as_str()
                    .unwrap()
                    .starts_with("Too many failed logins"),
                "{reply}"
            );
            // A new connection from the same address waits too.
            let mut again = connect(&url);
            let reply = ask(&mut again, text(LOGIN));
            assert!(
                reply["msg"]
                    .as_str()
                    .unwrap()
                    .starts_with("Too many failed logins"),
                "{reply}"
            );
            thread::sleep(Duration::from_millis(1100));
            assert_eq!(ask(&mut again, text(LOGIN))["response"], "Accepted");
        }

        #[test]
        fn a_dropped_client_resumes_its_session_with_the_token_instead_of_the_password() {
            let dir = tempfile::tempdir().unwrap();
            let url = start_server(dir.path());
            let mut first = connect(&url);
            let reply = ask(
                &mut first,
                text(r#"{"cmd":"login","username":"admin","password":"1234"}"#),
            );
            let token = reply["session_token"].as_str().unwrap().to_string();
            drop(first); // connection gone

            let mut again = connect(&url);
            let reply = ask(
                &mut again,
                text(r#"{"cmd":"resume","session_token":"guess"}"#),
            );
            assert_eq!(reply["msg"], "The session has ended - log in again");
            let reply = ask(
                &mut again,
                text(&format!(r#"{{"cmd":"resume","session_token":"{token}"}}"#)),
            );
            assert_eq!(reply["response"], "Accepted");
            assert_eq!(reply["session_token"], token.as_str());
            let reply = ask(&mut again, text(r#"{"cmd":"exit"}"#));
            assert_eq!(reply["msg"], "Logged out");
        }

        #[test]
        fn with_tls_the_login_is_encrypted_and_plain_clients_are_turned_away() {
            let dir = tempfile::tempdir().unwrap();
            let tls = super::test_tls(dir.path());
            let (url, addr) = start_server_with(dir.path(), Some(&tls));

            let mut client = super::connect_tls(addr, &tls.fingerprint);
            let greeting = client.read().unwrap().into_text().unwrap();
            assert!(greeting.starts_with("Welcome"), "{greeting}");
            let reply = ask(
                &mut client,
                text(r#"{"cmd":"login","username":"admin","password":"1234"}"#),
            );
            assert_eq!(reply["response"], "Accepted");
            let reply = ask(&mut client, text(r#"{"cmd":"exit"}"#));
            assert_eq!(reply["msg"], "Logged out");

            // ws:// to a TLS server fails instead of hanging.
            let plain = TcpStream::connect(addr).unwrap();
            plain
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            assert!(tungstenite::client(url.as_str(), plain).is_err());
        }

        /// A connection handled directly, without a socket, logging in
        /// through `session_management`.
        fn connection(session_management: SessionManagement) -> Connection {
            Connection {
                session_id: 1,
                peer: IpAddr::V4(Ipv4Addr::LOCALHOST),
                login_deadline: None,
                max_connections: None,
                throttle: Arc::default(),
                sessions: Arc::default(),
                user_management: Arc::new(SingleUser::for_tests()),
                session_management: Arc::new(session_management),
                state: State::WaitingForLogin,
                user_id: None,
                session_token: None,
                worker_port: None,
            }
        }

        const LOGIN: &str = r#"{"cmd":"login","username":"admin","password":"1234"}"#;

        #[test]
        fn a_login_beyond_the_worker_limit_is_told_to_try_again_later() {
            let dir = tempfile::tempdir().unwrap();
            let mut sessions = SessionManagement::with_store(
                dir.path().join("sessions.json"),
                fake_worker(dir.path()),
            )
            .unwrap();
            sessions.max_workers = Some(0);
            let mut connection = connection(sessions);

            let answer = connection.state_machine(LOGIN.into());

            assert!(matches!(answer.response, crate::api::ResponseState::Error));
            assert!(answer.msg.contains("try again later"), "{}", answer.msg);
            assert!(connection.worker_port.is_none(), "still logged out");
        }

        #[test]
        fn a_worker_that_cannot_start_fails_the_login_without_details() {
            let dir = tempfile::tempdir().unwrap();
            let sessions = SessionManagement::with_store(
                dir.path().join("sessions.json"),
                dir.path().join("no-such-worker"),
            )
            .unwrap();
            let mut connection = connection(sessions);

            let answer = connection.state_machine(LOGIN.into());

            assert!(matches!(answer.response, crate::api::ResponseState::Error));
            assert_eq!(answer.msg, "Could not start EVAnalyzer for this user");
            assert!(connection.worker_port.is_none(), "still logged out");
        }

        #[test]
        fn after_login_the_first_binary_message_goes_to_the_worker() {
            let dir = tempfile::tempdir().unwrap();
            let url = start_server(dir.path());
            let mut client = connect(&url);
            let reply = ask(&mut client, text(LOGIN));
            assert_eq!(reply["response"], "Accepted");

            // The stand-in worker is no WebSocket server, so forwarding
            // fails - and the server closes the client's connection
            // instead of answering it as a command.
            client.send(Message::binary(vec![1, 2, 3])).unwrap();

            let answer = loop {
                match client.read() {
                    Ok(Message::Text(text)) => break Some(text.to_string()),
                    Ok(_) => continue,
                    Err(_) => break None,
                }
            };
            assert_eq!(answer, None, "no answer, the connection is closed");
        }

        /// The address of a free port on this machine.
        /// A port of this test only: each is handed out once, and below the
        /// ones the system gives the other tests' "any port" listeners.
        fn free_port() -> u16 {
            static NEXT: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
            let first = 20_000 + (std::process::id() % 10_000) as u16;
            loop {
                let port = first + NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if TcpListener::bind(("127.0.0.1", port)).is_ok() {
                    return port;
                }
            }
        }

        fn wait_for(addr: SocketAddr) {
            for _ in 0..500 {
                if TcpStream::connect(addr).is_ok() {
                    return;
                }
                thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("server did not start");
        }

        /// A config for a server on this machine keeping everything in `dir`.
        fn config_in(dir: &std::path::Path, port: u16) -> ServerConfig {
            let home = dir.join("home");
            std::fs::create_dir_all(&home).unwrap();
            let mut config = ServerConfig {
                listen: format!("127.0.0.1:{port}"),
                data_dir: Some(dir.to_path_buf()),
                ..Default::default()
            };
            config.users.single.password = Some("plain:1234".into());
            config.users.single.home = Some(home);
            config
        }

        #[test]
        fn a_server_started_from_its_config_greets_clients_and_checks_passwords() {
            let dir = tempfile::tempdir().unwrap();
            let port = free_port();
            let mut config = config_in(dir.path(), port);
            config.tls.enabled = false;
            thread::spawn(move || serve(config));
            wait_for(SocketAddr::from((Ipv4Addr::LOCALHOST, port)));

            let mut client = connect(&format!("ws://127.0.0.1:{port}"));
            let reply = ask(
                &mut client,
                text(r#"{"cmd":"login","username":"admin","password":"nope"}"#),
            );

            assert_eq!(reply["msg"], "Invalid username or password");
        }

        #[test]
        fn a_server_started_from_its_config_encrypts_with_its_self_signed_certificate() {
            let dir = tempfile::tempdir().unwrap();
            let port = free_port();
            let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
            let config = config_in(dir.path(), port);
            thread::spawn(move || serve(config));
            wait_for(addr);
            // Loads the certificate the server created there.
            let tls = super::test_tls(dir.path());

            let mut client = super::connect_tls(addr, &tls.fingerprint);
            let greeting = client.read().unwrap().into_text().unwrap();

            assert!(greeting.starts_with("Welcome"), "{greeting}");
        }

        #[test]
        fn only_loopback_addresses_count_as_this_machine_only() {
            assert!(is_loopback("127.0.0.1:7400"));
            assert!(is_loopback("[::1]:7400"));
            assert!(!is_loopback("0.0.0.0:7400"));
            assert!(!is_loopback("192.168.1.20:7400"));
            assert!(!is_loopback("localhost:7400"), "not parsed as an address");
        }

        /// A login or resume beyond `limits.max_connections` is refused,
        /// even with a valid token, and leaves the connection logged out.
        #[test]
        fn a_resume_beyond_the_connection_limit_is_told_to_try_again_later() {
            let dir = tempfile::tempdir().unwrap();
            let sessions = SessionManagement::with_store(
                dir.path().join("sessions.json"),
                fake_worker(dir.path()),
            )
            .unwrap();
            let user = crate::user_management::User {
                user_id: "id-admin".into(),
                username: "admin".into(),
                home: dir.path().to_path_buf(),
                allowed_dirs: vec![dir.path().to_path_buf()],
                unix_account: None,
            };
            let entry = sessions.open_or_create_session(&user).unwrap();
            let mut connection = connection(sessions);
            connection.max_connections = Some(0);

            let resume = format!(
                r#"{{"cmd":"resume","session_token":"{}"}}"#,
                entry.session_token
            );
            let answer = connection.state_machine(resume.clone());
            assert!(matches!(answer.response, crate::api::ResponseState::Error));
            assert!(answer.msg.contains("try again later"), "{}", answer.msg);
            assert!(connection.worker_port.is_none(), "still logged out");
            let answer = connection.state_machine(LOGIN.into());
            assert!(answer.msg.contains("connections open"), "{}", answer.msg);

            // Within the limit the same token gets the session back.
            connection.max_connections = None;
            let answer = connection.state_machine(resume);
            assert!(matches!(
                answer.response,
                crate::api::ResponseState::Accepted
            ));
            assert_eq!(
                answer.session_token.as_deref(),
                Some(entry.session_token.as_str())
            );
            assert_eq!(connection.worker_port, Some(entry.port));
            connection
                .session_management
                .close_session(&entry.session_token)
                .unwrap();
        }

        /// A client that speaks no WebSocket is dropped; the server goes
        /// on serving the next one.
        #[test]
        fn a_failed_handshake_ends_only_that_connection() {
            let dir = tempfile::tempdir().unwrap();
            let (url, addr) = start_server_with(dir.path(), None);
            let mut raw = TcpStream::connect(addr).unwrap();
            raw.set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            raw.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
            let mut answer = Vec::new();
            let _ = raw.read_to_end(&mut answer);
            let answer = String::from_utf8_lossy(&answer);
            assert!(!answer.contains("Welcome"), "{answer}");

            let mut client = connect(&url);
            let reply = ask(&mut client, text(LOGIN));
            assert_eq!(reply["response"], "Accepted");
        }
    }

    /// Names from clients are logged short and with control characters
    /// escaped, so they can't forge log lines.
    #[test]
    fn a_client_s_name_is_logged_short_and_escaped() {
        assert_eq!(loggable("alice"), "\"alice\"");
        assert_eq!(loggable("a\nINFO forged"), "\"a\\nINFO forged\"");
        let long = "x".repeat(100);
        let shown = loggable(&long);
        assert_eq!(shown, format!("{:?}…", "x".repeat(64)));
        assert_eq!(loggable(&"x".repeat(64)), format!("{:?}", "x".repeat(64)));
    }
}
