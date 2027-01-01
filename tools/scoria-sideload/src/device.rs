use anyhow::{Context, Result, bail};
use idevice::IdeviceService;
use idevice::provider::UsbmuxdProvider;
use idevice::services::lockdown::LockdownClient;
use idevice::usbmuxd::{Connection, UsbmuxdAddr, UsbmuxdConnection, UsbmuxdDevice};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AttachedDevice {
    pub udid: String,
    pub device_id: u32,
    pub name: String,
    pub ios_version: Option<String>,
    pub product_type: Option<String>,
    pub connection_type: String,
    pub is_usb: bool,
}

pub fn usbmuxd_addr() -> Result<UsbmuxdAddr> {
    UsbmuxdAddr::from_env_var().context("Failed to resolve usbmuxd socket/TCP address")
}

pub async fn connect_usbmuxd() -> Result<UsbmuxdConnection> {
    UsbmuxdConnection::default().await.context(
        "Failed to connect to usbmuxd. Ensure usbmuxd / Apple Devices / iTunes is running and your iOS device is unlocked and trusted.",
    )
}

pub async fn provider_for_udid(
    udid: &str,
    connection: &mut UsbmuxdConnection,
) -> Result<UsbmuxdProvider> {
    let devices = connection
        .get_devices()
        .await
        .context("Failed to enumerate devices from usbmuxd")?;

    let matched = pick_raw_device(&devices, udid)
        .ok_or_else(|| anyhow::anyhow!("Device with UDID {udid} is not connected"))?;

    Ok(matched.to_provider(usbmuxd_addr()?, "scoria-sideload"))
}

pub fn pick_raw_device<'a>(devices: &'a [UsbmuxdDevice], udid: &str) -> Option<&'a UsbmuxdDevice> {
    devices
        .iter()
        .filter(|d| d.udid.eq_ignore_ascii_case(udid))
        .max_by_key(|d| matches!(d.connection_type, Connection::Usb) as u8)
}

pub fn deduplicate_devices(devices: Vec<AttachedDevice>) -> Vec<AttachedDevice> {
    let mut by_udid: Vec<AttachedDevice> = Vec::new();
    for dev in devices {
        if let Some(existing) = by_udid
            .iter_mut()
            .find(|d| d.udid.eq_ignore_ascii_case(&dev.udid))
        {
            if !existing.is_usb && dev.is_usb {
                *existing = dev;
            }
        } else {
            by_udid.push(dev);
        }
    }
    by_udid
}

pub async fn list_devices(connection: &mut UsbmuxdConnection) -> Result<Vec<AttachedDevice>> {
    let raw = connection
        .get_devices()
        .await
        .context("Failed to enumerate usbmuxd devices")?;

    let mut out = Vec::with_capacity(raw.len());
    let addr = usbmuxd_addr()?;

    for dev in raw {
        let is_usb = matches!(dev.connection_type, Connection::Usb);
        let connection_type = match &dev.connection_type {
            Connection::Usb => "USB".to_string(),
            Connection::Network(ip) => format!("Network ({ip})"),
            Connection::Unknown(desc) => format!("Unknown ({desc})"),
        };

        let provider = dev.to_provider(addr.clone(), "scoria-sideload");
        let (name, ios_version, product_type) = match LockdownClient::connect(&provider).await {
            Ok(mut lockdown) => {
                let name = lockdown
                    .get_value(Some("DeviceName"), None)
                    .await
                    .ok()
                    .and_then(|v| v.as_string().map(ToOwned::to_owned))
                    .unwrap_or_else(|| dev.udid.clone());
                let ios_version = lockdown
                    .get_value(Some("ProductVersion"), None)
                    .await
                    .ok()
                    .and_then(|v| v.as_string().map(ToOwned::to_owned));
                let product_type = lockdown
                    .get_value(Some("ProductType"), None)
                    .await
                    .ok()
                    .and_then(|v| v.as_string().map(ToOwned::to_owned));
                (name, ios_version, product_type)
            }
            Err(_) => (dev.udid.clone(), None, None),
        };

        out.push(AttachedDevice {
            udid: dev.udid,
            device_id: dev.device_id,
            name,
            ios_version,
            product_type,
            connection_type,
            is_usb,
        });
    }

    Ok(deduplicate_devices(out))
}

pub fn choose_device(
    devices: &[AttachedDevice],
    requested_udid: Option<&str>,
) -> Result<AttachedDevice> {
    if let Some(udid) = requested_udid {
        return devices
            .iter()
            .find(|d| d.udid.eq_ignore_ascii_case(udid))
            .cloned()
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "Requested device UDID '{udid}' not found. Run `scoria-sideload devices` to inspect connected devices."
                )
            });
    }

    match devices.len() {
        0 => bail!(
            "No iOS devices detected over usbmuxd. Connect and unlock your iPhone/iPad, trust this computer, and retry."
        ),
        1 => Ok(devices[0].clone()),
        _ => {
            let usb_only: Vec<&AttachedDevice> = devices.iter().filter(|d| d.is_usb).collect();
            if usb_only.len() == 1 {
                return Ok(usb_only[0].clone());
            }
            let summary = devices
                .iter()
                .map(|d| format!("{} ({}, {})", d.name, d.udid, d.connection_type))
                .collect::<Vec<_>>()
                .join("; ");
            bail!("Multiple iOS devices detected ({summary}). Pass `--udid <UDID>` to select one.");
        }
    }
}
