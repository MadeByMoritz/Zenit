// SPDX-License-Identifier: LicenseRef-MOL-1.0
mod review;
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
    ("rtw88_8821ce", "firmware-realtek"),
    ("rtw88_8723de", "firmware-realtek"),
    ("rtw88_8822be", "firmware-realtek"),
    ("rtw89_8852ae", "firmware-realtek"),
    ("rtw89_8852ce", "firmware-realtek"),
    ("rtw89_8922ae", "firmware-realtek"),
    ("rtl8192ce", "firmware-realtek"),
    ("rtl8192cu", "firmware-realtek"),
    ("rtl8723be", "firmware-realtek"),
    ("rtl8821ae", "firmware-realtek"),
    ("rtl8xxxu", "firmware-realtek"),
    ("rtw88_8822bu", "firmware-realtek"),
    ("rtw88_8821cu", "firmware-realtek"),
    ("ath12k", "firmware-atheros"),
    ("ath12k_pci", "firmware-atheros"),
    ("ath10k_usb", "firmware-atheros"),
    ("ath6kl_sdio", "firmware-atheros"),
    ("ath9k_htc", "firmware-ath9k-htc"),
    ("brcmsmac", "firmware-brcm80211"),
    ("mt7925e", "firmware-mediatek"),
    ("mt7925u", "firmware-mediatek"),
    ("mt7663u", "firmware-mediatek"),
    ("mt76x2u", "firmware-mediatek"),
    ("mt76x0u", "firmware-mediatek"),
    ("mt7615e", "firmware-mediatek"),
    ("nouveau", "firmware-nvidia-graphics"),
    ("snd_soc_skl", "firmware-intel-sound"),
    ("wl18xx", "firmware-ti-connectivity"),
    ("wl12xx", "firmware-ti-connectivity"),
    ("mwifiex_pcie", "firmware-libertas"),
    ("mwifiex_sdio", "firmware-libertas"),
    ("libertas_sdio", "firmware-libertas"),
    ("carl9170", "firmware-carl9170"),
    ("zd1211rw", "firmware-zd1211"),
    ("bnx2", "firmware-bnx2"),
    ("bnx2x", "firmware-bnx2x"),
    ("qla2xxx", "firmware-qlogic"),
    ("thinkpad_acpi", ""),
    ("ideapad_laptop", ""),
    ("dell_laptop", ""),
    ("dell_wmi", ""),
    ("hp_wmi", ""),
    ("asus_wmi", ""),
    ("asus_nb_wmi", ""),
    ("acer_wmi", ""),
    ("msi_wmi", ""),
    ("surface_aggregator", ""),
    ("samsung_laptop", ""),
    ("toshiba_acpi", ""),
    ("panasonic_laptop", ""),
    ("lg_laptop", ""),
    ("huawei_wmi", ""),
    ("gigabyte_wmi", ""),
    ("fujitsu_laptop", ""),
    ("sony_laptop", ""),
    ("chromebook_laptop", ""),
    ("i2c_hid_acpi", ""),
    ("hid_elan", ""),
    ("hid_alps", ""),
    ("hid_lenovo", ""),
    ("hid_logitech_hidpp", ""),
    ("hid_apple", ""),
    ("hid_sony", ""),
    ("hid_microsoft", ""),
    ("hid_asus", ""),
    ("hid_wacom", ""),
    ("wacom", ""),
    ("ax88179_178a", ""),
    ("cdc_ether", ""),
    ("cdc_ncm", ""),
    ("cdc_mbim", ""),
    ("qmi_wwan", ""),
    ("rndis_host", ""),
    ("iwlwifi", "firmware-iwlwifi"),
    ("i915", "firmware-intel-graphics"),
    ("xe", "firmware-intel-graphics"),
    ("amdgpu", "firmware-amd-graphics"),
    ("radeon", "firmware-amd-graphics"),
    ("r8169", "firmware-realtek"),
    ("r8152", "firmware-realtek"),
    ("ath10k_pci", "firmware-atheros"),
    ("ath11k_pci", "firmware-atheros"),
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
    preview: review::Preview,
    undo: review::Preview,
    checks: Option<Vec<review::Check>>,
    drivers: BTreeSet<String>,
    load: BTreeSet<String>,
    ready: BTreeSet<String>,
    install: BTreeSet<String>,
    unavailable: BTreeSet<String>,
    rollback: BTreeMap<String, String>,
    automatic: bool,
    profile: bool,
    sv9: bool,
    laptop: bool,
    platform: BTreeSet<String>,
    cpu: Option<&'static str>,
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
fn microcode(info: &str) -> Option<&'static str> {
    if info
        .lines()
        .filter_map(|line| line.split_once(':'))
        .any(|(k, v)| k.trim() == "flags" && v.split_whitespace().any(|f| f == "hypervisor"))
    {
        return None;
    }
    match info
        .lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim() == "vendor_id")?
        .1
        .trim()
    {
        "AuthenticAMD" => Some("amd64-microcode"),
        "GenuineIntel" => Some("intel-microcode"),
        _ => None,
    }
}
fn discover(root: &Path) -> Result<Plan> {
    let mut p = Plan::default();
    let mut packages = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let chassis = fs::read_to_string(root.join("class/dmi/id/chassis_type")).unwrap_or_default();
    p.laptop = matches!(chassis.trim(), "8" | "9" | "10" | "14" | "30" | "31" | "32")
        || root
            .join("class/power_supply")
            .read_dir()
            .is_ok_and(|mut d| {
                d.any(|e| e.is_ok_and(|v| v.file_name().to_string_lossy().starts_with("BAT")))
            });
    if root == Path::new("/sys") && p.laptop {
        p.cpu = microcode(&fs::read_to_string("/proc/cpuinfo").unwrap_or_default());
        if let Some(pkg) = p.cpu {
            packages.insert(pkg);
        }
    }
    for bus in [
        "pci", "usb", "hid", "sdio", "platform", "acpi", "i2c", "wmi",
    ] {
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
                if bus == "acpi" && !p.laptop {
                    continue;
                }
                let alias = fs::read_to_string(path.join("modalias")).unwrap_or_default();
                let alias = alias.trim();
                if !alias.starts_with(&format!("{bus}:"))
                    || !super::is_safe_modalias(alias)
                    || alias.len() > 512
                    || !seen.insert(alias.to_owned())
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
                if matches!(bus, "acpi" | "platform" | "wmi") {
                    if !RULES.iter().any(|r| r.0 == m) && package(&m).is_none() {
                        continue;
                    }
                    p.platform.insert(m.clone());
                }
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
    // A single physical device can be represented on both ACPI and I2C.
    // Loading an already resident module cannot repair an unbound alias.
    p.load
        .retain(|name| !p.drivers.contains(name) && !root.join("module").join(name).exists());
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
        return Err(crate::text(
            "APT würde weitere Pakete ändern; bitte von Hand prüfen",
            "APT would change additional packages; review manually",
        )
        .into());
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
fn valid_undo(last: &BTreeMap<String, String>) -> bool {
    last.iter().all(|(name, v)| {
        !name.is_empty()
            && (graphics("i915").contains(&name.as_str())
                || matches!(
                    name.as_str(),
                    "firmware-sof-signed" | "intel-microcode" | "amd64-microcode"
                )
                || RULES.iter().any(|r| r.1 == name))
            && installed(name).as_ref() == Some(v)
    })
}
fn update(action: &str) -> Result<()> {
    if output(cmd("/usr/bin/id").arg("-u"))?.trim() != "0" {
        return Err(crate::text(
            "dafür sind Administratorrechte nötig",
            "administrator permission required",
        )
        .into());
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
                return Err(crate::text(
                    "keine Installation zum Zurücknehmen",
                    "no installation to undo",
                )
                .into());
            }
            if !valid_undo(&last) {
                return Err(crate::text(
                    "das Paket hat sich seit der Installation geändert",
                    "package changed since installation",
                )
                .into());
            }
            let names = last.into_keys().collect();
            if review::preview(&names, true).state != "ready" {
                return Err(crate::text(
                    "APT kann diese Pakete nicht gefahrlos entfernen",
                    "APT cannot safely remove these packages",
                )
                .into());
            }
            output(cmd("/usr/bin/systemctl").args(["disable", "--now", "zenit-auto.timer"]))?;
            marker(AUTO, false)?;
            apt(&names, true)?;
            save(&BTreeMap::new())
        }
        "automatic" if !Path::new(AUTO).exists() => Ok(()),
        "automatic" | "apply" => {
            let mut run = review::Run::default();
            let result = apply(&mut run);
            if action == "automatic" {
                run.record(result)
            } else {
                result
            }
        }
        _ => Err(crate::text("unbekannte Aktion", "unknown action").into()),
    }
}
fn apply(run: &mut review::Run) -> Result<()> {
    let p = plan()?;
    run.unavailable = p.unavailable.len();
    if p.install.iter().any(|name| installed(name).is_some()) {
        return Err(crate::text(
            "der Paketzustand hat sich geändert; bitte neu einlesen",
            "package state changed; rescan",
        )
        .into());
    }
    let result = apt(&p.install, false);
    run.blocked = matches!(&result,Err(e) if e.starts_with("APT would"));
    let added: BTreeMap<_, _> = p
        .install
        .iter()
        .filter_map(|n| installed(n).map(|v| (n.clone(), v)))
        .collect();
    run.installed = added.len();
    if !added.is_empty() {
        save(&added)?;
    }
    result?;
    if added.len() != p.install.len() {
        return Err(crate::text("Installation unvollständig", "installation incomplete").into());
    }
    let verify_modules = !p.load.is_empty();
    let count = p.load.len();
    for name in p.load {
        output(cmd("/usr/sbin/modprobe").args(["--use-blacklist", "--ignore-install", &name]))?;
    }
    if verify_modules {
        let pending = discover(Path::new("/sys"))?.load;
        if !pending.is_empty() {
            return Err(localized!(
                "nach dem Laden weiterhin ohne Treiber: {pending:?}",
                "still unbound after load: {pending:?}"
            ));
        }
    }
    run.modules = count;
    if p.profile && p.sv9 {
        super::touchpad::run(false, true)?;
    }
    if !p.unavailable.is_empty() {
        run.missing = true;
        return Err(localized!(
            "APT bietet diese Pakete nicht an: {:?}",
            "missing APT candidates: {:?}",
            p.unavailable
        ));
    }
    Ok(())
}
pub fn run(action: &str) -> Result<()> {
    if action == "plan" {
        let mut p = plan()?;
        review::attach(&mut p);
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
        assert_eq!(review::preview(&p.install, false).state, "ready");
        assert!(installed("firmware-realtek").is_none());
    }
    #[test]
    fn reject_unknown_undo() {
        assert!(!valid_undo(&BTreeMap::from([(
            "unrelated-package".into(),
            "1".into()
        )])));
    }
    #[test]
    fn platform_and_microcode() {
        assert_eq!(
            microcode("vendor_id : GenuineIntel"),
            Some("intel-microcode")
        );
        assert_eq!(
            microcode("vendor_id : AuthenticAMD"),
            Some("amd64-microcode")
        );
        assert_eq!(
            microcode("vendor_id : GenuineIntel\nflags : hypervisor"),
            None
        );
        assert_eq!(microcode("vendor_id : unknown"), None);
        let unique: BTreeSet<_> = RULES.iter().map(|r| r.0).collect();
        assert_eq!(unique.len(), RULES.len());
        assert_eq!(package("thinkpad_acpi"), Some(""));
        assert_eq!(package("rtw89_8852ae"), Some("firmware-realtek"));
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
