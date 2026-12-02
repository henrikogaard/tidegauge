//! Read-only macOS built-in security posture checklist: FileVault, SIP,
//! Gatekeeper, Application Firewall, and XProtect version. Uses bounded
//! standard macOS utilities and never modifies system settings (only offers
//! System Settings deep links).

use crate::locale::text as l;
use std::path::Path;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckStatus {
    On,
    Off,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecurityCheck {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: String,
    pub status: CheckStatus,
    pub settings_url: Option<&'static str>,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub checks: Vec<SecurityCheck>,
}

fn run_text(program: &str, args: &[&str]) -> Option<(bool, String)> {
    let mut c = std::process::Command::new(program);
    c.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .current_dir("/");
    let out = crate::packages::run_command(c, Duration::from_secs(4)).ok()?;
    let mut combined = String::from_utf8_lossy(&out.stdout).into_owned();
    if combined.trim().is_empty() {
        combined = String::from_utf8_lossy(&out.stderr).into_owned();
    }
    Some((out.status.success(), combined.trim().to_string()))
}

pub fn parse_filevault(output: &str) -> CheckStatus {
    let low = output.to_ascii_lowercase();
    if low.contains("filevault is on") || low.contains("encryption in progress") {
        CheckStatus::On
    } else if low.contains("filevault is off") {
        CheckStatus::Off
    } else {
        CheckStatus::Unavailable
    }
}

pub fn parse_sip(output: &str) -> CheckStatus {
    let low = output.to_ascii_lowercase();
    if low.contains("enabled") {
        CheckStatus::On
    } else if low.contains("disabled") {
        CheckStatus::Off
    } else {
        CheckStatus::Unavailable
    }
}

pub fn parse_gatekeeper(output: &str) -> CheckStatus {
    let low = output.to_ascii_lowercase();
    if low.contains("assessments enabled") {
        CheckStatus::On
    } else if low.contains("assessments disabled") {
        CheckStatus::Off
    } else {
        CheckStatus::Unavailable
    }
}

pub fn parse_firewall(output: &str) -> CheckStatus {
    let low = output.to_ascii_lowercase();
    if low.contains("enabled") || low.contains("state = 1") || low.contains("state = 2") {
        CheckStatus::On
    } else if low.contains("disabled") || low.contains("state = 0") {
        CheckStatus::Off
    } else {
        CheckStatus::Unavailable
    }
}

fn read_xprotect_version() -> Option<String> {
    let plist = Path::new("/Library/Apple/System/Library/CoreServices/XProtect.bundle/Contents/Info.plist");
    if !plist.exists() {
        return None;
    }
    let mut c = std::process::Command::new("/usr/bin/plutil");
    c.args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"])
        .arg(plist)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let out = crate::packages::run_command(c, Duration::from_secs(3)).ok()?;
    let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !ver.is_empty()).then_some(ver)
}

