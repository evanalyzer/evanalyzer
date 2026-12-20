//! # linux_users
//!
//! Authenticates against the local Linux user database: the password hash
//! comes from `/etc/shadow`, uid, gid and home folder from `/etc/passwd`.
//!
//! Supported hash formats: yescrypt `$y$` (the default on current
//! Debian/Ubuntu/Fedora), sha512-crypt `$6$` and sha256-crypt `$5$`.
//!
//! Reading `/etc/shadow` requires root or membership in the `shadow` group.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::user_management::password::verify_password;
use crate::user_management::{
    AuthenticationStatus, UnixAccount, User, UserManagement, expand_dirs,
};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

/// This machine's system users - configured in `[users.linux]` (see
/// `config::LinuxUsersConfig`).
pub struct LinuxUsers {
    pub shadow_file: PathBuf,
    pub passwd_file: PathBuf,
    pub group_file: PathBuf,
    /// Accounts below this uid can't log in; uid 0 (`root`) never can.
    pub min_uid: u32,
    /// Only members of these groups (primary or listed) can log in; empty:
    /// everyone from `min_uid` on.
    pub allowed_groups: Vec<String>,
    /// Allowed folders of every user without an override (`{home}` = their
    /// home folder).
    pub default_allowed_dirs: Vec<String>,
    /// Allowed folders per username, replacing the default.
    pub overrides: BTreeMap<String, Vec<String>>,
}

impl Default for LinuxUsers {
    fn default() -> Self {
        Self {
            shadow_file: "/etc/shadow".into(),
            passwd_file: "/etc/passwd".into(),
            group_file: "/etc/group".into(),
            min_uid: 1000,
            allowed_groups: Vec::new(),
            default_allowed_dirs: vec!["{home}".into()],
            overrides: BTreeMap::new(),
        }
    }
}

impl UserManagement for LinuxUsers {
    fn login(&self, username: String, password: String) -> AuthenticationStatus {
        // A `:` or newline in the name could never match a real entry, and
        // must not be able to confuse the field splitting.
        if username.is_empty() || username.contains([':', '\n', '\0']) {
            return AuthenticationStatus::PasswordWrong;
        }
        let hash = match find_field(&self.shadow_file, &username, 1) {
            Ok(Some(hash)) => hash,
            Ok(None) => return AuthenticationStatus::PasswordWrong,
            Err(err) => {
                log::error!(
                    "Cannot read {}: {err} (root or the shadow group is required)",
                    self.shadow_file.display()
                );
                return AuthenticationStatus::PasswordWrong;
            }
        };
        if !verify_password(&password, &hash) {
            return AuthenticationStatus::PasswordWrong;
        }
        // The worker runs in the user's home and as their account, so a user
        // without a passwd entry can't get one.
        let entry = match passwd_entry_by_name(&self.passwd_file, &username) {
            Ok(Some(entry)) => entry,
            Ok(None) => {
                log::error!(
                    "{username} has a password in {} but no entry in {} - cannot start a worker without a home folder",
                    self.shadow_file.display(),
                    self.passwd_file.display()
                );
                return AuthenticationStatus::PasswordWrong;
            }
            Err(err) => {
                log::error!("Cannot read {}: {err}", self.passwd_file.display());
                return AuthenticationStatus::PasswordWrong;
            }
        };
        if let Some(reason) = self.refusal(&username, &entry) {
            // The same answer as a wrong password: clients can't probe for
            // system accounts.
            log::warn!("{username} may not log in: {reason}");
            return AuthenticationStatus::PasswordWrong;
        }
        let allowed_dirs = self
            .overrides
            .get(&username)
            .unwrap_or(&self.default_allowed_dirs);
        AuthenticationStatus::Authenticated(User {
            user_id: entry.uid.to_string(),
            allowed_dirs: expand_dirs(allowed_dirs, &entry.home),
            username,
            home: entry.home,
            unix_account: Some(UnixAccount {
                uid: entry.uid,
                gid: entry.gid,
            }),
        })
    }
}

