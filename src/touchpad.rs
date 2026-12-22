// SPDX-License-Identifier: LicenseRef-MOL-1.0
use std::{fs, io, path::Path, process::Command};

#[derive(Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Unsupported,
    Absent,
    Unbound,
    OtherDriver,
    Active,
}

fn probe(sys: &Path) -> io::Result<State> {
    let dmi = sys.join("class/dmi/id");
    let read = |file: &str| match fs::read_to_string(dmi.join(file)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        v => v,
    };
    let product = read("product_name")?;
    if read("sys_vendor")?.trim() != "Panasonic Corporation"
        || !["CFSV9", "CF-SV9"].iter().any(|m| {
            product
                .trim()
                .strip_prefix(m)
                .is_some_and(|tail| tail.is_empty() || tail.starts_with('-'))
        })
    {
        return Ok(State::Unsupported);
    }
    for entry in fs::read_dir(sys.join("bus/hid/devices"))? {
        let entry = entry?;
        if !entry
            .file_name()
            .to_string_lossy()
            .starts_with("0018:06CB:CDEA.")
        {
            continue;
        }
        return match fs::read_link(entry.path().join("driver")) {
            Ok(path) if path.ends_with("hid-rmi") => Ok(State::Active),
            Ok(_) => Ok(State::OtherDriver),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(State::Unbound),
            Err(e) => Err(e),
        };
    }
    Ok(State::Absent)
}

fn check(sys: &Path, apply: bool, load: impl FnOnce() -> io::Result<()>) -> io::Result<State> {
    let before = probe(sys)?;
    if apply && before == State::Unbound {
        load()?;
        let after = probe(sys)?;
        if after == State::Unbound {
            return Err(io::Error::other(
                "hid_rmi loaded but touchpad still unbound",
            ));
        }
        return Ok(after);
    }
    Ok(before)
}

pub(super) fn supported() -> Result<bool, String> {
    probe(Path::new("/sys"))
        .map(|s| !matches!(s, State::Unsupported | State::Absent))
        .map_err(|e| e.to_string())
}
pub(super) fn run(json: bool, apply: bool) -> Result<(), String> {
    let apply = apply && !Path::new(super::manage::DISABLED).exists();
    let state = check(Path::new("/sys"), apply, || {
        let status = Command::new("/usr/sbin/modprobe")
            .env_clear()
            .args(["--ignore-install", "hid_rmi"])
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(
                "cannot load hid_rmi (check kernel modules and privileges)",
            ))
        }
    })
    .map_err(|e| e.to_string())?;
    super::write_stdout(|out| {
        if json {
            writeln!(
                out,
                "{}",
                serde_json::json!({"schema":"zenit-touchpad-v1","state":state})
            )
        } else {
            writeln!(
                out,
                "SV9 touchpad — {}",
                match state {
                    State::Unsupported =>
                        crate::text("kein passendes Systemprofil", "no matching system profile"),
                    State::Absent =>
                        crate::text("kein passendes HID-Gerät", "no matching HID device"),
                    State::Active => crate::text("hid-rmi aktiv", "hid-rmi active"),
                    State::OtherDriver => crate::text(
                        "anderer Treiber aktiv, unverändert",
                        "another driver is bound, left unchanged"
                    ),
                    State::Unbound => crate::text(
                        "nicht zugeordnet, zenit touchpad --apply als Root ausführen",
                        "unbound, run zenit touchpad --apply as root"
                    ),
                }
            )
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_exact_unbound_device_loads_once() {
        let root = std::env::temp_dir().join(format!("zenit-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let dmi = root.join("class/dmi/id");
        let device = root.join("bus/hid/devices/0018:06CB:CDEA.0001");
        fs::create_dir_all(&dmi).unwrap();
        fs::write(dmi.join("sys_vendor"), "Panasonic Corporation").unwrap();
        fs::write(dmi.join("product_name"), "CFSV90").unwrap();
        let skip = || check(&root, true, || panic!()).unwrap();
        assert_eq!(skip(), State::Unsupported);
        fs::write(dmi.join("product_name"), "CFSV9-2").unwrap();
        fs::create_dir_all(device.parent().unwrap()).unwrap();
        assert_eq!(skip(), State::Absent);
        fs::create_dir(&device).unwrap();
        assert_eq!(check(&root, false, || panic!()).unwrap(), State::Unbound);
        assert!(check(&root, true, || Ok(())).is_err());
        let link = |name| std::os::unix::fs::symlink(name, device.join("driver"));
        assert_eq!(
            check(&root, true, || link("hid-rmi")).unwrap(),
            State::Active
        );
        assert_eq!(skip(), State::Active);
        fs::remove_file(device.join("driver")).unwrap();
        link("hid-generic").unwrap();
        assert_eq!(skip(), State::OtherDriver);
        fs::remove_dir_all(root).unwrap();
    }
}
