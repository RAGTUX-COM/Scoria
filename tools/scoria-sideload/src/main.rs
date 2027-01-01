mod device;
mod sideload;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::device::{choose_device, connect_usbmuxd, list_devices};
use crate::sideload::{
    ExtensionMode, InstallConfig, MaxCertsMode, default_anisette_url, default_machine_name,
    forget_apple_credentials, run_install,
};

#[derive(Parser, Debug)]
#[command(
    name = "scoria-sideload",
    version,
    about = "Cross-platform iOS sideloader for Scoria Mobile (Windows, macOS, Linux)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// List connected iOS devices visible over usbmuxd (USB / Wi-Fi)
    Devices {
        /// Output JSON instead of a human-readable table
        #[arg(long)]
        json: bool,
    },

    /// Sign and install a Scoria .ipa or .app bundle onto an attached iOS device
    Install {
        /// Path to the .ipa or .app bundle to sideload
        ipa: PathBuf,

        /// Target device UDID (auto-selected if one device is connected)
        #[arg(long)]
        udid: Option<String>,

        /// Apple ID email address (or SCORIA_APPLE_ID)
        #[arg(long, env = "SCORIA_APPLE_ID")]
        email: Option<String>,

        /// Read Apple ID password as a single line from stdin (never pass password on CLI args)
        #[arg(long)]
        password_stdin: bool,

        /// Ignore saved OS credential store email/password and prompt interactively
        #[arg(long)]
        prompt_credentials: bool,

        /// Do not save entered Apple ID email/password to the OS credential store
        #[arg(long)]
        no_save_credentials: bool,

        /// Remote Anisette v3 server URL
        #[arg(long, env = "SCORIA_ANISETTE_URL", default_value_t = default_anisette_url())]
        anisette_url: String,

        /// Machine name attached to newly created development certificates
        #[arg(long, default_value_t = default_machine_name())]
        machine_name: String,

        /// App extension signing policy
        #[arg(long, value_enum, default_value_t = ExtensionMode::ReuseMain)]
        extensions: ExtensionMode,

        /// Behavior when Apple's development certificate limit is reached
        #[arg(long, value_enum, default_value_t = MaxCertsMode::Prompt)]
        max_certs: MaxCertsMode,

        /// Store anisette/cert state on disk (0700) instead of OS credential store
        #[arg(long)]
        no_keyring: bool,
    },

    /// Remove saved Apple ID email/password from OS credential store
    ForgetCredentials {
        /// Forget saved credentials only for this Apple ID email (or all if omitted)
        #[arg(long)]
        email: Option<String>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    ensure_crypto_provider();
    let _ = isideload::init();
    let cli = Cli::parse();

    match cli.command {
        Commands::Devices { json } => {
            let mut usbmuxd = connect_usbmuxd().await?;
            let devices = list_devices(&mut usbmuxd).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&devices)?);
            } else if devices.is_empty() {
                println!("No iOS devices connected over usbmuxd.");
            } else {
                for dev in devices {
                    println!(
                        "{}\t{}\tiOS {}\t{}\t{}",
                        dev.udid,
                        dev.name,
                        dev.ios_version.as_deref().unwrap_or("unknown"),
                        dev.product_type.as_deref().unwrap_or("unknown"),
                        dev.connection_type
                    );
                }
            }
        }
        Commands::Install {
            ipa,
            udid,
            email,
            password_stdin,
            prompt_credentials,
            no_save_credentials,
            anisette_url,
            machine_name,
            extensions,
            max_certs,
            no_keyring,
        } => {
            let mut usbmuxd = connect_usbmuxd().await?;
            let devices = list_devices(&mut usbmuxd).await?;
            let device = choose_device(&devices, udid.as_deref())?;

            run_install(
                InstallConfig {
                    ipa,
                    device,
                    email,
                    password_stdin,
                    prompt_credentials,
                    no_save_credentials,
                    anisette_url,
                    machine_name,
                    extensions,
                    max_certs,
                    no_keyring,
                },
                usbmuxd,
            )
            .await?;
        }
        Commands::ForgetCredentials { email } => {
            forget_apple_credentials(email.as_deref())?;
        }
    }

    Ok(())
}

fn ensure_crypto_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    }
}

#[cfg(test)]
mod tests {
    use super::ensure_crypto_provider;
    use crate::device::{AttachedDevice, choose_device, deduplicate_devices};
    use crate::sideload::{default_anisette_url, redact_email, saved_password_account};

    fn sample_device(udid: &str, name: &str, is_usb: bool) -> AttachedDevice {
        AttachedDevice {
            udid: udid.to_string(),
            device_id: 1,
            name: name.to_string(),
            ios_version: Some("18.2".to_string()),
            product_type: Some("iPhone17,2".to_string()),
            connection_type: if is_usb {
                "USB".to_string()
            } else {
                "Network (192.168.1.5)".to_string()
            },
            is_usb,
        }
    }

    #[test]
    fn deduplicates_and_prefers_usb_device() {
        let deduped = deduplicate_devices(vec![
            sample_device("UDID1", "Phone", false),
            sample_device("UDID1", "Phone", true),
            sample_device("UDID2", "Pad", false),
        ]);
        assert_eq!(deduped.len(), 2);
        assert!(deduped.iter().find(|d| d.udid == "UDID1").unwrap().is_usb);

        let only_usb = choose_device(
            &[
                sample_device("UDID1", "Phone", true),
                sample_device("UDID2", "Pad", false),
            ],
            None,
        )
        .unwrap();
        assert_eq!(only_usb.udid, "UDID1");
    }

    #[test]
    fn redacts_emails_and_formats_accounts() {
        assert_eq!(redact_email("alice@example.com"), "a***e@example.com");
        assert_eq!(redact_email("ab@example.com"), "a***@example.com");
        assert_eq!(
            saved_password_account("Alice@Example.com"),
            "apple_id_password:alice@example.com"
        );
        assert!(!default_anisette_url().is_empty());
    }

    #[tokio::test]
    async fn apple_account_builder_constructs_reqwest_clients_after_crypto_init() {
        ensure_crypto_provider();
        assert!(rustls::crypto::CryptoProvider::get_default().is_some());
        let account = isideload::auth::builder::AppleAccountBuilder::new("alice@example.com")
            .build()
            .await;
        assert!(account.is_ok(), "unexpected error: {:?}", account.err());
    }
}
