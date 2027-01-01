use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::ValueEnum;
use isideload::anisette::remote_v3::{DEFAULT_ANISETTE_V3_URL, RemoteV3AnisetteProvider};
use isideload::auth::apple_account::{TwoFactorCallbackParams, TwoFactorCallbackResponse};
use isideload::auth::builder::AppleAccountBuilder;
use isideload::dev::certificates::DevelopmentCertificate;
use isideload::dev::developer_session::DeveloperSession;
use isideload::dev::teams::DeveloperTeam;
use isideload::sideload::SideloaderBuilder;
use isideload::sideload::TeamSelection;
use isideload::sideload::builder::{
    ExtensionsBehavior, ExtensionsBehaviorSelection, MaxCertsBehavior,
};
use isideload::util::callbacks::ExtensionsBehaviorCallbackBox;
use isideload::util::fs_storage::FsStorage;
use isideload::util::keyring_storage::KeyringStorage;
use isideload::util::storage::SideloadingStorage;
use rootcause::{Report, report};

use crate::device::{AttachedDevice, provider_for_udid};

const KEYRING_SERVICE: &str = "scoria-sideload";
const KEYCHAIN_LAST_EMAIL_ACCOUNT: &str = "apple_id_email";
const KEYCHAIN_PASSWORD_PREFIX: &str = "apple_id_password:";

#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
pub enum ExtensionMode {
    ReuseMain,
    RegisterAll,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
pub enum MaxCertsMode {
    Prompt,
    Revoke,
    Error,
}

pub struct InstallConfig {
    pub ipa: PathBuf,
    pub device: AttachedDevice,
    pub email: Option<String>,
    pub password_stdin: bool,
    pub prompt_credentials: bool,
    pub no_save_credentials: bool,
    pub anisette_url: String,
    pub machine_name: String,
    pub extensions: ExtensionMode,
    pub max_certs: MaxCertsMode,
    pub no_keyring: bool,
}

pub fn default_machine_name() -> String {
    for var in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    // `hostname` is an OS utility rather than a vault-controlled command.
    #[allow(clippy::disallowed_methods)]
    if let Ok(output) = std::process::Command::new("hostname").output()
        && output.status.success()
    {
        let host = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !host.is_empty() {
            return host.split('.').next().unwrap_or(&host).to_string();
        }
    }
    "scoria-sideload".to_string()
}

pub fn fs_storage_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(dir).join(KEYRING_SERVICE);
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join(KEYRING_SERVICE);
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join(KEYRING_SERVICE);
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join(KEYRING_SERVICE);
        }
    }
    PathBuf::from(".scoria-sideload-state")
}

pub fn open_storage(no_keyring: bool) -> Result<Box<dyn SideloadingStorage>> {
    if !no_keyring && probe_keyring_available() {
        return Ok(Box::new(KeyringStorage::new(KEYRING_SERVICE.to_string())));
    }

    let dir = fs_storage_dir();
    std::fs::create_dir_all(&dir).with_context(|| {
        format!(
            "Failed to create sideload state directory {}",
            dir.display()
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok(Box::new(FsStorage::new(dir)))
}

fn probe_keyring_available() -> bool {
    let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, "availability_probe") else {
        return false;
    };
    match entry.get_password() {
        Ok(_) => true,
        Err(keyring::Error::NoEntry) => {
            entry.set_password("ok").is_ok() && entry.get_password().is_ok()
        }
        Err(_) => false,
    }
}

pub fn redact_email(email: &str) -> String {
    match email.split_once('@') {
        Some((local, domain)) if local.chars().count() > 2 => {
            let first = local.chars().next().unwrap_or('*');
            let last = local.chars().last().unwrap_or('*');
            format!("{first}***{last}@{domain}")
        }
        Some((local, domain)) => {
            let first = local.chars().next().unwrap_or('*');
            format!("{first}***@{domain}")
        }
        None => "***".to_string(),
    }
}

fn prompt_line(prompt: &str) -> Result<String> {
    let mut stderr = io::stderr();
    write!(stderr, "{prompt}")?;
    stderr.flush()?;
    let mut line = String::new();
    io::stdin()
        .read_line(&mut line)
        .context("Failed to read input line")?;
    Ok(line.trim().to_string())
}

pub fn saved_password_account(email: &str) -> String {
    format!(
        "{}{}",
        KEYCHAIN_PASSWORD_PREFIX,
        email.trim().to_ascii_lowercase()
    )
}

fn read_keyring_secret(account: &str) -> Option<String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, account).ok()?;
    match entry.get_password() {
        Ok(value) if !value.is_empty() => Some(value),
        _ => None,
    }
}