/// Inspect macOS built-in security protections read-only.
pub fn scan() -> Report {
    let fv_status = run_text("/usr/bin/fdesetup", &["status"])
        .map(|(_, s)| parse_filevault(&s))
        .unwrap_or(CheckStatus::Unavailable);
    let sip_status = run_text("/usr/bin/csrutil", &["status"])
        .map(|(_, s)| parse_sip(&s))
        .unwrap_or(CheckStatus::Unavailable);
    let gk_status = run_text("/usr/sbin/spctl", &["--status"])
        .map(|(_, s)| parse_gatekeeper(&s))
        .unwrap_or(CheckStatus::Unavailable);
    let fw_status = run_text(
        "/usr/libexec/ApplicationFirewall/socketfilterfw",
        &["--getglobalstate"],
    )
    .map(|(_, s)| parse_firewall(&s))
    .unwrap_or(CheckStatus::Unavailable);
    let xprotect = read_xprotect_version();

    let status_note = |st: CheckStatus, on: &'static str, off: &'static str| -> String {
        match st {
            CheckStatus::On => on.to_string(),
            CheckStatus::Off => off.to_string(),
            CheckStatus::Unavailable => l(
                "Could not read status on this Mac.",
                "Kunne ikke lese status på denne Macen.",
            )
            .to_string(),
        }
    };

    let checks = vec![
        SecurityCheck {
            id: "filevault",
            name: l("FileVault disk encryption", "FileVault-diskkryptering"),
            summary: status_note(
                fv_status,
                l("Startup volume is encrypted.", "Oppstartsvolumet er kryptert."),
                l("Disk encryption is off.", "Diskkryptering er slått av."),
            ),
            status: fv_status,
            settings_url: Some("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_FileVault"),
        },
        SecurityCheck {
            id: "sip",
            name: l("System Integrity Protection (SIP)", "Systemintegritetsbeskyttelse (SIP)"),
            summary: status_note(
                sip_status,
                l("System files and kernel extensions are protected.", "Systemfiler og kjerneutvidelser er beskyttet."),
                l("SIP is disabled (recovery mode setting).", "SIP er deaktivert (innstilling i gjenopprettingsmodus)."),
            ),
            status: sip_status,
            settings_url: None,
        },
        SecurityCheck {
            id: "gatekeeper",
            name: l("Gatekeeper app verification", "Gatekeeper-appverifisering"),
            summary: status_note(
                gk_status,
                l("Checks notarization and signatures before opening downloaded apps.", "Sjekker notarisering og signaturer før nedlastede apper åpnes."),
                l("App signature checks are turned off.", "Signatursjekk for apper er slått av."),
            ),
            status: gk_status,
            settings_url: Some("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_Security"),
        },
        SecurityCheck {
            id: "firewall",
            name: l("Application Firewall", "Programbrannmur"),
            summary: status_note(
                fw_status,
                l("Incoming connections are filtered per app.", "Innkommende tilkoblinger filtreres per app."),
                l("macOS firewall is off.", "macOS-brannmuren er slått av."),
            ),
            status: fw_status,
            settings_url: Some("x-apple.systempreferences:com.apple.Network-Settings.extension"),
        },
        SecurityCheck {
            id: "xprotect",
            name: l("XProtect built-in signatures", "Innebygde XProtect-signaturer"),
            summary: match &xprotect {
                Some(v) => format!("{} {v}", l("Active · version", "Aktiv · versjon")),
                None => l("Could not read XProtect bundle version.", "Kunne ikke lese versjonen til XProtect.").to_string(),
            },
            status: if xprotect.is_some() { CheckStatus::On } else { CheckStatus::Unavailable },
            settings_url: Some("x-apple.systempreferences:com.apple.Software-Update-Settings.extension"),
        },
    ];
    Report { checks }
}

/// Open a macOS System Settings pane via an allowlisted deep link.
pub fn open_settings(url: &str) -> Result<(), String> {
    if !url.starts_with("x-apple.systempreferences:") {
        return Err(l("Invalid System Settings link.", "Ugyldig lenke til Systeminnstillinger.").into());
    }
    match std::process::Command::new("/usr/bin/open").arg(url).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(())
        }
        Err(_) => Err(l("Could not open System Settings.", "Kunne ikke åpne Systeminnstillinger.").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_macos_security_outputs() {
        assert_eq!(parse_filevault("FileVault is On.\n"), CheckStatus::On);
        assert_eq!(parse_filevault("FileVault is Off.\n"), CheckStatus::Off);
        assert_eq!(parse_filevault(""), CheckStatus::Unavailable);

        assert_eq!(parse_sip("System Integrity Protection status: enabled."), CheckStatus::On);
        assert_eq!(parse_sip("System Integrity Protection status: disabled."), CheckStatus::Off);
        assert_eq!(parse_sip("unknown"), CheckStatus::Unavailable);

        assert_eq!(parse_gatekeeper("assessments enabled"), CheckStatus::On);
        assert_eq!(parse_gatekeeper("assessments disabled"), CheckStatus::Off);
        assert_eq!(parse_gatekeeper(""), CheckStatus::Unavailable);

        assert_eq!(parse_firewall("Firewall is enabled. (State = 1)"), CheckStatus::On);
        assert_eq!(parse_firewall("Firewall is disabled. (State = 0)"), CheckStatus::Off);
        assert_eq!(parse_firewall("unknown"), CheckStatus::Unavailable);
    }

    #[test]
    fn rejects_non_system_settings_urls() {
        assert!(open_settings("https://example.com").is_err());
        assert!(open_settings("file:///etc/passwd").is_err());
    }
}
