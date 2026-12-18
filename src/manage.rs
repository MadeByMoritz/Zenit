use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    process::{Command, Stdio},
};
type Result<T> = std::result::Result<T, String>;
pub const ACTIONS: &[&str] = &[
    "plan",
    "apply",
    "enable",
    "disable",
    "rollback",
    "profile-on",
    "profile-off",
    "automatic",
];
const DIR: &str = "/var/lib/zenit";
const LAST: &str = "/var/lib/zenit/last.json";
const AUTO: &str = "/var/lib/zenit/automatic";
pub const DISABLED: &str = "/var/lib/zenit/no-sv9";
const RULES: &[(&str, &str)] = &[
    ("iwlwifi", "firmware-iwlwifi"),
    ("i915", "firmware-intel-graphics"),
    ("xe", "firmware-intel-graphics"),
    ("amdgpu", "firmware-amd-graphics"),
    ("radeon", "firmware-amd-graphics"),
    ("r8169", "firmware-realtek"),
    ("r8152", "firmware-realtek"),
    ("ath10k_pci", "firmware-atheros"),
    ("ath11k_pci", "firmware-atheros"),
    ("ath9k_htc", "firmware-atheros"),
    ("brcmfmac", "firmware-brcm80211"),
    ("mt7921e", "firmware-mediatek"),
    ("mt7921u", "firmware-mediatek"),
    ("rtw89_8852be", "firmware-realtek"),
    ("rtw88_8822ce", "firmware-realtek"),
    ("e1000e", ""),
    ("igc", ""),
    ("btusb", ""),
    ("uvcvideo", ""),
    ("usbhid", ""),
    ("hid_multitouch", ""),
    ("snd_hda_intel", ""),
];
fn cmd(path: &str) -> Command {
    let mut c = Command::new(path);
    c.current_dir("/")
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C")
        .env("DEBIAN_FRONTEND", "noninteractive")
        .stdin(Stdio::null());
    c
}
fn output(c: &mut Command) -> Result<String> {
    let o = c.output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(format!(
            "{} failed: {}",
            c.get_program().to_string_lossy(),
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}
fn graphics(module: &str) -> &'static [&'static str] {
    match module {
        "i915" | "xe" | "amdgpu" => &["libgl1-mesa-dri", "mesa-vulkan-drivers"],
        "radeon" | "nouveau" => &["libgl1-mesa-dri"],
        _ => &[],
    }
}
fn package(module: &str) -> Option<&'static str> {
    if module.starts_with("snd_sof_pci_intel_") {
        return Some("firmware-sof-signed");
    }
    RULES.iter().find(|r| r.0 == module).map(|r| r.1)
}
#[derive(Default, serde::Serialize)]
struct Plan {
    drivers: BTreeSet<String>,
    load: BTreeSet<String>,
    ready: BTreeSet<String>,
    install: BTreeSet<String>,
    unavailable: BTreeSet<String>,
    rollback: BTreeMap<String, String>,
    automatic: bool,
    profile: bool,
    sv9: bool,
}
fn installed(name: &str) -> Option<String> {
    let s =
        output(cmd("/usr/bin/dpkg-query").args(["-W", "-f=${db:Status-Status} ${Version}", name]))
            .ok()?;
    s.strip_prefix("installed ").map(String::from)
}
fn history() -> Result<BTreeMap<String, String>> {
    match fs::read(LAST) {
        Ok(data) => serde_json::from_slice(&data).map_err(|e| e.to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(e.to_string()),
    }
}
fn discover(root: &Path) -> Result<Plan> {
    let mut p = Plan::default();
    let mut packages = BTreeSet::new();
    for bus in ["pci", "usb", "hid"] {
        let dir = root.join("bus").join(bus).join("devices");
        if !dir.is_dir() {
            continue;
        }
        for dev in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
            let path = dev.path();
            let bound = path.join("driver").exists();
            let module = if bound {
                fs::read_link(path.join("driver/module"))
                    .or_else(|_| fs::read_link(path.join("driver")))
                    .ok()
                    .and_then(|v| v.file_name().map(|n| n.to_string_lossy().replace('-', "_")))
            } else {
                let alias = fs::read_to_string(path.join("modalias")).unwrap_or_default();
                let alias = alias.trim();
                if !alias.starts_with(&format!("{bus}:"))
                    || !super::is_safe_modalias(alias)
                    || alias.len() > 512
                {
                    continue;
                }
                let names = output(cmd("/usr/sbin/modprobe").args(["--resolve-alias", alias]))
                    .unwrap_or_default();
                let mut names = names.lines();
                match (names.next(), names.next()) {
                    (Some(n), None) if RULES.iter().any(|r| r.0 == n) => Some(n.to_owned()),
                    _ => None,
                }
            };
            if let Some(m) = module {
                packages.extend(graphics(&m).iter().copied());
                if let Some(pkg) = package(&m) {
                    if !pkg.is_empty() {
                        packages.insert(pkg);
                    }
                }
                if bound {
                    p.drivers.insert(m);
                } else {
                    p.load.insert(m);
                }
            }
        }
    }
    for pkg in packages {
        if installed(pkg).is_some() {
            p.ready.insert(pkg.into());
        } else {
            p.install.insert(pkg.into());
        }
    }
    if !p.install.is_empty() {
        let policy = output(cmd("/usr/bin/apt-cache").arg("policy").args(&p.install))?;
        for name in p.install.clone() {
            if !candidate(&policy, &name) {
                p.install.remove(&name);
                p.unavailable.insert(name);
            }
        }
    }
    Ok(p)
}
fn candidate(policy: &str, name: &str) -> bool {
    let mut matched = false;
    for line in policy.lines() {
        if !line.starts_with(' ') {
            matched = line.strip_suffix(':') == Some(name);
        } else if matched {
            if let Some(v) = line.trim().strip_prefix("Candidate: ") {
                return v != "(none)" && !v.is_empty();
            }
        }
    }
    false
}
fn plan() -> Result<Plan> {
    let mut p = discover(Path::new("/sys"))?;
    p.automatic = Path::new(AUTO).exists();
    p.profile = !Path::new(DISABLED).exists();
    p.sv9 = super::touchpad::supported()?;
    p.rollback = history()?;
    Ok(p)
}
fn safe_changes(sim: &str, names: &BTreeSet<String>, remove: bool) -> bool {
    let mut seen = BTreeSet::new();
    for line in sim.lines() {
        let mut words = line.split_whitespace();
        let op = words.next().unwrap_or("");
        if !matches!(op, "Inst" | "Remv" | "Purg" | "Conf") {
            continue;
        }
        let name = words.next().unwrap_or("");
        if !names.contains(name)
            || op == "Purg"
            || remove != (op == "Remv")
            || op == "Inst" && words.next().is_some_and(|s| s.starts_with('['))
        {
            return false;
        }
        if op != "Conf" {
            seen.insert(name.to_owned());
        }
    }
    &seen == names
}
fn apt_command(names: &BTreeSet<String>, remove: bool, simulate: bool) -> Command {
    let mut c = cmd("/usr/bin/apt-get");
    c.args([
        "--no-install-recommends",
        "-o",
        "APT::Get::AllowUnauthenticated=false",
        "-o",
        "Acquire::Retries=1",
    ]);
    if simulate {
        c.arg("--simulate");
    } else {
        c.arg("-y");
    }
    if remove {
        c.arg("remove");
    } else {
        c.args(["--no-upgrade", "--no-remove", "install"]);
    }
    c.args(names);
    c
}
fn apt(names: &BTreeSet<String>, remove: bool) -> Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    if !safe_changes(
        &output(&mut apt_command(names, remove, true))?,
        names,
        remove,
    ) {
        return Err("APT would change additional packages; review manually".into());
    }
    output(&mut apt_command(names, remove, false))?;
    Ok(())
}
fn marker(path: &str, on: bool) -> Result<()> {
    if on {
        fs::write(path, b"1\n")
    } else {
        match fs::remove_file(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    }
    .map_err(|e| e.to_string())
}
fn save(map: &BTreeMap<String, String>) -> Result<()> {
    let tmp = format!("{LAST}.tmp");
    fs::write(&tmp, serde_json::to_vec(map).map_err(|e| e.to_string())?)
        .and_then(|_| fs::rename(tmp, LAST))
        .map_err(|e| e.to_string())
}
fn update(action: &str) -> Result<()> {
    if output(cmd("/usr/bin/id").arg("-u"))?.trim() != "0" {
        return Err("administrator permission required".into());
    }
    fs::create_dir_all(DIR).map_err(|e| e.to_string())?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .mode(0o600)
        .write(true)
        .open("/run/zenit-manager.lock")
        .map_err(|e| e.to_string())?;
    lock.try_lock().map_err(|e| e.to_string())?;
    match action {
        "enable" | "disable" => {
            let enable = action == "enable";
            if !enable {
                marker(AUTO, false)?;
            }
            output(cmd("/usr/bin/systemctl").args([action, "--now", "zenit-auto.timer"]))?;
            marker(AUTO, enable)
        }
        "profile-on" | "profile-off" => {
            marker(DISABLED, action == "profile-off")?;
            if action == "profile-on" {
                super::touchpad::run(false, true)?;
            }
            Ok(())
        }
        "rollback" => {
            let last = history()?;
            if last.is_empty() {
                return Err("no installation to undo".into());
            }
            for (name, v) in &last {
                if !(graphics("i915").contains(&name.as_str())
                    || name == "firmware-sof-signed"
                    || RULES.iter().any(|r| r.1 == name))
                    || installed(name).as_ref() != Some(v)
                {
                    return Err("package changed since installation".into());
                }
            }
            output(cmd("/usr/bin/systemctl").args(["disable", "--now", "zenit-auto.timer"]))?;
            marker(AUTO, false)?;
            apt(&last.into_keys().collect(), true)?;
            save(&BTreeMap::new())
        }
        "automatic" if !Path::new(AUTO).exists() => Ok(()),
        "automatic" | "apply" => {
            let p = plan()?;
            if p.install.iter().any(|name| installed(name).is_some()) {
                return Err("package state changed; rescan".into());
            }
            let result = apt(&p.install, false);
            let added: BTreeMap<_, _> = p
                .install
                .iter()
                .filter_map(|n| installed(n).map(|v| (n.clone(), v)))
                .collect();
            if !added.is_empty() {
                save(&added)?;
            }
            result?;
            if added.len() != p.install.len() {
                return Err("installation incomplete".into());
            }
            let verify_modules = !p.load.is_empty();
            for name in p.load {
                output(cmd("/usr/sbin/modprobe").args([
                    "--use-blacklist",
                    "--ignore-install",
                    &name,
                ]))?;
            }
            if verify_modules {
                let pending = discover(Path::new("/sys"))?.load;
                if !pending.is_empty() {
                    return Err(format!("still unbound after load: {pending:?}"));
                }
            }
            if p.profile && p.sv9 {
                super::touchpad::run(false, true)?;
            }
            if !p.unavailable.is_empty() {
                return Err(format!("missing APT candidates: {:?}", p.unavailable));
            }
            Ok(())
        }
        _ => Err("unknown action".into()),
    }
}
pub fn run(action: &str) -> Result<()> {
    if action == "plan" {
        let p = plan()?;
        super::write_stdout(|out| {
            writeln!(
                out,
                "{}",
                serde_json::json!({"schema":"zenit-manager-v1","plan":p})
            )
        })
    } else {
        update(action)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn apt_scope() {
        let names = BTreeSet::from(["firmware-iwlwifi".into()]);
        assert!(safe_changes(
            "Inst firmware-iwlwifi (1 Debian)\nConf firmware-iwlwifi",
            &names,
            false
        ));
        assert!(!safe_changes(
            "Inst firmware-iwlwifi [2] (3 Debian)",
            &names,
            false
        ));
        assert!(!safe_changes(
            "Inst firmware-iwlwifi (1)\nRemv foo",
            &names,
            false
        ));
        assert!(!safe_changes(
            "Remv firmware-iwlwifi\nRemv linux-image-amd64",
            &names,
            true
        ));
        assert!(safe_changes("Remv firmware-iwlwifi [1]", &names, true));
        assert!(!safe_changes("", &names, true));
    }
    #[test]
    fn policy() {
        let s = "a:\n  Candidate: (none)\nb:\n  Candidate: 2.0\n";
        assert!(!candidate(s, "a"));
        assert!(candidate(s, "b"));
        assert!(!candidate(s, "c"));
    }
    #[test]
    fn sysfs_without_bound_hardware_does_not_guess() {
        let root = std::env::temp_dir().join(format!("zenit-manager-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let dev = root.join("bus/pci/devices/test");
        fs::create_dir_all(&dev).unwrap();
        fs::write(dev.join("modalias"), "pci:bogus\n--help").unwrap();
        let p = discover(&root).unwrap();
        assert!(p.load.is_empty() && p.install.is_empty());
        fs::create_dir(root.join("unknown")).unwrap();
        std::os::unix::fs::symlink(root.join("unknown"), dev.join("driver")).unwrap();
        let p = discover(&root).unwrap();
        assert!(p.drivers.contains("unknown"));
        assert!(p.load.is_empty() && p.install.is_empty());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn apt_preview_matches_apply_without_mutations() {
        let names = BTreeSet::from(["firmware-realtek".to_owned()]);
        for remove in [false, true] {
            let args = |preview| {
                apt_command(&names, remove, preview)
                    .get_args()
                    .map(|a| a.to_owned())
                    .collect::<Vec<_>>()
            };
            let preview = args(true);
            let actual = args(false);
            let differences = preview
                .iter()
                .zip(&actual)
                .filter(|(a, b)| a != b)
                .collect::<Vec<_>>();
            assert_eq!(differences.len(), 1);
            assert_eq!(differences[0].0, "--simulate");
            assert_eq!(differences[0].1, "-y");
        }
    }
    #[test]
    #[ignore = "requires Debian 13 with a firmware-realtek candidate and no installed copy"]
    fn debian_realtek_simulation() {
        let root = std::env::temp_dir().join(format!("zenit-realtek-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let dev = root.join("bus/pci/devices/synthetic");
        fs::create_dir_all(&dev).unwrap();
        fs::create_dir(root.join("r8169")).unwrap();
        std::os::unix::fs::symlink(root.join("r8169"), dev.join("driver")).unwrap();
        let p = discover(&root).unwrap();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(p.install, BTreeSet::from(["firmware-realtek".to_owned()]));
        let sim = output(&mut apt_command(&p.install, false, true)).unwrap();
        assert!(safe_changes(&sim, &p.install, false));
        assert!(installed("firmware-realtek").is_none());
    }
    #[test]
    fn profiles() {
        assert_eq!(package("amdgpu"), Some("firmware-amd-graphics"));
        assert_eq!(
            package("snd_sof_pci_intel_cnl"),
            Some("firmware-sof-signed")
        );
        assert_eq!(package("unknown"), None);
        assert!(graphics("amdgpu").contains(&"mesa-vulkan-drivers"));
        assert!(graphics("unknown").is_empty());
    }
}