fn write_keyring_secret(account: &str, secret: &str) -> Result<()> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, account)
        .map_err(|e| anyhow::anyhow!("Failed to open credential store entry: {e}"))?;
    entry
        .set_password(secret)
        .map_err(|e| anyhow::anyhow!("Failed to store entry in OS credential store: {e}"))?;
    Ok(())
}

fn delete_keyring_secret(account: &str) -> Result<bool> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, account)
        .map_err(|e| anyhow::anyhow!("Failed to open credential store entry: {e}"))?;
    match entry.delete_credential() {
        Ok(()) => Ok(true),
        Err(keyring::Error::NoEntry) => Ok(false),
        Err(e) => Err(anyhow::anyhow!(
            "Failed to delete entry from OS credential store: {e}"
        )),
    }
}

pub fn save_apple_credentials(email: &str, password: &str) -> Result<()> {
    let trimmed_email = email.trim();
    if trimmed_email.is_empty() || password.is_empty() {
        return Ok(());
    }
    write_keyring_secret(KEYCHAIN_LAST_EMAIL_ACCOUNT, trimmed_email)?;
    write_keyring_secret(&saved_password_account(trimmed_email), password)?;
    Ok(())
}

pub fn forget_apple_credentials(email: Option<&str>) -> Result<()> {
    let mut removed_any = false;
    if let Some(target_email) = email.map(str::trim).filter(|s| !s.is_empty()) {
        if delete_keyring_secret(&saved_password_account(target_email))? {
            removed_any = true;
        }
        if read_keyring_secret(KEYCHAIN_LAST_EMAIL_ACCOUNT)
            .is_some_and(|saved| saved.eq_ignore_ascii_case(target_email))
            && delete_keyring_secret(KEYCHAIN_LAST_EMAIL_ACCOUNT)?
        {
            removed_any = true;
        }
    } else {
        if let Some(last_email) = read_keyring_secret(KEYCHAIN_LAST_EMAIL_ACCOUNT)
            && delete_keyring_secret(&saved_password_account(&last_email))?
        {
            removed_any = true;
        }
        if delete_keyring_secret(KEYCHAIN_LAST_EMAIL_ACCOUNT)? {
            removed_any = true;
        }
    }

    if removed_any {
        eprintln!("Removed saved Apple ID credentials from OS credential store.");
    } else {
        eprintln!("No saved Apple ID credentials found in OS credential store.");
    }
    Ok(())
}

struct ResolvedCredentials {
    email: String,
    password: String,
    from_keyring: bool,
}

