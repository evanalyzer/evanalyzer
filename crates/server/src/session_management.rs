//! # session_management
//!
//! Keeps one EVAnalyzer worker process (`evanalyzer worker`) per logged-in
//! user and records them in a session file, so a restarted server finds the
//! still running workers again.
//!
//! The file lives in the server's data folder (`<data_dir>/sessions.json`,
//! see [`crate::ServerConfig::session_store`]), which survives reboots - the
//! workers it describes don't, so sessions started before the current boot
//! are dropped on load: their PIDs and ports may belong to unrelated
//! processes by now. It is written atomically (temp file + rename) and
//! readable by the server's user only, because it holds the worker tokens.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::user_management::User;
use log::{info, warn};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs, io,
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// How long a freshly started worker may take until it accepts connections.
const WORKER_STARTUP_TIMEOUT: Duration = Duration::from_secs(30);

/// The only environment variables a worker gets: what the operating system
/// needs to run a process at all, and what describes the terminal its log
/// shares with the server's (`TERM`, `NO_COLOR`: without them the worker's
/// log lines come out uncoloured next to the server's coloured ones).
/// Everything EVAnalyzer itself is configured with (home, allowed folders,
/// log level) travels as arguments instead.
const WORKER_OS_ENV: &[&str] = &["PATH", "TERM", "NO_COLOR"];

/// On Windows also these: without `SystemRoot` in particular, Winsock can't
/// load its provider DLLs and the worker's `bind` fails with
/// WSAEPROVIDERFAILEDINIT (os error 10106); `TEMP`/`TMP` are where the OS
/// puts temporary files. (Variable names are case-insensitive on Windows, so
/// `std::env::var_os` finds them however they are spelled.)
#[cfg(windows)]
const WINDOWS_WORKER_OS_ENV: &[&str] = &["SystemRoot", "windir", "SystemDrive", "TEMP", "TMP"];

