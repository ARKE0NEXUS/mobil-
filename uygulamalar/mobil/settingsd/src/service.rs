use std::collections::HashMap;
use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::time::Instant;

use mobil_core::attempts::Attempts;
use mobil_core::{device, pin, SERVICE_NAME, SERVICE_PATH};
use zbus::message::Header;

const FIREWALL_UNIT: &str = "mobil-firewall.service";
const UNIX_CHKPWD: &str = "/usr/sbin/unix_chkpwd";
const CHPASSWD: &str = "/usr/sbin/chpasswd";
const SYSTEMCTL: &str = "/usr/bin/systemctl";
const FACTORY_RESET: &str = "/usr/sbin/mobil-factory-reset";

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "io.github.arke0nexus.mobil.Settings.Error")]
enum Error {
    #[zbus(error)]
    ZBus(zbus::Error),
    /// Caller is not a regular device user
    NotAllowed(String),
    WrongPin(String),
    /// Message: seconds until the next attempt
    Blocked(String),
    WeakPin(String),
    Failed(String),
}

type Result<T> = std::result::Result<T, Error>;

struct User {
    uid: u32,
    name: String,
}

#[derive(Default)]
struct Settings {
    attempts: HashMap<u32, Attempts>,
    /// Hashing is slow and logs a failure each time, so the answer is remembered
    factory_pin: HashMap<u32, bool>,
}

// Methods take &mut self: zbus runs them one at a time, so guesses cannot be parallel
#[zbus::interface(name = "io.github.arke0nexus.mobil.Settings")]
impl Settings {
    /// Returns (factory PIN still set, firewall active).
    async fn status(
        &mut self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> Result<(bool, bool)> {
        let user = caller(&header, connection).await?;
        let factory = match self.factory_pin.get(&user.uid) {
            Some(known) => *known,
            None => {
                let known = check_password(&user.name, pin::FACTORY_PIN).map_err(failed)?;
                self.factory_pin.insert(user.uid, known);
                known
            }
        };
        let firewall = succeeds(SYSTEMCTL, &["is-active", "--quiet", FIREWALL_UNIT]);
        Ok((factory, firewall))
    }

    async fn change_pin(
        &mut self,
        current: String,
        new: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> Result<()> {
        let user = caller(&header, connection).await?;
        pin::validate(&new).map_err(|e| Error::WeakPin(format!("{e:?}")))?;
        self.authenticate(&user, &current)?;
        if !feed(CHPASSWD, &[], format!("{}:{new}\n", user.name).as_bytes()).map_err(failed)? {
            return Err(Error::Failed("chpasswd refused the new PIN".into()));
        }
        self.factory_pin.insert(user.uid, false);
        eprintln!("PIN changed for uid {}", user.uid);
        Ok(())
    }

    async fn set_firewall(
        &mut self,
        pin: String,
        enabled: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> Result<()> {
        let user = caller(&header, connection).await?;
        self.authenticate(&user, &pin)?;
        let verb = if enabled { "enable" } else { "disable" };
        if !succeeds(SYSTEMCTL, &[verb, "--now", FIREWALL_UNIT]) {
            return Err(Error::Failed(format!("could not {verb} the firewall")));
        }
        eprintln!("firewall {verb}d by uid {}", user.uid);
        Ok(())
    }

    /// Erases all user data at the next boot and restarts the phone.
    async fn factory_reset(
        &mut self,
        pin: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> Result<()> {
        let user = caller(&header, connection).await?;
        self.authenticate(&user, &pin)?;
        eprintln!("factory reset requested by uid {}", user.uid);
        if !succeeds(FACTORY_RESET, &["--yes"]) {
            return Err(Error::Failed("factory reset could not be scheduled".into()));
        }
        Ok(())
    }
}

impl Settings {
    fn authenticate(&mut self, user: &User, credential: &str) -> Result<()> {
        let attempts = self.attempts.entry(user.uid).or_default();
        let now = Instant::now();
        if let Some(wait) = attempts.wait(now) {
            return Err(Error::Blocked((wait.as_secs() + 1).to_string()));
        }
        if pin::is_plausible_credential(credential)
            && check_password(&user.name, credential).map_err(failed)?
        {
            attempts.succeeded();
            return Ok(());
        }
        attempts.failed(now);
        Err(Error::WrongPin("the current PIN does not match".into()))
    }
}

async fn caller(header: &Header<'_>, connection: &zbus::Connection) -> Result<User> {
    let sender = header
        .sender()
        .ok_or_else(|| Error::NotAllowed("no sender".into()))?;
    let uid = zbus::fdo::DBusProxy::new(connection)
        .await?
        .get_connection_unix_user(sender.clone().into())
        .await
        .map_err(|e| Error::NotAllowed(e.to_string()))?;
    if !(1000..60000).contains(&uid) {
        return Err(Error::NotAllowed("only the device user may do this".into()));
    }
    let passwd = std::fs::read_to_string("/etc/passwd").map_err(failed)?;
    let name =
        device::user_name(&passwd, uid).ok_or_else(|| Error::NotAllowed("unknown user".into()))?;
    Ok(User { uid, name })
}

fn failed(error: io::Error) -> Error {
    Error::Failed(error.to_string())
}

/// Linux-PAM's own helper checks the password against the shadow file.
fn check_password(user: &str, password: &str) -> io::Result<bool> {
    let mut input = password.as_bytes().to_vec();
    input.push(0);
    feed(UNIX_CHKPWD, &[user, "nonull"], &input)
}

/// Runs a program with `input` on stdin; secrets never appear in arguments.
fn feed(program: &str, args: &[&str], input: &[u8]) -> io::Result<bool> {
    let mut child = Command::new(program)
        .args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    let written = child
        .stdin
        .take()
        .map_or(Ok(()), |mut stdin| stdin.write_all(input));
    let status = child.wait()?;
    // A program that rejects early may close the pipe first; its status decides
    match written {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(e),
        _ => Ok(status.success()),
    }
}

fn succeeds(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

pub fn run() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let _connection = zbus::blocking::connection::Builder::system()?
        .serve_at(SERVICE_PATH, Settings::default())?
        .name(SERVICE_NAME)?
        .build()?;
    loop {
        std::thread::park();
    }
}