fn resolve_credentials(
    email_arg: Option<String>,
    password_stdin: bool,
    prompt_credentials: bool,
    no_keyring: bool,
) -> Result<ResolvedCredentials> {
    let email = if let Some(v) = email_arg.filter(|s| !s.trim().is_empty()).or_else(|| {
        std::env::var("SCORIA_APPLE_ID")
            .ok()
            .filter(|s| !s.trim().is_empty())
    }) {
        v.trim().to_string()
    } else if !prompt_credentials
        && !no_keyring
        && let Some(saved_email) = read_keyring_secret(KEYCHAIN_LAST_EMAIL_ACCOUNT)
    {
        saved_email.trim().to_string()
    } else {
        let entered = prompt_line("Apple ID email: ")?;
        if entered.is_empty() {
            bail!("Apple ID email is required");
        }
        entered
    };

    if password_stdin {
        let mut line = String::new();
        anyhow::Context::context(
            io::stdin().lock().read_line(&mut line),
            "Failed to read Apple ID password from stdin",
        )?;
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]).to_string();
        if trimmed.is_empty() {
            bail!("Empty Apple ID password received on stdin");
        }
        return Ok(ResolvedCredentials {
            email,
            password: trimmed,
            from_keyring: false,
        });
    }

    if let Ok(env_pw) = std::env::var("SCORIA_APPLE_PASSWORD")
        && !env_pw.is_empty()
    {
        return Ok(ResolvedCredentials {
            email,
            password: env_pw,
            from_keyring: false,
        });
    }

    if !prompt_credentials
        && !no_keyring
        && let Some(saved_pw) = read_keyring_secret(&saved_password_account(&email))
    {
        eprintln!(
            "Using saved Apple ID credentials for {} from OS credential store.",
            redact_email(&email)
        );
        return Ok(ResolvedCredentials {
            email,
            password: saved_pw,
            from_keyring: true,
        });
    }

    let prompt = format!("Apple ID password ({}): ", redact_email(&email));
    let entered = anyhow::Context::context(
        rpassword::prompt_password(prompt),
        "Failed to read Apple ID password",
    )?;
    if entered.is_empty() {
        bail!("Apple ID password cannot be empty");
    }

    Ok(ResolvedCredentials {
        email,
        password: entered,
        from_keyring: false,
    })
}

#[allow(clippy::ptr_arg)] // TeamSelection::PromptOnce expects fn(&Vec<DeveloperTeam>) -> Option<String>
fn interactive_team_select(teams: &Vec<DeveloperTeam>) -> Option<String> {
    eprintln!("Multiple Apple Developer teams found:");
    for (idx, team) in teams.iter().enumerate() {
        eprintln!(
            "  [{}] {} ({})",
            idx + 1,
            team.name.as_deref().unwrap_or("<unnamed>"),
            team.team_id
        );
    }
    let choice = prompt_line("Select team number [1]: ").ok()?;
    let index = if choice.is_empty() {
        0
    } else {
        choice.parse::<usize>().ok()?.checked_sub(1)?
    };
    teams.get(index).map(|t| t.team_id.clone())
}

async fn handle_two_factor(
    params: TwoFactorCallbackParams,
) -> std::result::Result<TwoFactorCallbackResponse, Report> {
    if let Some(err) = &params.last_error {
        eprintln!("Two-factor authentication message: {err}");
    }

    if params.unknown {
        eprintln!("Two-factor authentication required:");
        eprintln!("  - Enter a 6-digit verification code directly, or:");
        eprintln!("  - Type 'push' to send a code to your trusted Apple devices");
        for (idx, num) in params.numbers.iter().enumerate() {
            eprintln!(
                "  - Type 'sms {}' for SMS to {} (ending in {})",
                idx + 1,
                num.number_with_dial_code,
                num.last_two_digits
            );
        }
        eprintln!("  - Type 'abort' to cancel");
        let input = prompt_line("2FA action or code: ").map_err(|e| report!("{e}"))?;
        if input.eq_ignore_ascii_case("abort") {
            return Ok(TwoFactorCallbackResponse::Abort);
        }
        if input.eq_ignore_ascii_case("push") {
            return Ok(TwoFactorCallbackResponse::SendToDevices);
        }
        if let Some(rest) = input.strip_prefix("sms ")
            && let Ok(idx) = rest.trim().parse::<usize>()
            && let Some(num) = idx.checked_sub(1).and_then(|i| params.numbers.get(i))
        {
            return Ok(TwoFactorCallbackResponse::SendSms(num.id));
        }
        return Ok(TwoFactorCallbackResponse::SubmitCode(input));
    }

    if params.sms && !params.numbers.is_empty() {
        eprintln!("Trusted phone numbers:");
        for (idx, num) in params.numbers.iter().enumerate() {
            eprintln!(
                "  [{}] {} (id={})",
                idx + 1,
                num.number_with_dial_code,
                num.id
            );
        }
        let code = prompt_line("Enter 6-digit SMS code (or 'resend' / 'abort'): ")
            .map_err(|e| report!("{e}"))?;
        if code.eq_ignore_ascii_case("abort") {
            return Ok(TwoFactorCallbackResponse::Abort);
        }
        if code.eq_ignore_ascii_case("resend") {
            return Ok(TwoFactorCallbackResponse::ResendCode);
        }
        return Ok(TwoFactorCallbackResponse::SubmitCode(code));
    }

    let code = prompt_line("Enter 6-digit Apple 2FA code (or 'resend' / 'sms' / 'abort'): ")
        .map_err(|e| report!("{e}"))?;
    if code.eq_ignore_ascii_case("abort") {
        return Ok(TwoFactorCallbackResponse::Abort);
    }
    if code.eq_ignore_ascii_case("resend") {
        return Ok(TwoFactorCallbackResponse::ResendCode);
    }
    if code.eq_ignore_ascii_case("sms")
        && let Some(first) = params.numbers.first()
    {
        return Ok(TwoFactorCallbackResponse::SendSms(first.id));
    }
    Ok(TwoFactorCallbackResponse::SubmitCode(code))
}