/// The variables of the server's environment a worker gets - see
/// [`WORKER_OS_ENV`] and, on Windows, [`WINDOWS_WORKER_OS_ENV`].
fn worker_env() -> Vec<(&'static str, std::ffi::OsString)> {
    #[cfg(windows)]
    let keys = WORKER_OS_ENV.iter().chain(WINDOWS_WORKER_OS_ENV);
    #[cfg(not(windows))]
    let keys = WORKER_OS_ENV.iter();
    keys.filter_map(|k| Some((*k, std::env::var_os(k)?)))
        .collect()
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SessionEntry {
    /// Process ID of the started evanalyzer instance for this session
    pub pid: u32,
    /// Token of this session. The worker expects it in the remote protocol's
    pub session_token: String,
    /// ID of the user which started the session ([`User::user_id`]) - never
    /// the username, which may change.
    pub user_id: String,
    /// The worker listens on `127.0.0.1:<port>`
    pub port: u16,
    /// Date time when the session has been started
    pub start_date: SystemTime,
}

pub struct SessionManagement {
    pub path_to_session_store: PathBuf,
    /// Executable started as worker, with `worker --listen 127.0.0.1:<port>`.
    pub worker_command: PathBuf,
    /// Passed to every worker as `--log-level`, so it logs like the server.
    pub worker_log_level: Option<String>,
    /// Passed to every worker as `--idle-timeout`.
    pub worker_idle_timeout_minutes: Option<u64>,
    /// Passed to every worker as `--ai-devices` / `--gpu-slots`.
    pub worker_ai_devices: Option<String>,
    pub worker_gpu_slots: Option<usize>,
    /// Passed to every worker as `--max-threads` / `--max-ram` - the limits
    /// are each worker's.
    pub worker_max_threads: Option<usize>,
    pub worker_max_ram_mb: Option<u64>,
    /// Passed to every worker as `--max-job-minutes`.
    pub worker_max_job_minutes: Option<u64>,
    /// Passed to every worker as `--allow-scripts` (with `--rscript` /
    /// `--python`): exports may run their scripts, with these interpreters.
    pub worker_scripts: Option<(Option<PathBuf>, Option<PathBuf>)>,
    /// At most this many workers at once (`limits.max_workers`).
    pub max_workers: Option<usize>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    sessions: Vec<SessionEntry>,
    /// Workers started by this server process. Workers taken over from the
    /// session file after a restart are not in here.
    children: HashMap<u32, Child>,
}

impl SessionManagement {
    /// Session file at `path_to_session_store`, the running executable as
    /// worker, logging with `worker_log_level`.
    pub fn new(path_to_session_store: PathBuf, worker_log_level: String) -> io::Result<Self> {
        let mut sessions = Self::with_store(path_to_session_store, std::env::current_exe()?)?;
        sessions.worker_log_level = Some(worker_log_level);
        Ok(sessions)
    }

    /// Loads the session file and keeps the sessions whose worker still
    /// runs: started since the last boot, and its port answers.
    pub fn with_store(path_to_session_store: PathBuf, worker_command: PathBuf) -> io::Result<Self> {
        let mut sessions = load(&path_to_session_store);
        let before = sessions.len();
        let boot = last_boot();
        sessions.retain(|s| s.start_date >= boot && worker_responds(s.port));
        info!(
            "Session store {}: {} running session(s), {} stale dropped",
            path_to_session_store.display(),
            sessions.len(),
            before - sessions.len()
        );
        let manager = Self {
            path_to_session_store,
            worker_command,
            worker_log_level: None,
            worker_idle_timeout_minutes: None,
            worker_ai_devices: None,
            worker_gpu_slots: None,
            worker_max_threads: None,
            worker_max_ram_mb: None,
            worker_max_job_minutes: None,
            worker_scripts: None,
            max_workers: None,
            state: Mutex::new(State {
                sessions,
                children: HashMap::new(),
            }),
        };
        manager.persist(&manager.state.lock().unwrap().sessions)?;
        Ok(manager)
    }

    /// Returns the user's running session, or starts a worker for a new one.
    ///
    /// Holds the lock while a worker starts, so the same user logging in
    /// twice at once can't end up with two workers.
    pub fn open_or_create_session(&self, user: &User) -> io::Result<SessionEntry> {
        let mut state = self.state.lock().unwrap();
        if let Some(index) = state
            .sessions
            .iter()
            .position(|s| s.user_id == user.user_id)
        {
            if state.is_alive(index) {
                info!("Restoring session of {}", user.username);
                return Ok(state.sessions[index].clone());
            }
            warn!("Worker of {} is gone, starting a new one", user.username);
            state.remove(index);
        }
        if let Some(max) = self.max_workers {
            // Workers that stopped by themselves (idle) don't count.
            let mut index = 0;
            while index < state.sessions.len() {
                if state.is_alive(index) {
                    index += 1;
                } else {
                    state.remove(index);
                }
            }
            if state.sessions.len() >= max {
                self.persist(&state.sessions)?;
                warn!(
                    "Not starting a worker for {}: {max} running already",
                    user.username
                );
                return Err(io::Error::new(
                    io::ErrorKind::QuotaExceeded,
                    format!("The server is busy ({max} users working) - try again later"),
                ));
            }
        }
        let entry = self.create_session(&mut state, user)?;
        self.persist(&state.sessions)?;
        Ok(entry)
    }

    /// The running session with `session_token` - for a client coming back
    /// after its connection dropped. `None` once that worker has ended.
    pub fn resume_session(&self, session_token: &str) -> Option<SessionEntry> {
        let mut state = self.state.lock().unwrap();
        let index = state
            .sessions
            .iter()
            .position(|s| constant_time_eq(s.session_token.as_bytes(), session_token.as_bytes()))?;
        if !state.is_alive(index) {
            warn!("Worker of user {} is gone", state.sessions[index].user_id);
            state.remove(index);
            let _ = self.persist(&state.sessions);
            return None;
        }
        Some(state.sessions[index].clone())
    }

    /// Stops the session's worker and forgets the session. Only tests stop
    /// workers: on a server they end by themselves once idle, so a logout
    /// can't end a running analysis.
    #[cfg(test)]
    pub fn close_session(&self, session_token: &str) -> io::Result<()> {
        let mut state = self.state.lock().unwrap();
        if let Some(index) = state
            .sessions
            .iter()
            .position(|s| s.session_token == session_token)
        {
            let entry = state.remove(index);
            info!("Closed session of user {}", entry.user_id);
            self.persist(&state.sessions)?;
        }
        Ok(())
    }

    fn create_session(&self, state: &mut State, user: &User) -> io::Result<SessionEntry> {
        let port = free_port()?;
        let session_token = generate_token()?;
        let mut command = Command::new(&self.worker_command);
        command
            .arg("worker")
            .arg("--listen")
            .arg(format!("127.0.0.1:{port}"))
            .arg("--token")
            .arg(&session_token)
            .arg("--home")
            .arg(&user.home);
        for dir in &user.allowed_dirs {
            command.arg("--root").arg(dir);
        }
        if let Some(level) = &self.worker_log_level {
            command.arg("--log-level").arg(level);
        }
        if let Some(minutes) = self.worker_idle_timeout_minutes {
            command.arg("--idle-timeout").arg(minutes.to_string());
        }
        if let Some(devices) = &self.worker_ai_devices {
            command.arg("--ai-devices").arg(devices);
        }
        if let Some(slots) = self.worker_gpu_slots {
            command.arg("--gpu-slots").arg(slots.to_string());
        }
        if let Some(threads) = self.worker_max_threads {
            command.arg("--max-threads").arg(threads.to_string());
        }
        if let Some(mb) = self.worker_max_ram_mb {
            command.arg("--max-ram").arg(mb.to_string());
        }
        if let Some(minutes) = self.worker_max_job_minutes {
            command.arg("--max-job-minutes").arg(minutes.to_string());
        }
        if let Some((rscript, python)) = &self.worker_scripts {
            command.arg("--allow-scripts");
            if let Some(rscript) = rscript {
                command.arg("--rscript").arg(rscript);
            }
            if let Some(python) = python {
                command.arg("--python").arg(python);
            }
        }
        command
            .current_dir(&user.home)
            .stdin(Stdio::null())
            .env_clear()
            .envs(worker_env());
        run_as(&mut command, user);

        let mut child = command.spawn()?;
        if let Err(err) = wait_until_listening(&mut child, port) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err);
        }
        let entry = SessionEntry {
            pid: child.id(),
            session_token,
            user_id: user.user_id.clone(),
            port,
            start_date: SystemTime::now(),
        };
        info!(
            "Started worker for {} (pid {}, port {port})",
            user.username, entry.pid
        );
        state.children.insert(entry.pid, child);
        state.sessions.push(entry.clone());
        Ok(entry)
    }

    /// Writes the sessions to a temp file and renames it over the store, so
    /// readers never see a half-written file.
    fn persist(&self, sessions: &[SessionEntry]) -> io::Result<()> {
        let path = &self.path_to_session_store;
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            create_private_dir(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        let _ = fs::remove_file(&tmp);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&tmp)?;
        serde_json::to_writer_pretty(&mut file, sessions)?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    }
}

