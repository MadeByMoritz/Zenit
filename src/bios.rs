// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Interactive, narrowly targeted fwupd updates. Never called by the APT timer.
use serde_json::Value;
use std::{
    fs,
    io::{self, IsTerminal, Write},
    path::Path,
    process::{Command, Stdio},
};
const MANAGER: &str = "/usr/bin/fwupdmgr";
type Result<T> = std::result::Result<T, String>;
#[derive(Default, serde::Serialize, Debug)]
pub(super) struct Status {
    state: &'static str,
    current: String,
    available: Option<String>,
    power_ok: bool,
    #[serde(skip)]
    id: String,
}
fn read(dir: &Path, key: &str) -> String {
    fs::read_to_string(dir.join(key))
        .unwrap_or_default()
        .trim()
        .to_owned()
}
fn powered(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let mut online = false;
    for e in entries.flatten() {
        let p = e.path();
        if read(&p, "scope") == "Device" || read(&p, "present") == "0" {
            continue;
        }
        match read(&p, "type").as_str() {
            "Battery" => {
                if !matches!(read(&p, "capacity").parse::<u8>(), Ok(50..=100)) {
                    return false;
                }
            }
            "Mains" | "USB" | "USB_C" | "USB_PD" | "USB_PD_DRP" | "Wireless" => {
                online |= read(&p, "online") == "1"
            }
            _ => (),
        }
    }
    online
}
fn devices(verb: &str) -> Result<Vec<Value>> {
    let result = Command::new("/usr/bin/timeout")
        .arg("25")
        .arg(MANAGER)
        .args([verb, "--json"])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if !result.status.success() {
        return Err(localized!(
            "fwupd konnte {verb} nicht ausführen",
            "fwupd failed to run {verb}"
        ));
    }
    let mut v: Value = serde_json::from_slice(&result.stdout).map_err(|e| e.to_string())?;
    match v["Devices"].take() {
        Value::Array(devices) => Ok(devices),
        _ => Err(crate::text("ungültige Antwort von fwupd", "invalid fwupd response").into()),
    }
}
fn has(d: &Value, flag: &str) -> bool {
    d["Flags"]
        .as_array()
        .is_some_and(|flags| flags.iter().any(|f| f == flag))
}
fn system(d: &Value) -> bool {
    let name = d["Name"].as_str().unwrap_or_default().to_ascii_lowercase();
    let plugin = d["Plugin"].as_str().unwrap_or_default();
    has(d, "internal")
        && matches!(
            name.as_str(),
            "system firmware" | "uefi system firmware" | "system bios" | "bios"
        )
        && matches!(
            plugin,
            "uefi_capsule" | "uefi" | "dell" | "flashrom" | "coreboot"
        )
}
fn identify(list: &[Value], s: &mut Status) -> bool {
    let mut matches = list.iter().filter(|d| system(d));
    let Some(d) = matches.next() else {
        s.state = "unsupported";
        return false;
    };
    if matches.next().is_some() {
        s.state = "ambiguous";
        return false;
    }
    if let Some(v) = d["Version"].as_str() {
        s.current = v.to_owned();
    }
    if has(d, "needs-reboot") || d["UpdateState"] == "pending" || d["UpdateState"] == "needs-reboot"
    {
        s.state = "pending";
        return false;
    }
    let id = d["DeviceId"].as_str().unwrap_or_default();
    if id.len() != 40
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
        || !has(d, "supported")
        || !has(d, "updatable")
    {
        s.state = "unsupported";
        return false;
    }
    s.id = id.into();
    true
}
fn upgrades(list: &[Value], s: &mut Status) {
    s.available = list
        .iter()
        .find(|d| d["DeviceId"] == s.id)
        .and_then(|d| d["Releases"].as_array())
        .and_then(|r| r.first())
        .and_then(|r| r["Version"].as_str())
        .filter(|v| !v.is_empty())
        .map(String::from);
    s.state = if s.available.is_some() {
        "available"
    } else {
        "no-offer"
    };
}
pub(super) fn status() -> Status {
    let mut s = Status {
        state: "missing",
        current: read(Path::new("/sys/class/dmi/id"), "bios_version"),
        power_ok: powered(Path::new("/sys/class/power_supply")),
        ..Default::default()
    };
    if Path::new(MANAGER).is_file() {
        s.state = "error";
        if let Ok(dev) = devices("get-devices") {
            if identify(&dev, &mut s) {
                if let Ok(list) = devices("get-updates") {
                    upgrades(&list, &mut s);
                }
            }
        }
    }
    s
}
fn interactive(args: &[&str]) -> Result<()> {
    let result = Command::new(MANAGER)
        .args(args)
        .status()
        .map_err(|e| e.to_string())?;
    if result.success() {
        Ok(())
    } else {
        Err(localized!(
            "fwupdmgr endete mit {result}",
            "fwupdmgr exited with {result}"
        ))
    }
}
fn unchanged(before: &Status, now: &Status) -> bool {
    before.state == "available"
        && now.state == "available"
        && before.power_ok
        && now.power_ok
        && before.id == now.id
        && !before.id.is_empty()
        && before.available == now.available
        && before.current == now.current
}
fn update() -> Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(crate::text(
            "dafür ist ein Terminal nötig",
            "interactive terminal required",
        )
        .into());
    }
    let before = status();
    if before.state != "available" {
        return Err(format!(
            "no eligible system firmware update ({})",
            before.state
        ));
    }
    if !before.power_ok {
        return Err(crate::text(
            "Netzteil anschließen und jeden Akku auf mindestens 50 % laden.",
            "Connect AC and charge each system battery to at least 50%.",
        )
        .into());
    }
    println!(
        "BIOS / UEFI  {} → {}",
        before.current.escape_default(),
        before
            .available
            .as_deref()
            .unwrap_or_default()
            .escape_default()
    );
    println!("{}",crate::text("Arbeit speichern, Netzteil angeschlossen lassen und Wiederherstellungsschlüssel bereithalten. Zenit kann BIOS-Änderungen nicht zurücknehmen.","Save work, keep power connected and have your disk recovery key ready. BIOS changes cannot be undone by Zenit."));
    print!(
        "{} > ",
        crate::text("Zum Fortfahren UPDATE eingeben", "Type UPDATE to continue")
    );
    io::stdout().flush().map_err(|e| e.to_string())?;
    let mut answer = String::new();
    io::stdin()
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    if answer.trim() != "UPDATE" {
        return Err(crate::text("abgebrochen", "cancelled").into());
    }
    let now = status();
    if !unchanged(&before, &now) {
        return Err(crate::text(
            "Gerät, Version oder Stromversorgung haben sich geändert",
            "device, release or power state changed",
        )
        .into());
    }
    interactive(&["update", &now.id, "--no-reboot-check"])?;
    println!(
        "{}",
        crate::text(
            "Hinweise von fwupd zum Neustart beachten.",
            "Follow fwupd instructions for any required reboot."
        )
    );
    Ok(())
}
pub(super) fn run(action: &str) -> Result<()> {
    match action {
        "status" => {
            let report = status();
            super::write_stdout(|out| writeln!(out, "{}", serde_json::json!(report)))
        }
        "wizard" => wizard(),
        "refresh" => interactive(&["refresh"]),
        "update" => update(),
        _ => Err(crate::text("ungültige Aktion", "invalid action").into()),
    }
}
fn wizard() -> Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(crate::text(
            "dafür ist ein Terminal nötig",
            "interactive terminal required",
        )
        .into());
    }
    let de = crate::locale::german();
    let t = |a: &'static str, b: &'static str| if de { a } else { b };
    println!(
        "{}",
        t(
            "BIOS und UEFI · Hersteller-Updates über fwupd",
            "BIOS and UEFI · Vendor updates via fwupd"
        )
    );
    println!(
        "{}",
        t("Metadaten abrufen? [j/N]", "Refresh metadata? [y/N]")
    );
    let mut answer = String::new();
    io::stdin()
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    if matches!(answer.trim().to_ascii_lowercase().as_str(), "j" | "y") {
        if let Err(e) = interactive(&["refresh"]) {
            eprintln!("{e}");
        }
    }
    let report = status();
    println!("BIOS · {}", report.current.escape_default());
    let message = match report.state {
        "unsupported" => t(
            "Kein unterstütztes System-BIOS gefunden.",
            "No supported system BIOS detected.",
        ),
        "ambiguous" => t(
            "Mehrere mögliche Ziele. Vorgang gesperrt.",
            "Multiple possible targets. Update blocked.",
        ),
        "missing" => t("fwupd ist nicht installiert.", "fwupd is missing."),
        "pending" => t("Neustart ausstehend.", "Restart pending."),
        "no-offer" => t(
            "Kein Update im lokalen Katalog.",
            "No update in the local catalog.",
        ),
        "available" => {
            if let Err(e) = update() {
                eprintln!("{e}");
            }
            ""
        }
        _ => t(
            "fwupd konnte nicht abgefragt werden.",
            "Unable to query fwupd.",
        ),
    };
    println!(
        "{message}\n{}",
        t("Enter zum Schließen", "Press Enter to close")
    );
    io::stdin()
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn device() -> Value {
        serde_json::json!({"DeviceId":"a".repeat(40),"Name":"System Firmware","Plugin":"uefi_capsule","Flags":["internal","updatable","supported"],"Version":"1"})
    }
    #[test]
    fn target_is_exact_and_private() {
        let mut s = Status::default();
        let d = device();
        assert!(identify(std::slice::from_ref(&d), &mut s));
        upgrades(
            &[serde_json::json!({"DeviceId":"b".repeat(40),"Releases":[{"Version":"7"}]})],
            &mut s,
        );
        assert_eq!(s.state, "no-offer");
        upgrades(
            &[serde_json::json!({"DeviceId":"a".repeat(40),"Releases":[{"Version":"2"}]})],
            &mut s,
        );
        assert_eq!(s.state, "available");
        assert!(!serde_json::to_string(&s).unwrap().contains(&s.id));
        assert!(!identify(&[d.clone(), d], &mut s));
    }
    #[test]
    fn reject_untrusted_or_pending() {
        for (key, value) in [
            ("Name", "Embedded Controller"),
            ("Plugin", "usb"),
            ("DeviceId", "--force"),
            ("UpdateState", "pending"),
        ] {
            let mut d = device();
            d[key] = value.into();
            assert!(!identify(&[d], &mut Status::default()));
        }
    }
    #[test]
    fn power_and_release_must_still_match() {
        let mut a = Status {
            state: "available",
            power_ok: true,
            id: "a".repeat(40),
            available: Some("2".into()),
            ..Default::default()
        };
        let b = Status {
            state: "available",
            power_ok: true,
            id: "a".repeat(40),
            available: Some("2".into()),
            ..Default::default()
        };
        assert!(unchanged(&a, &b));
        a.power_ok = false;
        assert!(!unchanged(&a, &b));
        a.power_ok = true;
        a.available = Some("3".into());
        assert!(!unchanged(&a, &b));
    }
    #[test]
    fn battery_guard() {
        let dir = std::env::temp_dir().join(format!("zenit-power-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let ac = dir.join("AC");
        let bat = dir.join("BAT0");
        for p in [&ac, &bat] {
            fs::create_dir(p).unwrap();
        }
        fs::write(ac.join("type"), "USB_PD").unwrap();
        fs::write(bat.join("type"), "Battery").unwrap();
        fs::write(ac.join("online"), "1").unwrap();
        assert!(!powered(&dir));
        fs::write(bat.join("capacity"), "49").unwrap();
        assert!(!powered(&dir));
        fs::write(bat.join("capacity"), "50").unwrap();
        assert!(powered(&dir));
        fs::write(ac.join("online"), "0").unwrap();
        assert!(!powered(&dir));
        fs::remove_dir_all(dir).unwrap();
    }
}