async fn handle_max_certs(
    certs: Vec<DevelopmentCertificate>,
) -> std::result::Result<Option<Vec<String>>, Report> {
    eprintln!("Maximum Apple development certificates reached. Existing certificates:");
    for (idx, cert) in certs.iter().enumerate() {
        eprintln!(
            "  [{}] name={} machine={} serial={}",
            idx + 1,
            cert.name.as_deref().unwrap_or("<unnamed>"),
            cert.machine_name.as_deref().unwrap_or("<unknown>"),
            cert.serial_number.as_deref().unwrap_or("<none>")
        );
    }
    let choice = prompt_line(
        "Enter certificate number(s) to revoke (comma-separated, e.g. '1'), or press Enter to cancel: ",
    )
    .map_err(|e| report!("{e}"))?;
    if choice.is_empty() {
        return Ok(None);
    }

    let mut serials = Vec::new();
    for part in choice.split(',') {
        if let Ok(idx) = part.trim().parse::<usize>()
            && let Some(cert) = idx.checked_sub(1).and_then(|i| certs.get(i))
            && let Some(serial) = &cert.serial_number
        {
            serials.push(serial.clone());
        }
    }
    if serials.is_empty() {
        Ok(None)
    } else {
        Ok(Some(serials))
    }
}

pub fn default_anisette_url() -> String {
    DEFAULT_ANISETTE_V3_URL.to_string()
}

async fn login_with_anisette(
    email: &str,
    password: &str,
    anisette_url: &str,
    no_keyring: bool,
) -> Result<isideload::auth::apple_account::AppleAccount> {
    let storage_for_anisette = open_storage(no_keyring)?;
    let anisette =
        RemoteV3AnisetteProvider::new(anisette_url, storage_for_anisette, "0".to_string())
            .map_err(|e| anyhow::anyhow!("Failed to initialize RemoteV3AnisetteProvider: {e}"))?;

    AppleAccountBuilder::new(email)
        .anisette_provider(anisette)
        .login(password, handle_two_factor)
        .await
        .map_err(|e| anyhow::anyhow!("Apple authentication failed: {e}"))
}