impl State {
    fn is_alive(&mut self, index: usize) -> bool {
        let entry = &self.sessions[index];
        match self.children.get_mut(&entry.pid) {
            Some(child) => matches!(child.try_wait(), Ok(None)),
            // Taken over from the session file: all we can do is knock.
            None => worker_responds(entry.port),
        }
    }

    /// Forgets the session and stops its worker if this process started it.
    fn remove(&mut self, index: usize) -> SessionEntry {
        let entry = self.sessions.remove(index);
        if let Some(mut child) = self.children.remove(&entry.pid) {
            let _ = child.kill();
            let _ = child.wait();
        } else if worker_responds(entry.port) {
            // Started by an earlier server process: no `Child` handle, so
            // stop it by PID. Only while its port still answers, so a PID
            // reused by an unrelated process after the worker died is left
            // alone.
            terminate(entry.pid);
        }
        entry
    }
}

/// When this machine booted. A session started before it describes a
/// worker that is gone, whatever its PID and port answer now. If the clock
/// was set forward after a worker started (no real-time clock), that worker
/// counts as gone too: the user's next login starts a new one, and the old
/// one stops once it has been idle for `workers.idle_timeout_minutes`.
/// Unknown (an unsupported system): the epoch - no session counts as from
/// before a reboot.
fn last_boot() -> SystemTime {
    let boot = sysinfo::System::boot_time().unwrap_or_else(|e| {
        warn!("When this machine booted is unknown: {e}");
        0
    });
    UNIX_EPOCH + Duration::from_secs(boot)
}

