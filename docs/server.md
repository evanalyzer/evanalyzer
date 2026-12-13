# EVAnalyzer server

`evanalyzer server` lets EVAnalyzer clients on other machines log in and
work on this machine: projects, images and results are read and written
here, and the analysis runs here. Each logged-in user gets their own
`evanalyzer worker` process, confined to the folders that user may use.

```sh
evanalyzer server --config /etc/evanalyzer/server.toml
```

Clients connect with
`evanalyzer --remote wss://<host>:7400 --user <name> --remote-fingerprint <SHA256>`
(see [Encryption](#encryption-tls) for the fingerprint).

## Where settings come from

Each setting is taken from the first of these that sets it:

1. command-line arguments: `--listen`, `--data-dir`, `--log-level`;
2. the `--config` file (TOML);
3. the built-in defaults.

The server reads no environment variables and no config file unless you
pass `--config`. It reads the files once at startup, so restart it after
editing them.

| File | What it is |
|---|---|
| [`server.toml`](server.toml) | Every setting with its default and an explanation. Copy it and keep the lines you change. |
| [`server-users.toml`](server-users.toml) | Example users file for `users.source = "file"`. |
| `crates/server/src/config.rs` | The reference: each setting is documented on its field. |

Unknown or misspelled keys and impossible values (a relative home folder, an
unsupported password format, …) stop the server at startup with an error
that names the key. The server's tests parse both example files, so the
examples always match the code.

## Where things are stored

Everything the server creates is in one folder, `data_dir` (`--data-dir`):

```
<data_dir>/              /var/lib/evanalyzer        as a system service (root, Linux)
                         ~/.evanalyzer/server       otherwise, Linux
                         ~/evanalyzer/server        otherwise, macOS and Windows
├── tls/                 self-signed certificate and key - back it up, or
│                        clients have to trust a new fingerprint
├── sessions.json        the running workers
└── single-user/         the single user's default home
```

Files you write yourself are not in this folder. The server reads them from
the path you give it, so you can keep them anywhere (`/etc/evanalyzer/` is the
usual place):

| File | Path given by |
|---|---|
| server config | `evanalyzer server --config /etc/evanalyzer/server.toml` |
| users file (optional) | `[users.file] path = "..."` in the server config |
| your own TLS certificate and key (optional) | `[tls] cert = "..."` and `key = "..."` in the server config |

Each user's settings and
templates are in the EVAnalyzer folder in their home - the same layout the
desktop app uses on the user's own machine:

```
<home>/.evanalyzer/      Linux (evanalyzer/ on macOS and Windows)
├── settings.json        app settings, incl. pinned server fingerprints
├── trust.json           the export scripts the user allowed to run
├── templates/           the user's templates and modules
├── logs/crash.log
└── cache/gpu/           prepared AI code for the GPU; can be deleted
```

## Users

`[users] source` chooses where accounts come from:

| `source` | Accounts | Home folder | Worker runs as |
|---|---|---|---|
| `single` (default) | One account in `[users.single]`: `admin`, with a random password made up at every start and printed to the console unless `users.single.password` is set | `users.single.home`, default: a folder of its own, `<data_dir>/single-user` | the server's account |
| `linux` | This machine's system users, checked against `/etc/shadow`. The server needs root or membership in the `shadow` group. `root` and accounts below `users.linux.min_uid` (default 1000, the system accounts) can't log in; `users.linux.allowed_groups` limits it to members of those groups. | from `/etc/passwd` | the user's own account, if the server runs as root |
| `file` | The `[[user]]` entries of a separate users file, `[users.file] path`. No system accounts needed. | `home` of each entry | the server's account |

### Allowed folders

A worker can read and write only its user's *allowed folders* and the
user's EVAnalyzer folder, which holds settings and templates. The
templates bundled with the program can be read, not changed - every user
shares them. The allowed
folders come from:

- the account's own `allowed_dirs`: `users.single.allowed_dirs`, an
  `allowed_dirs` in the users file, or `[users.linux.overrides.<name>]`;
- otherwise `users.default_allowed_dirs`, which defaults to `["{home}"]`.

`{home}` stands for the user's home folder. For example, this gives
everyone their home plus a shared data folder:

```toml
[users]
default_allowed_dirs = ["{home}", "/data/microscopy"]
```

### Passwords

Create a password entry with EVAnalyzer itself:

```sh
evanalyzer hash-password            # asks twice, hidden; prints the hash
echo 'PASSWORD' | evanalyzer hash-password    # for scripts
```

It prints an Argon2id hash with a random salt and the OWASP-recommended
cost. Use it as the value of `password = "..."`. The config and users file
also accept hashes made with other tools:

| Format | Looks like | Generate with |
|---|---|---|
| Argon2id (recommended) | `$argon2id$v=19$m=…` | `evanalyzer hash-password` |
| bcrypt | `$2b$12$…` (also `$2a$`, `$2y$`) | `htpasswd -nbBC 12 "" 'PASSWORD' \| cut -d: -f2` (package `apache2-utils`) |
| yescrypt | `$y$…` | `mkpasswd -m yescrypt` (package `whois`) |
| sha512-crypt / sha256-crypt | `$6$…` / `$5$…` | `openssl passwd -6` |
| plain text | `plain:PASSWORD` | testing only: the server warns at startup |

Argon2i and Argon2d (`$argon2i$`, `$argon2d$`) are accepted too. Plain
text requires the `plain:` prefix, so a mistyped hash is rejected and can't
be mistaken for the password itself.

Anyone who can read the hashes can try to crack them offline, so make the
files readable only by the server's account:

```sh
chmod 600 /etc/evanalyzer/server.toml /etc/evanalyzer/users.toml
```

The server warns at startup if other accounts can read the users file.

## Encryption (TLS)

Connections between clients and the server are encrypted by default
(`wss://`). Workers listen on `127.0.0.1` only and are reached unencrypted.

**Without any setup** the server creates a self-signed certificate on first
start (in `<data_dir>/tls`) and logs its fingerprint at every start:

```
Clients connect with wss:// - certificate fingerprint 1E:0F:D0:…:23:5D
```

Give that fingerprint to your users. They pass it once per connection with
`--remote-fingerprint`; the client then trusts exactly this certificate.
Without it, the client refuses to connect and prints the fingerprint it was
shown, so users can compare it with yours. If the fingerprint differs from
the expected one, the client refuses as well: either the certificate was
replaced (deleted `<data_dir>/tls`, new `cert`) or someone is intercepting
the connection. Keep `<data_dir>/tls` (include it in backups) and
the fingerprint stays the same.

For tests or a network you fully trust, clients can skip the check with
`--no-tls-verification`: still encrypted, but anyone in between could pose
as the server and read the password. The client logs a warning and its
status bar shows "server not verified".

**With a certificate from a public authority** (e.g. Let's Encrypt) set
`tls.cert` and `tls.key`. Clients connecting by that host name need no
fingerprint. A certificate from your organisation's own CA works too, with
the fingerprint, like a self-signed one.

**Without encryption**: `tls.enabled = false`, and clients use `ws://`. Only
for a server behind something that encrypts already (reverse proxy, VPN, SSH
tunnel) or for tests on one machine - the server warns when it listens on
the network without TLS, and the client's status bar shows "unencrypted".

## Workers

The server starts one worker per user and configures it with arguments
only:

```
evanalyzer worker --listen 127.0.0.1:<port> --token <token> \
    --home <user home> --root <allowed folder>... --log-level <log_level> \
    --idle-timeout <workers.idle_timeout_minutes> \
    [--ai-devices <workers.ai_devices>] [--gpu-slots <workers.gpu_slots>] \
    [--max-threads <workers.max_threads>] [--max-ram <workers.max_ram_mb>]
```

`max_threads` and `max_ram_mb` are each worker's - one per logged-in user -
not the server's in total.

Its working directory is the user's home, and its environment is cleared
except for what the OS and the terminal need (`PATH`, `TERM`, `NO_COLOR`; on
Windows also `SystemRoot`, `windir`, `SystemDrive`, `TEMP`, `TMP`). Every
login of the same user - a second window, the CLI, a reconnect - lands on
the same worker.

**Lifetime.** A worker keeps running when its client disconnects or logs
out, and when the server restarts (the server finds it again through
`<data_dir>/sessions.json`; after a reboot the workers are gone and users
log in again). It stops by itself once no client has been connected and
no analysis has run for `workers.idle_timeout_minutes` (default 2 h).

**Analyses run in the background.** An analysis belongs to the worker, not
to the connection that started it: closing the window (EVAnalyzer asks
first), a dropped network or a laptop going to sleep don't stop it. The
next time the user connects, the GUI follows it again silently and reports
analyses that ended in the meantime; on the command line `evanalyzer cli
jobs list` lists them and `evanalyzer cli jobs attach` follows the running one. Each
user runs one analysis at a time - a second one is refused until the first
has finished. A classifier training survives a disconnect too: the worker
saves the model into the project's `models` folder itself. Previews and
exports stop with their connection.

**Reconnecting.** When the connection drops, the GUI reconnects by itself
(after 2, 5, 10, then every 30 s, or at once with "Reconnect now") - with
the session it logged in with, no password needed, as long as the user's
worker runs. Open images and results carry on.

**Incomplete results.** The results database records how its analysis
ended. One that was cancelled, failed or interrupted (crash, killed worker)
shows a warning in the results window and in `evanalyzer cli results view`.

## Limits

`[limits]` protects the machine from more work than it can do (not set: no
limit):

- `max_workers`: users working at the same time. A login that would start
  one more worker is refused with "try again later"; users whose worker is
  running can always log in.
- `max_connections`: logged-in client connections, all users together.
  Further logins are refused with "try again later".
- `max_pending_logins` (default 32): connections that aren't logged in
  yet. Each has 10 s to log in and may send at most 64 KiB until then;
  further connections are refused, so connections that never log in can't
  use up the server.
- `[workers] max_job_minutes`: an analysis running longer is cancelled
  (default: no limit). Scripts stop as soon as their analysis is
  cancelled.
- `[workers] allow_scripts` (default `false`): exports may run their R /
  Python scripts (docs/exports.md) in the user's worker, as the user's
  account - code that comes with a project. `rscript` / `python` set the
  interpreters (default: from the workers' PATH). Without it, an export's
  tables and images are written and its scripts skipped.

After 5 wrong passwords (or unknown sessions) from one address, its next
tries are refused without checking the password: 1 s, then 2, 4, ... up to
5 minutes. A successful login or 15 quiet minutes start over. IPv6
addresses count per /64 network.

## Example: a lab server with its own accounts

`/etc/evanalyzer/server.toml`:

```toml
listen = "0.0.0.0:7400"
log_level = "info"

[users]
source = "file"
default_allowed_dirs = ["{home}", "/data/microscopy"]

[users.file]
path = "/etc/evanalyzer/users.toml"
```

`/etc/evanalyzer/users.toml` (`chmod 600`):

```toml
[[user]]
id = "1"                       # stable - change the name, never the id
name = "alice"
password = "$argon2id$v=19$m=19456,t=2,p=1$…"
home = "/srv/evanalyzer/alice"

[[user]]
id = "2"
name = "bob"
password = "$2b$12$…"
home = "/srv/evanalyzer/bob"
allowed_dirs = ["{home}"]      # bob doesn't get /data/microscopy
```