pub async fn run_install(
    cfg: InstallConfig,
    mut usbmuxd: idevice::usbmuxd::UsbmuxdConnection,
) -> Result<()> {
    if !Path::new(&cfg.ipa).exists() {
        bail!("IPA or .app not found at {}", cfg.ipa.display());
    }

    let storage_for_sideload = open_storage(cfg.no_keyring)?;
    let provider = provider_for_udid(&cfg.device.udid, &mut usbmuxd).await?;

    let creds = resolve_credentials(
        cfg.email,
        cfg.password_stdin,
        cfg.prompt_credentials,
        cfg.no_keyring,
    )?;
    let email = creds.email;
    let mut password = creds.password;

    eprintln!(
        "Authenticating {} via Anisette ({})...",
        redact_email(&email),
        cfg.anisette_url
    );

    let mut account =
        match login_with_anisette(&email, &password, &cfg.anisette_url, cfg.no_keyring).await {
            Ok(acct) => acct,
            Err(err) if creds.from_keyring && !cfg.password_stdin => {
                let _ = delete_keyring_secret(&saved_password_account(&email));
                eprintln!(
                    "Saved credentials for {} were rejected ({err}).",
                    redact_email(&email)
                );
                let prompt = format!("Apple ID password ({}): ", redact_email(&email));
                let fresh_pw = anyhow::Context::context(
                    rpassword::prompt_password(prompt),
                    "Failed to read Apple ID password",
                )?;
                if fresh_pw.is_empty() {
                    bail!("Apple ID password cannot be empty");
                }
                password = fresh_pw;
                login_with_anisette(&email, &password, &cfg.anisette_url, cfg.no_keyring).await?
            }
            Err(err) => return Err(err),
        };

    if !cfg.no_save_credentials
        && !cfg.no_keyring
        && let Err(err) = save_apple_credentials(&email, &password)
    {
        eprintln!("Warning: could not save Apple ID credentials to OS credential store: {err}");
    }

    let dev_session = DeveloperSession::from_account(&mut account)
        .await
        .map_err(|e| anyhow::anyhow!("Failed to create Apple developer session: {e}"))?;

    let ext_behavior = match cfg.extensions {
        ExtensionMode::ReuseMain => ExtensionsBehavior::ReuseMain,
        ExtensionMode::RegisterAll => ExtensionsBehavior::RegisterAll,
    };

    let max_certs_behavior = match cfg.max_certs {
        MaxCertsMode::Prompt => MaxCertsBehavior::Prompt(handle_max_certs),
        MaxCertsMode::Revoke => MaxCertsBehavior::Revoke,
        MaxCertsMode::Error => MaxCertsBehavior::Error,
    };

    let mut sideloader =
        SideloaderBuilder::<_, ExtensionsBehaviorCallbackBox>::new(dev_session, email)
            .machine_name(cfg.machine_name)
            .storage(storage_for_sideload)
            .team_selection(TeamSelection::PromptOnce(interactive_team_select))
            .extensions_behavior(ExtensionsBehaviorSelection::Fixed(ext_behavior))
            .max_certs_behavior(max_certs_behavior)
            .build();

    eprintln!(
        "Signing and installing {} onto {}...",
        cfg.ipa.display(),
        cfg.device.name
    );

    let last_pct = std::sync::Arc::new(std::sync::Mutex::new(-1i32));
    sideloader
        .install_app(
            &provider,
            cfg.ipa.clone(),
            Some(move |progress: f32| {
                let pct = (progress * 100.0).round() as i32;
                let last_pct = last_pct.clone();
                async move {
                    let mut guard = last_pct.lock().unwrap();
                    if pct >= *guard + 10 || pct >= 100 {
                        *guard = pct;
                        eprintln!("Sign/stage progress: {pct}%");
                    }
                }
            }),
            None,
        )
        .await
        .map_err(|e| anyhow::anyhow!("Sideload installation failed: {e}"))?;

    println!("Scoria Mobile installed cleanly onto {}.", cfg.device.name);
    println!(
        "\nNext steps on your iPhone/iPad (if installing for the first time):\n  1. Trust the developer certificate: Settings -> General -> VPN & Device Management.\n  2. Enable Developer Mode if prompted: Settings -> Privacy & Security -> Developer Mode."
    );

    Ok(())
}