fn load(path: &Path) -> Vec<SessionEntry> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|err| {
            warn!("Ignoring unreadable session file {}: {err}", path.display());
            Vec::new()
        }),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(err) => {
            warn!("Cannot read session file {}: {err}", path.display());
            Vec::new()
        }
    }
}

pub(crate) fn create_private_dir(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

/// Asks the OS for an unused port. Another process could grab it before
/// the worker binds it; the worker then fails to start and login reports it.
fn free_port() -> io::Result<u16> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
        .local_addr()?
        .port())
}

fn worker_responds(port: u16) -> bool {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_ok()
}

fn wait_until_listening(child: &mut Child, port: u16) -> io::Result<()> {
    let deadline = Instant::now() + WORKER_STARTUP_TIMEOUT;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait()? {
            return Err(io::Error::other(format!(
                "worker exited during startup: {status}"
            )));
        }
        if worker_responds(port) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "worker did not start listening in time",
    ))
}

/// When the server runs as root, the worker runs as the logged-in user - so
/// it can only touch that user's files. Otherwise all workers run as the
/// server's user. (Home and allowed folders are arguments, see
/// `create_session`.)
#[cfg(unix)]
fn run_as(command: &mut Command, user: &User) {
    use std::os::unix::{fs::MetadataExt, process::CommandExt};
    let Some(account) = &user.unix_account else {
        return;
    };
    let is_root = fs::metadata("/proc/self").is_ok_and(|m| m.uid() == 0);
    if !is_root {
        warn!(
            "Server is not root: worker of {} runs as the server's user",
            user.username
        );
        return;
    }
    // std drops the supplementary groups when switching the uid as root.
    command.uid(account.uid).gid(account.gid);
}

#[cfg(not(unix))]
fn run_as(_command: &mut Command, _user: &User) {}

fn terminate(pid: u32) {
    #[cfg(unix)]
    let status = Command::new("kill").arg(pid.to_string()).status();
    #[cfg(windows)]
    let status = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .status();
    if !status.is_ok_and(|s| s.success()) {
        warn!("Could not stop worker process {pid}");
    }
}