impl LinuxUsers {
    /// Why the account `username` (password already right) may not log in:
    /// `root`, a system account, not in an allowed group.
    fn refusal(&self, username: &str, entry: &PasswdEntry) -> Option<String> {
        if entry.uid == 0 {
            return Some("root never logs in".into());
        }
        if entry.uid < self.min_uid {
            return Some(format!(
                "uid {} is below users.linux.min_uid = {}",
                entry.uid, self.min_uid
            ));
        }
        if self.allowed_groups.is_empty() {
            return None;
        }
        match in_any_group(&self.group_file, username, entry.gid, &self.allowed_groups) {
            Ok(true) => None,
            Ok(false) => Some(format!(
                "not in users.linux.allowed_groups ({})",
                self.allowed_groups.join(", ")
            )),
            Err(err) => Some(format!("cannot read {}: {err}", self.group_file.display())),
        }
    }
}

/// Whether the account `username` with primary group `gid` belongs to one
/// of `groups`, per the group file (`name:x:gid:member,member`).
fn in_any_group(path: &Path, username: &str, gid: u32, groups: &[String]) -> std::io::Result<bool> {
    let reader = BufReader::new(File::open(path)?);
    for line in reader.lines() {
        let line = line?;
        let fields: Vec<&str> = line.split(':').collect();
        if line.starts_with('#') || fields.len() < 4 || !groups.iter().any(|g| g == fields[0]) {
            continue;
        }
        if fields[2].parse::<u32>().is_ok_and(|g| g == gid)
            || fields[3].split(',').any(|member| member.trim() == username)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Returns field `index` of the `:`-separated line whose first field is
/// `username` (the format shared by `/etc/passwd` and `/etc/shadow`).
fn find_field(path: &Path, username: &str, index: usize) -> std::io::Result<Option<String>> {
    let reader = BufReader::new(File::open(path)?);
    for line in reader.lines() {
        let line = line?;
        if line.starts_with('#') {
            continue;
        }
        let mut fields = line.split(':');
        if fields.next() == Some(username) {
            return Ok(fields.nth(index - 1).map(str::to_owned));
        }
    }
    Ok(None)
}

/// One `/etc/passwd` line (`name:x:uid:gid:gecos:home:shell`), the parts
/// the server needs.
pub(crate) struct PasswdEntry {
    pub uid: u32,
    pub gid: u32,
    pub home: PathBuf,
}

/// The `/etc/passwd` entry of `username`.
fn passwd_entry_by_name(path: &Path, username: &str) -> std::io::Result<Option<PasswdEntry>> {
    passwd_entry(path, |fields| fields[0] == username)
}

/// The `/etc/passwd` entry of the account with `uid`.
pub(crate) fn passwd_entry_by_uid(path: &Path, uid: u32) -> std::io::Result<Option<PasswdEntry>> {
    let uid = uid.to_string();
    passwd_entry(path, |fields| fields[2] == uid)
}

/// The first well-formed `/etc/passwd` entry whose fields match `select`.
fn passwd_entry(
    path: &Path,
    select: impl Fn(&[&str]) -> bool,
) -> std::io::Result<Option<PasswdEntry>> {
    let reader = BufReader::new(File::open(path)?);
    for line in reader.lines() {
        let line = line?;
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() < 6 || !select(&fields) {
            continue;
        }
        let (Ok(uid), Ok(gid)) = (fields[2].parse(), fields[3].parse()) else {
            return Ok(None);
        };
        return Ok(Some(PasswdEntry {
            uid,
            gid,
            home: fields[5].into(),
        }));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// `openssl passwd -6 -salt saltsalt 'correct horse'`
    const SHA512_HASH: &str = "$6$saltsalt$hRM5XZ86KXEw9UOmjigeVqFgULtFB2sgpC9lXQDfMib3Zgw7mEiUvBJI2EplzfAqxL5Vvwp2scFtv/uamSo5z0";

    /// yescrypt (the Debian/Ubuntu default) of `hunter2`.
    const YESCRYPT_HASH: &str =
        "$y$j9T$XVkLXR1yKbZGmWnO4Pq0L/$TLTKX2zOmyJD0n2OXwEiH71iPNpxklwvG4TNfrcqziA";

    /// `openssl passwd -5 -salt saltsalt 'correct horse'`
    const SHA256_HASH: &str = "$5$saltsalt$myjXcpMpE2Ofk7fj9hqyNYSn6lmWG4Mqnjx.KIRRr4/";

    struct Fixture {
        _dir: tempfile::TempDir,
        users: LinuxUsers,
    }

    fn fixture(shadow: &str, passwd: &str) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let shadow_file = dir.path().join("shadow");
        let passwd_file = dir.path().join("passwd");
        File::create(&shadow_file)
            .unwrap()
            .write_all(shadow.as_bytes())
            .unwrap();
        File::create(&passwd_file)
            .unwrap()
            .write_all(passwd.as_bytes())
            .unwrap();
        Fixture {
            _dir: dir,
            users: LinuxUsers {
                shadow_file,
                passwd_file,
                ..LinuxUsers::default()
            },
        }
    }

    fn standard() -> Fixture {
        fixture(
            &format!(
                "root:*:19000:0:99999:7:::\n\
                 alice:{SHA512_HASH}:19000:0:99999:7:::\n\
                 bob:{YESCRYPT_HASH}:19000:0:99999:7:::\n\
                 carol:{SHA256_HASH}:19000:0:99999:7:::\n\
                 legacy:$1$saltsalt$abcdefghijklmnopqrstuv:19000:0:99999:7:::\n\
                 locked:!{SHA512_HASH}:19000:0:99999:7:::\n\
                 nopass::19000:0:99999:7:::\n\
                 nohome:{SHA512_HASH}:19000:0:99999:7:::\n"
            ),
            "root:x:0:0:root:/root:/bin/bash\n\
             alice:x:1000:1000:Alice:/home/alice:/bin/bash\n\
             bob:x:1001:1002:Bob:/srv/bob:/bin/bash\n\
             carol:x:1003:1003:Carol:/home/carol:/bin/bash\n",
        )
    }

    fn login(f: &Fixture, user: &str, password: &str) -> AuthenticationStatus {
        f.users.login(user.into(), password.into())
    }

    #[test]
    fn correct_sha512_password_authenticates_with_uid() {
        let f = standard();
        match login(&f, "alice", "correct horse") {
            AuthenticationStatus::Authenticated(user) => {
                assert_eq!(user.username, "alice");
                assert_eq!(user.user_id, "1000");
            }
            _ => panic!("expected authentication"),
        }
    }

    #[test]
    fn the_user_s_home_comes_from_passwd_and_is_the_only_allowed_folder() {
        let f = standard();
        let AuthenticationStatus::Authenticated(user) = login(&f, "bob", "hunter2") else {
            panic!("expected authentication");
        };

        assert_eq!(user.home, PathBuf::from("/srv/bob"));
        assert_eq!(user.allowed_dirs, [PathBuf::from("/srv/bob")]);
        let account = user.unix_account.expect("a unix account");
        assert_eq!((account.uid, account.gid), (1001, 1002));
    }

    #[test]
    fn an_override_replaces_the_default_allowed_folders_for_one_user() {
        let mut f = standard();
        f.users.default_allowed_dirs = vec!["{home}".into(), "/data/shared".into()];
        f.users
            .overrides
            .insert("bob".into(), vec!["{home}/work".into()]);

        let allowed = |name, password| match login(&f, name, password) {
            AuthenticationStatus::Authenticated(user) => user.allowed_dirs,
            _ => panic!("expected authentication"),
        };

        assert_eq!(
            allowed("alice", "correct horse"),
            [PathBuf::from("/home/alice"), PathBuf::from("/data/shared")]
        );
        assert_eq!(allowed("bob", "hunter2"), [PathBuf::from("/srv/bob/work")]);
    }

    /// `root` and system accounts (below `min_uid`) don't log in even with
    /// the right password; the answer is the same as for a wrong one.
    #[test]
    fn root_and_system_accounts_never_log_in() {
        let mut f = fixture(
            &format!(
                "root:{SHA512_HASH}:19000:0:99999:7:::\n\
                 backup:{SHA512_HASH}:19000:0:99999:7:::\n\
                 alice:{SHA512_HASH}:19000:0:99999:7:::\n"
            ),
            "root:x:0:0:root:/root:/bin/bash\n\
             backup:x:34:34:backup:/var/backups:/bin/sh\n\
             alice:x:1000:1000:Alice:/home/alice:/bin/bash\n",
        );
        let logs_in = |f: &Fixture, name| {
            matches!(
                login(f, name, "correct horse"),
                AuthenticationStatus::Authenticated(_)
            )
        };
        assert!(!logs_in(&f, "root"));
        assert!(!logs_in(&f, "backup"));
        assert!(logs_in(&f, "alice"));
        // A lower limit lets system accounts in - never root.
        f.users.min_uid = 0;
        assert!(logs_in(&f, "backup"));
        assert!(!logs_in(&f, "root"));
    }

    /// With `allowed_groups`, only their members log in: by primary group
    /// or listed in the group file.
    #[test]
    fn only_members_of_the_allowed_groups_log_in() {
        let mut f = fixture(
            &format!(
                "alice:{SHA512_HASH}:19000:0:99999:7:::\n\
                 bob:{SHA512_HASH}:19000:0:99999:7:::\n\
                 carol:{SHA512_HASH}:19000:0:99999:7:::\n"
            ),
            "alice:x:1000:1000:Alice:/home/alice:/bin/bash\n\
             bob:x:1001:1001:Bob:/home/bob:/bin/bash\n\
             carol:x:1002:2000:Carol:/home/carol:/bin/bash\n",
        );
        let group_file = f._dir.path().join("group");
        std::fs::write(
            &group_file,
            "alice:x:1000:\nbob:x:1001:\nlab:x:2000:alice,dave\nlabadmin:x:2001:bob\n",
        )
        .unwrap();
        f.users.group_file = group_file;
        f.users.allowed_groups = vec!["lab".into()];
        let logs_in = |f: &Fixture, name| {
            matches!(
                login(f, name, "correct horse"),
                AuthenticationStatus::Authenticated(_)
            )
        };
        assert!(logs_in(&f, "alice"), "listed member");
        assert!(logs_in(&f, "carol"), "primary group");
        assert!(!logs_in(&f, "bob"), "only in labadmin");
        f.users.group_file = f._dir.path().join("missing");
        assert!(
            !logs_in(&f, "alice"),
            "an unreadable group file lets no one in"
        );
    }

    #[test]
    fn a_user_without_a_passwd_entry_gets_no_session() {
        // Correct password, but no home folder to run a worker in.
        let f = standard();
        assert!(matches!(
            login(&f, "nohome", "correct horse"),
            AuthenticationStatus::PasswordWrong
        ));
    }

    #[test]
    fn a_passwd_entry_can_be_found_by_uid() {
        let f = standard();
        let entry = passwd_entry_by_uid(&f.users.passwd_file, 1003)
            .unwrap()
            .expect("carol's entry");
        assert_eq!(entry.home, PathBuf::from("/home/carol"));
        assert!(
            passwd_entry_by_uid(&f.users.passwd_file, 4242)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn yescrypt_hash_is_supported() {
        let f = standard();
        match login(&f, "bob", "hunter2") {
            AuthenticationStatus::Authenticated(user) => assert_eq!(user.user_id, "1001"),
            _ => panic!("expected authentication"),
        }
        assert!(matches!(
            login(&f, "bob", "hunter3"),
            AuthenticationStatus::PasswordWrong
        ));
    }

    #[test]
    fn sha256_hash_is_supported() {
        let f = standard();
        assert!(matches!(
            login(&f, "carol", "correct horse"),
            AuthenticationStatus::Authenticated(_)
        ));
        assert!(matches!(
            login(&f, "carol", "wrong"),
            AuthenticationStatus::PasswordWrong
        ));
    }

    #[test]
    fn unsupported_hash_format_is_rejected() {
        let f = standard();
        assert!(matches!(
            login(&f, "legacy", "anything"),
            AuthenticationStatus::PasswordWrong
        ));
    }

    #[test]
    fn wrong_password_is_rejected() {
        let f = standard();
        assert!(matches!(
            login(&f, "alice", "correct horse "),
            AuthenticationStatus::PasswordWrong
        ));
        assert!(matches!(
            login(&f, "alice", ""),
            AuthenticationStatus::PasswordWrong
        ));
    }

    #[test]
    fn unknown_user_is_reported() {
        let f = standard();
        assert!(matches!(
            login(&f, "mallory", "x"),
            AuthenticationStatus::PasswordWrong
        ));
        assert!(matches!(
            login(&f, "", ""),
            AuthenticationStatus::PasswordWrong
        ));
        assert!(matches!(
            login(&f, "alice:x", "correct horse"),
            AuthenticationStatus::PasswordWrong
        ));
    }

    #[test]
    fn locked_disabled_and_empty_accounts_never_authenticate() {
        let f = standard();
        assert!(matches!(
            login(&f, "locked", "correct horse"),
            AuthenticationStatus::PasswordWrong
        ));
        assert!(matches!(
            login(&f, "root", "*"),
            AuthenticationStatus::PasswordWrong
        ));
        assert!(matches!(
            login(&f, "nopass", ""),
            AuthenticationStatus::PasswordWrong
        ));
    }

    #[test]
    fn password_with_nul_byte_is_rejected() {
        let f = standard();
        assert!(matches!(
            login(&f, "alice", "correct\0horse"),
            AuthenticationStatus::PasswordWrong
        ));
    }

    #[test]
    fn unreadable_shadow_file_rejects_login() {
        let users = LinuxUsers {
            shadow_file: "/nonexistent/shadow".into(),
            passwd_file: "/nonexistent/passwd".into(),
            ..LinuxUsers::default()
        };
        assert!(matches!(
            users.login("alice".into(), "correct horse".into()),
            AuthenticationStatus::PasswordWrong
        ));
    }

    #[test]
    fn comment_lines_in_the_shadow_file_are_skipped() {
        let f = fixture(
            &format!("# alice:{SHA512_HASH}:comment\nalice:{SHA512_HASH}:19000:0:99999:7:::\n"),
            "alice:x:1000:1000:Alice:/home/alice:/bin/bash\n",
        );
        assert!(matches!(
            login(&f, "alice", "correct horse"),
            AuthenticationStatus::Authenticated(_)
        ));
        // A name that only appears commented out is unknown.
        let f = fixture(
            &format!("#alice:{SHA512_HASH}:19000:0:99999:7:::\n"),
            "alice:x:1000:1000:Alice:/home/alice:/bin/bash\n",
        );
        assert!(matches!(
            login(&f, "alice", "correct horse"),
            AuthenticationStatus::PasswordWrong
        ));
    }

    #[test]
    fn an_unreadable_passwd_file_rejects_a_correct_password() {
        let f = standard();
        std::fs::remove_file(&f.users.passwd_file).unwrap();
        assert!(matches!(
            login(&f, "alice", "correct horse"),
            AuthenticationStatus::PasswordWrong
        ));
    }

    #[test]
    fn a_passwd_entry_with_a_broken_uid_is_no_entry() {
        let f = fixture(
            &format!("alice:{SHA512_HASH}:19000:0:99999:7:::\n"),
            "alice:x:not-a-number:1000:Alice:/home/alice:/bin/bash\n",
        );
        assert!(matches!(
            login(&f, "alice", "correct horse"),
            AuthenticationStatus::PasswordWrong
        ));
        assert!(
            passwd_entry_by_name(&f.users.passwd_file, "alice")
                .unwrap()
                .is_none()
        );
        // Lines with too few fields are skipped, the next one counts.
        let f = fixture(
            "",
            "alice:x:1000\nalice:x:1000:1001:Alice:/home/alice:/bin/bash\n",
        );
        let entry = passwd_entry_by_name(&f.users.passwd_file, "alice")
            .unwrap()
            .unwrap();
        assert_eq!((entry.uid, entry.gid), (1000, 1001));
        assert_eq!(entry.home, PathBuf::from("/home/alice"));
    }
}