/// Compares tokens without leaking through timing how much of a guess was
/// right.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn generate_token() -> io::Result<String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(all(test, unix))]
pub(crate) mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// Stand-in for `evanalyzer worker --listen 127.0.0.1:<port>`: just
    /// listens on the port.
    pub(crate) fn fake_worker(dir: &Path) -> PathBuf {
        let path = dir.join("fake-worker");
        write_script(
            &path,
            "#!/bin/sh\nexec python3 -m http.server \"${3##*:}\" --bind 127.0.0.1 >/dev/null 2>&1\n",
        );
        path
    }

    /// Writes an executable script without this process ever holding it
    /// open for writing. A test thread that writes it itself races with
    /// the other threads' spawns: a child forked meanwhile inherits the
    /// write handle until its exec, and running the script then fails
    /// with "Text file busy". So the text goes to a file that is never
    /// run, and `cp` (another process) makes the script from it.
    fn write_script(path: &Path, content: &str) {
        let text = path.with_extension("txt");
        fs::write(&text, content).unwrap();
        let copied = Command::new("cp").arg(&text).arg(path).status().unwrap();
        assert!(copied.success(), "cp {} failed", path.display());
        // By name, no handle opened.
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn user(name: &str) -> User {
        User {
            user_id: format!("id-{name}"),
            username: name.into(),
            home: std::env::temp_dir(),
            allowed_dirs: vec![std::env::temp_dir()],
            unix_account: None,
        }
    }

    /// Like [`fake_worker`], but first writes its arguments and its whole
    /// environment to `<dir>/args.txt` and `<dir>/env.txt`.
    fn recording_worker(dir: &Path) -> PathBuf {
        let path = dir.join("recording-worker");
        let record = dir.display();
        write_script(
            &path,
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > {record}/args.txt\n/usr/bin/env > {record}/env.txt\nexec python3 -m http.server \"${{3##*:}}\" --bind 127.0.0.1 >/dev/null 2>&1\n"
            ),
        );
        path
    }

    #[test]
    fn the_worker_gets_home_folders_and_log_level_as_arguments_not_environment() {
        let dir = tempfile::tempdir().unwrap();
        let mut sessions = SessionManagement::with_store(
            dir.path().join("run/sessions.json"),
            recording_worker(dir.path()),
        )
        .unwrap();
        sessions.worker_log_level = Some("debug".into());
        let home = dir.path().join("home");
        let data = dir.path().join("data");
        fs::create_dir_all(&home).unwrap();
        let alice = User {
            user_id: "alice".into(),
            username: "alice".into(),
            home: home.clone(),
            allowed_dirs: vec![home.clone(), data.clone()],
            unix_account: None,
        };

        let entry = sessions.open_or_create_session(&alice).unwrap();

        let args = fs::read_to_string(dir.path().join("args.txt")).unwrap();
        let args: Vec<&str> = args.lines().collect();
        let after = |flag: &str| -> Vec<&str> {
            args.windows(2)
                .filter(|w| w[0] == flag)
                .map(|w| w[1])
                .collect()
        };
        assert_eq!(after("--home"), [home.to_str().unwrap()]);
        assert_eq!(
            after("--root"),
            [home.to_str().unwrap(), data.to_str().unwrap()]
        );
        assert_eq!(after("--log-level"), ["debug"]);
        let env = fs::read_to_string(dir.path().join("env.txt")).unwrap();
        for variable in ["HOME=", "USER=", "LOGNAME=", "RUST_LOG=", "LANG="] {
            assert!(
                !env.lines().any(|line| line.starts_with(variable)),
                "{variable} in\n{env}"
            );
        }

        sessions.close_session(&entry.session_token).unwrap();
    }

    fn manager(dir: &Path) -> SessionManagement {
        SessionManagement::with_store(dir.join("run/sessions.json"), fake_worker(dir)).unwrap()
    }

    #[test]
    fn login_starts_a_worker_and_reuses_it() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = manager(dir.path());

        let first = sessions.open_or_create_session(&user("alice")).unwrap();
        assert!(worker_responds(first.port));
        let again = sessions.open_or_create_session(&user("alice")).unwrap();
        assert_eq!(again.pid, first.pid);
        assert_eq!(again.session_token, first.session_token);

        let bob = sessions.open_or_create_session(&user("bob")).unwrap();
        assert_ne!(bob.port, first.port);
        assert_ne!(bob.session_token, first.session_token);

        sessions.close_session(&first.session_token).unwrap();
        sessions.close_session(&bob.session_token).unwrap();
    }

    #[test]
    fn a_renamed_user_gets_their_running_session_back() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = manager(dir.path());
        let first = sessions.open_or_create_session(&user("bob")).unwrap();

        let renamed = User {
            username: "robert".into(),
            ..user("bob")
        };
        let again = sessions.open_or_create_session(&renamed).unwrap();
        assert_eq!(again.pid, first.pid);

        // A new user taking over the old name is someone else.
        let new_bob = User {
            user_id: "id-new-bob".into(),
            ..user("bob")
        };
        let other = sessions.open_or_create_session(&new_bob).unwrap();
        assert_ne!(other.pid, first.pid);

        sessions.close_session(&first.session_token).unwrap();
        sessions.close_session(&other.session_token).unwrap();
    }

    #[test]
    fn beyond_max_workers_new_users_are_refused_but_running_ones_get_in() {
        let dir = tempfile::tempdir().unwrap();
        let mut sessions = manager(dir.path());
        sessions.max_workers = Some(1);
        let alice = sessions.open_or_create_session(&user("alice")).unwrap();

        let error = sessions.open_or_create_session(&user("bob")).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::QuotaExceeded);
        assert!(error.to_string().contains("try again later"), "{error}");
        let again = sessions.open_or_create_session(&user("alice")).unwrap();
        assert_eq!(again.pid, alice.pid, "alice's worker runs already");

        // A worker that stopped frees its place.
        sessions.close_session(&alice.session_token).unwrap();
        let bob = sessions.open_or_create_session(&user("bob")).unwrap();
        sessions.close_session(&bob.session_token).unwrap();
    }

    #[test]
    fn workers_get_the_idle_timeout_and_ai_settings() {
        let dir = tempfile::tempdir().unwrap();
        let mut sessions = SessionManagement::with_store(
            dir.path().join("run/sessions.json"),
            recording_worker(dir.path()),
        )
        .unwrap();
        sessions.worker_idle_timeout_minutes = Some(45);
        sessions.worker_ai_devices = Some("0,1".into());
        sessions.worker_gpu_slots = Some(2);
        sessions.worker_max_threads = Some(8);
        sessions.worker_max_ram_mb = Some(16384);
        sessions.worker_max_job_minutes = Some(600);
        sessions.worker_scripts = Some((Some(PathBuf::from("/usr/bin/Rscript")), None));
        let mut alice = user("alice");
        alice.home = dir.path().to_path_buf();

        let entry = sessions.open_or_create_session(&alice).unwrap();

        let args = fs::read_to_string(dir.path().join("args.txt")).unwrap();
        let args: Vec<&str> = args.lines().collect();
        let value_of = |flag: &str| args[args.iter().position(|a| *a == flag).unwrap() + 1];
        assert_eq!(value_of("--idle-timeout"), "45");
        assert_eq!(value_of("--ai-devices"), "0,1");
        assert_eq!(value_of("--gpu-slots"), "2");
        assert_eq!(value_of("--max-threads"), "8");
        assert_eq!(value_of("--max-ram"), "16384");
        assert_eq!(value_of("--max-job-minutes"), "600");
        assert!(args.contains(&"--allow-scripts"));
        assert_eq!(value_of("--rscript"), "/usr/bin/Rscript");
        assert!(!args.contains(&"--python"));
        sessions.close_session(&entry.session_token).unwrap();
    }

    #[test]
    fn a_session_can_be_resumed_with_its_token_while_its_worker_runs() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = manager(dir.path());
        let entry = sessions.open_or_create_session(&user("alice")).unwrap();

        let resumed = sessions.resume_session(&entry.session_token).unwrap();
        assert_eq!(resumed.pid, entry.pid);
        assert_eq!(resumed.user_id, "id-alice");
        assert!(sessions.resume_session("not-a-token").is_none());
        assert!(sessions.resume_session("").is_none());

        sessions.close_session(&entry.session_token).unwrap();
        assert!(
            sessions.resume_session(&entry.session_token).is_none(),
            "worker ended"
        );
    }

    #[test]
    fn store_is_private_and_survives_a_server_restart() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = manager(dir.path());
        let entry = sessions.open_or_create_session(&user("alice")).unwrap();

        let store = &sessions.path_to_session_store;
        assert_eq!(
            fs::metadata(store).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let dir_mode = fs::metadata(store.parent().unwrap())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(dir_mode & 0o777, 0o700);

        // The store records the session...
        let stored: Vec<SessionEntry> = serde_json::from_slice(&fs::read(store).unwrap()).unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].pid, entry.pid);
        // ...so a new server process finds the running worker again.
        let restarted = manager(dir.path());
        assert_eq!(
            restarted
                .open_or_create_session(&user("alice"))
                .unwrap()
                .pid,
            entry.pid
        );

        sessions.close_session(&entry.session_token).unwrap();
    }

    #[test]
    fn sessions_from_before_the_last_boot_are_dropped_even_if_their_port_answers() {
        let dir = tempfile::tempdir().unwrap();
        // Whatever holds the PID and port now is not the recorded worker.
        let mut unrelated = Command::new("sleep").arg("30").spawn().unwrap();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let stale = SessionEntry {
            pid: unrelated.id(),
            session_token: "stale".into(),
            user_id: "id-alice".into(),
            port: listener.local_addr().unwrap().port(),
            start_date: last_boot() - Duration::from_secs(60),
        };
        let store = dir.path().join("run/sessions.json");
        fs::create_dir_all(store.parent().unwrap()).unwrap();
        fs::write(&store, serde_json::to_vec(&[stale]).unwrap()).unwrap();

        let sessions = manager(dir.path());
        assert!(sessions.state.lock().unwrap().sessions.is_empty());
        let entry = sessions.open_or_create_session(&user("alice")).unwrap();

        assert_ne!(entry.session_token, "stale", "a new worker");
        assert!(
            matches!(unrelated.try_wait(), Ok(None)),
            "the process now holding the PID is left alone"
        );
        sessions.close_session(&entry.session_token).unwrap();
        let _ = unrelated.kill();
        let _ = unrelated.wait();
    }

    #[test]
    fn closing_stops_the_worker_and_forgets_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = manager(dir.path());
        let entry = sessions.open_or_create_session(&user("alice")).unwrap();

        sessions.close_session(&entry.session_token).unwrap();
        assert!(sessions.state.lock().unwrap().sessions.is_empty());
        assert!(!worker_responds(entry.port));
        // Gone from the store too: a restarted server doesn't bring it back.
        assert!(
            manager(dir.path())
                .state
                .lock()
                .unwrap()
                .sessions
                .is_empty()
        );
    }

    #[test]
    fn closing_after_a_restart_stops_the_taken_over_worker() {
        let dir = tempfile::tempdir().unwrap();
        let entry = manager(dir.path())
            .open_or_create_session(&user("alice"))
            .unwrap();

        let restarted = manager(dir.path());
        restarted.close_session(&entry.session_token).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while worker_responds(entry.port) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
        assert!(!worker_responds(entry.port));
    }

    #[test]
    fn crashed_worker_is_replaced_on_next_login() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = manager(dir.path());
        let entry = sessions.open_or_create_session(&user("alice")).unwrap();
        {
            let mut state = sessions.state.lock().unwrap();
            let child = state.children.get_mut(&entry.pid).unwrap();
            child.kill().unwrap();
            child.wait().unwrap();
        }

        let fresh = sessions.open_or_create_session(&user("alice")).unwrap();
        assert_ne!(fresh.pid, entry.pid);
        assert_ne!(fresh.session_token, entry.session_token);
        sessions.close_session(&fresh.session_token).unwrap();
    }

    #[test]
    fn worker_that_fails_to_start_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = SessionManagement::with_store(
            dir.path().join("sessions.json"),
            PathBuf::from("/bin/false"),
        )
        .unwrap();
        assert!(sessions.open_or_create_session(&user("alice")).is_err());
        assert!(sessions.state.lock().unwrap().sessions.is_empty());
    }
    #[test]
    fn a_worker_that_stopped_frees_its_place_under_max_workers() {
        let dir = tempfile::tempdir().unwrap();
        let mut sessions = manager(dir.path());
        sessions.max_workers = Some(1);
        let alice = sessions.open_or_create_session(&user("alice")).unwrap();
        {
            let mut state = sessions.state.lock().unwrap();
            let child = state.children.get_mut(&alice.pid).unwrap();
            child.kill().unwrap();
            child.wait().unwrap();
        }

        let bob = sessions.open_or_create_session(&user("bob")).unwrap();

        let state = sessions.state.lock().unwrap();
        assert_eq!(state.sessions.len(), 1, "alice's dead session is dropped");
        assert_eq!(state.sessions[0].user_id, "id-bob");
        drop(state);
        sessions.close_session(&bob.session_token).unwrap();
    }

    #[test]
    fn resuming_a_session_whose_worker_died_forgets_it() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = manager(dir.path());
        let entry = sessions.open_or_create_session(&user("alice")).unwrap();
        {
            let mut state = sessions.state.lock().unwrap();
            let child = state.children.get_mut(&entry.pid).unwrap();
            child.kill().unwrap();
            child.wait().unwrap();
        }

        assert!(sessions.resume_session(&entry.session_token).is_none());
        assert!(sessions.state.lock().unwrap().sessions.is_empty());
        let stored: Vec<SessionEntry> =
            serde_json::from_slice(&fs::read(&sessions.path_to_session_store).unwrap()).unwrap();
        assert!(stored.is_empty(), "gone from the store too");
    }

    #[test]
    fn closing_an_unknown_session_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = manager(dir.path());
        let entry = sessions.open_or_create_session(&user("alice")).unwrap();

        sessions.close_session("no-such-token").unwrap();

        assert_eq!(sessions.state.lock().unwrap().sessions.len(), 1);
        assert!(worker_responds(entry.port));
        sessions.close_session(&entry.session_token).unwrap();
    }

    #[test]
    fn scripts_with_only_python_pass_python_but_no_rscript() {
        let dir = tempfile::tempdir().unwrap();
        let mut sessions = SessionManagement::with_store(
            dir.path().join("run/sessions.json"),
            recording_worker(dir.path()),
        )
        .unwrap();
        sessions.worker_scripts = Some((None, Some(PathBuf::from("/usr/bin/python3"))));
        let mut alice = user("alice");
        alice.home = dir.path().to_path_buf();

        let entry = sessions.open_or_create_session(&alice).unwrap();

        let args = fs::read_to_string(dir.path().join("args.txt")).unwrap();
        let args: Vec<&str> = args.lines().collect();
        assert!(args.contains(&"--allow-scripts"));
        let python = args.iter().position(|a| *a == "--python").unwrap();
        assert_eq!(args[python + 1], "/usr/bin/python3");
        assert!(!args.contains(&"--rscript"));
        sessions.close_session(&entry.session_token).unwrap();
    }

    #[test]
    fn an_unreadable_session_file_is_ignored_and_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("run/sessions.json");
        fs::create_dir_all(store.parent().unwrap()).unwrap();
        fs::write(&store, "this is not json").unwrap();

        let sessions = manager(dir.path());

        assert!(sessions.state.lock().unwrap().sessions.is_empty());
        let stored: Vec<SessionEntry> = serde_json::from_slice(&fs::read(&store).unwrap()).unwrap();
        assert!(stored.is_empty(), "replaced by a valid, empty store");
    }

    #[test]
    fn a_session_store_that_is_a_folder_cannot_be_used() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("sessions.json");
        fs::create_dir_all(store.join("inside")).unwrap();

        // Reading fails (a folder), writing the store over it fails too.
        assert!(SessionManagement::with_store(store.clone(), fake_worker(dir.path())).is_err());
        assert!(store.join("inside").is_dir(), "the folder is left alone");
    }

    #[test]
    fn a_worker_of_a_unix_account_runs_as_that_account_or_the_server_s() {
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        let sessions = manager(dir.path());
        // This process's own account: as root the worker switches to it,
        // otherwise it runs as the server's user - the same one here.
        let me = fs::metadata("/proc/self").unwrap();
        let alice = User {
            unix_account: Some(crate::user_management::UnixAccount {
                uid: me.uid(),
                gid: me.gid(),
            }),
            ..user("alice")
        };

        let entry = sessions.open_or_create_session(&alice).unwrap();

        assert!(worker_responds(entry.port));
        sessions.close_session(&entry.session_token).unwrap();
    }

    #[test]
    fn a_taken_over_worker_that_cannot_be_stopped_is_still_forgotten() {
        // Its port answers, but no process has its PID (beyond any
        // pid_max): `kill` fails and the session goes anyway.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let entry = SessionEntry {
            pid: 99_999_999,
            session_token: "t".into(),
            user_id: "id-alice".into(),
            port: listener.local_addr().unwrap().port(),
            start_date: SystemTime::now(),
        };
        let mut state = State {
            sessions: vec![entry],
            children: HashMap::new(),
        };

        let removed = state.remove(0);

        assert_eq!(removed.pid, 99_999_999);
        assert!(state.sessions.is_empty());
        assert!(worker_responds(removed.port), "the listener is untouched");
    }

    #[test]
    fn tokens_compare_only_when_equal_in_length_and_content() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
        assert!(constant_time_eq(b"", b""));
        let token = generate_token().unwrap();
        assert_eq!(token.len(), 48);
        assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(token, generate_token().unwrap());
    }
}

#[cfg(test)]
mod worker_env_tests {
    use super::*;

    #[test]
    fn workers_get_only_the_variables_the_os_needs() {
        #[cfg(windows)]
        let allowed: Vec<&str> = WORKER_OS_ENV
            .iter()
            .chain(WINDOWS_WORKER_OS_ENV)
            .copied()
            .collect();
        #[cfg(not(windows))]
        let allowed: Vec<&str> = WORKER_OS_ENV.to_vec();

        let env = worker_env();

        assert!(env.iter().all(|(key, _)| allowed.contains(key)));
        assert!(
            env.iter()
                .all(|(key, _)| !matches!(*key, "HOME" | "USER" | "RUST_LOG"))
        );
    }

    /// Without it the worker can't open a socket (os error 10106).
    #[cfg(windows)]
    #[test]
    fn windows_workers_get_system_root() {
        assert!(worker_env().iter().any(|(key, _)| *key == "SystemRoot"));
    }
}
