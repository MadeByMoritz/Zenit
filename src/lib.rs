// SPDX-License-Identifier: LicenseRef-MOL-1.0
pub mod locale;

fn text(de: &'static str, en: &'static str) -> &'static str {
    if locale::german() {
        de
    } else {
        en
    }
}
/// `format!` with the German or the English wording.
macro_rules! localized {
    ($de:literal, $en:literal) => {
        if crate::locale::german() {
            format!($de)
        } else {
            format!($en)
        }
    };
}
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const INVENTORY_SCHEMA: &str = "zenit-inventory-v1";
pub const FIRMWARE_SCHEMA: &str = "zenit-firmware-v1";

#[derive(Serialize)]
pub struct Inventory {
    pub schema_version: &'static str,
    pub devices: Vec<Device>,
    pub temperature_sensors: Vec<TemperatureSensor>,
    pub module_resolutions: Vec<ModuleResolution>,
    pub warnings: Vec<String>,
}

#[derive(Serialize)]
pub struct TemperatureSensor {
    pub source: String,
    pub id: String,
    pub name: Option<String>,
    pub temperature_millicelsius: i32,
}

#[derive(Serialize)]
pub struct ModuleResolution {
    pub module: String,
    pub available: bool,
    pub built_in: bool,
    pub blacklisted: bool,
    pub loaded: Option<bool>,
    pub dependencies: Vec<String>,
    pub blacklisted_dependencies: Vec<String>,
    pub loaded_dependencies: Option<Vec<String>>,
}

#[derive(Serialize)]
pub struct Device {
    pub source: String,
    pub id: String,
    pub name: Option<String>,
    pub manufacturer: Option<String>,
    pub vendor_id: Option<String>,
    pub product_id: Option<String>,
    pub class: Option<String>,
    pub kind: Option<String>,
    pub status: Option<String>,
    pub health: Option<String>,
    pub technology: Option<String>,
    pub capacity_percent: Option<u8>,
    pub online: Option<bool>,
    pub energy_now_microwatt_hours: Option<u64>,
    pub energy_full_microwatt_hours: Option<u64>,
    pub power_now_microwatts: Option<u64>,
    pub voltage_now_microvolts: Option<u64>,
    pub cycle_count: Option<u64>,
    pub rfkill_soft_blocked: Option<bool>,
    pub rfkill_hard_blocked: Option<bool>,
    pub operational_state: Option<String>,
    pub carrier: Option<bool>,
    pub speed_mbps: Option<u32>,
    pub wireless: Option<bool>,
    pub driver: Option<String>,
    pub driver_module: Option<String>,
    pub candidate_drivers: Vec<String>,
    pub blacklisted_candidates: Vec<String>,
    #[serde(skip)]
    pub modalias: Option<String>,
}

#[derive(Serialize)]
pub struct FirmwareInventory {
    pub schema_version: &'static str,
    pub cpu_microcode: CpuMicrocode,
    pub secure_boot_enabled: Option<bool>,
    pub kernel_lockdown_mode: Option<String>,
    pub modules: Vec<ModuleFirmware>,
    pub warnings: Vec<String>,
}

#[derive(Serialize)]
pub struct CpuMicrocode {
    pub processor_count: usize,
    pub revisions: Vec<String>,
}

#[derive(Serialize)]
pub struct ModuleFirmware {
    pub module: String,
    pub metadata_available: bool,
    pub files: Vec<FirmwareFile>,
}

#[derive(Serialize)]
pub struct FirmwareFile {
    pub name: String,
    pub present: bool,
}

pub fn parse_cpu_microcode(cpuinfo: &str) -> CpuMicrocode {
    let mut processor_count = 0_usize;
    let mut revisions = HashSet::new();

    for line in cpuinfo.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        match key.trim() {
            "processor" if value.trim().parse::<usize>().is_ok() => {
                processor_count = processor_count.saturating_add(1);
            }
            "microcode" => {
                let revision = value.trim();
                if let Some(hex) = revision
                    .strip_prefix("0x")
                    .or_else(|| revision.strip_prefix("0X"))
                {
                    if !hex.is_empty() && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                        revisions.insert(revision.to_ascii_lowercase());
                    }
                }
            }
            _ => {}
        }
    }

    let mut revisions: Vec<_> = revisions.into_iter().collect();
    revisions.sort_unstable();
    CpuMicrocode {
        processor_count,
        revisions,
    }
}

pub fn parse_uefi_boolean_variable(data: &[u8]) -> Option<bool> {
    if data.len() != 5 {
        return None;
    }
    match data[4] {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

pub fn parse_kernel_lockdown_mode(value: &str) -> Option<String> {
    let mode = value
        .split_ascii_whitespace()
        .find_map(|field| field.strip_prefix('[')?.strip_suffix(']'))?;
    matches!(mode, "none" | "integrity" | "confidentiality").then(|| mode.to_owned())
}

#[derive(Debug)]
pub enum InventoryError {
    SysfsUnavailable,
    Io(io::Error),
}

struct CharacterClass {
    after: usize,
    negate: bool,
    ranges: Vec<(u8, u8)>,
}

impl std::fmt::Display for InventoryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SysfsUnavailable => {
                write!(formatter, "sysfs root is not an accessible directory")
            }
            Self::Io(error) => write!(formatter, "could not read sysfs: {error}"),
        }
    }
}

impl std::error::Error for InventoryError {}

impl From<io::Error> for InventoryError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub fn collect_inventory(sysfs_root: &Path) -> Result<Inventory, InventoryError> {
    collect_inventory_with_options(sysfs_root, false)
}

pub fn collect_inventory_with_hardware_ids(sysfs_root: &Path) -> Result<Inventory, InventoryError> {
    collect_inventory_with_options(sysfs_root, true)
}

fn collect_inventory_with_options(
    sysfs_root: &Path,
    include_hardware_ids: bool,
) -> Result<Inventory, InventoryError> {
    if !sysfs_root.is_dir() {
        return Err(InventoryError::SysfsUnavailable);
    }
    let bus_root = sysfs_root.join("bus");
    let class_root = sysfs_root.join("class");
    if !bus_root.is_dir() && !class_root.is_dir() {
        return Err(InventoryError::SysfsUnavailable);
    }

    let mut devices = Vec::new();
    let mut warnings = Vec::new();
    collect_bus_devices(&bus_root, &mut devices, &mut warnings, include_hardware_ids)?;
    collect_class_devices(
        &class_root,
        &mut devices,
        &mut warnings,
        include_hardware_ids,
    );
    let temperature_sensors = collect_temperature_sensors(sysfs_root, &mut warnings);

    devices.sort_by(|left, right| (&left.source, &left.id).cmp(&(&right.source, &right.id)));
    let mut temperature_sensors = temperature_sensors;
    temperature_sensors.sort_by(|left, right| {
        (&left.source, &left.name, left.temperature_millicelsius).cmp(&(
            &right.source,
            &right.name,
            right.temperature_millicelsius,
        ))
    });

    Ok(Inventory {
        schema_version: INVENTORY_SCHEMA,
        devices,
        temperature_sensors,
        module_resolutions: Vec::new(),
        warnings,
    })
}

pub fn apply_module_alias_database(inventory: &mut Inventory, aliases: &str) {
    let mut resolved = HashMap::new();
    for device in &mut inventory.devices {
        if device.driver.is_some() {
            continue;
        }
        let Some(modalias) = device.modalias.as_deref() else {
            continue;
        };
        if modalias.len() > 4096 || !modalias.is_ascii() {
            continue;
        }
        let modules = resolved
            .entry(modalias.to_owned())
            .or_insert_with(|| resolve_module_alias(modalias, aliases));
        device.candidate_drivers.clone_from(modules);
    }
}

pub fn apply_module_blacklist(inventory: &mut Inventory, configuration: &str) {
    let blacklisted = parse_module_blacklist(configuration);
    for device in &mut inventory.devices {
        device.blacklisted_candidates = device
            .candidate_drivers
            .iter()
            .filter(|module| blacklisted.contains(&normalize_module_name(module)))
            .cloned()
            .collect();
    }
    for resolution in &mut inventory.module_resolutions {
        resolution.blacklisted = blacklisted.contains(&normalize_module_name(&resolution.module));
        resolution.blacklisted_dependencies = resolution
            .dependencies
            .iter()
            .filter(|module| blacklisted.contains(&normalize_module_name(module)))
            .cloned()
            .collect();
    }
}

pub fn parse_module_blacklist(configuration: &str) -> HashSet<String> {
    configuration
        .lines()
        .filter_map(|line| {
            let directive = line
                .split('#')
                .next()?
                .split_ascii_whitespace()
                .collect::<Vec<_>>();
            if directive.first().copied() != Some("blacklist") || directive.len() != 2 {
                return None;
            }
            let module = directive[1];
            is_module_name(module).then(|| normalize_module_name(module))
        })
        .collect()
}

pub fn resolve_module_alias(modalias: &str, alias_database: &str) -> Vec<String> {
    if modalias.is_empty() || modalias.len() > 4096 || !modalias.is_ascii() {
        return Vec::new();
    }

    let mut modules = HashSet::new();
    for line in alias_database.lines() {
        let mut fields = line.split_ascii_whitespace();
        if fields.next() != Some("alias") {
            continue;
        }
        let (Some(pattern), Some(module)) = (fields.next(), fields.next()) else {
            continue;
        };
        if fields.next().is_some()
            || pattern.len() > 4096
            || !pattern.is_ascii()
            || !is_module_name(module)
        {
            continue;
        }
        if alias_pattern_matches(pattern.as_bytes(), modalias.as_bytes()) {
            modules.insert(module.to_owned());
        }
    }

    let mut modules: Vec<_> = modules.into_iter().collect();
    modules.sort_unstable();
    modules
}

fn is_module_name(module: &str) -> bool {
    !module.is_empty()
        && module
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn normalize_module_name(module: &str) -> String {
    module.replace('-', "_")
}

pub fn is_valid_module_name(module: &str) -> bool {
    is_module_name(module)
}

pub fn valid_firmware_name(name: &str) -> bool {
    if name.is_empty()
        || name.len() > 4096
        || name.contains('\\')
        || name.chars().any(char::is_control)
    {
        return false;
    }

    let path = Path::new(name);
    !path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, std::path::Component::Normal(_)))
}

fn alias_pattern_matches(pattern: &[u8], value: &[u8]) -> bool {
    let (mut pattern_index, mut value_index) = (0, 0);
    let mut last_star = None;
    let mut star_value_index = 0;

    while value_index < value.len() {
        if pattern_index == pattern.len() {
            if let Some(star_index) = last_star {
                star_value_index += 1;
                value_index = star_value_index;
                pattern_index = star_index + 1;
                continue;
            }
            return false;
        }

        match pattern[pattern_index] {
            b'*' => {
                last_star = Some(pattern_index);
                pattern_index += 1;
                star_value_index = value_index;
            }
            b'?' => {
                pattern_index += 1;
                value_index += 1;
            }
            b'[' => {
                if let Some(class) = parse_character_class(pattern, pattern_index) {
                    let inside = class
                        .ranges
                        .iter()
                        .any(|(start, end)| (*start..=*end).contains(&value[value_index]));
                    if inside != class.negate {
                        pattern_index = class.after;
                        value_index += 1;
                    } else if let Some(star_index) = last_star {
                        star_value_index += 1;
                        value_index = star_value_index;
                        pattern_index = star_index + 1;
                    } else {
                        return false;
                    }
                } else if value[value_index] == b'[' {
                    pattern_index += 1;
                    value_index += 1;
                } else if let Some(star_index) = last_star {
                    star_value_index += 1;
                    value_index = star_value_index;
                    pattern_index = star_index + 1;
                } else {
                    return false;
                }
            }
            b'\\' if pattern_index + 1 < pattern.len() => {
                if pattern[pattern_index + 1] == value[value_index] {
                    pattern_index += 2;
                    value_index += 1;
                } else if let Some(star_index) = last_star {
                    star_value_index += 1;
                    value_index = star_value_index;
                    pattern_index = star_index + 1;
                } else {
                    return false;
                }
            }
            literal if literal == value[value_index] => {
                pattern_index += 1;
                value_index += 1;
            }
            _ if last_star.is_some() => {
                let star_index = last_star.expect("checked above");
                star_value_index += 1;
                value_index = star_value_index;
                pattern_index = star_index + 1;
            }
            _ => return false,
        }
    }

    pattern[pattern_index..]
        .iter()
        .all(|character| *character == b'*')
}

fn parse_character_class(pattern: &[u8], start: usize) -> Option<CharacterClass> {
    let mut index = start + 1;
    let negate = matches!(pattern.get(index), Some(b'!' | b'^'));
    if negate {
        index += 1;
    }
    let mut ranges = Vec::new();
    let mut closed = false;

    while index < pattern.len() {
        if pattern[index] == b']' && !ranges.is_empty() {
            index += 1;
            closed = true;
            break;
        }

        let first = if pattern[index] == b'\\' && index + 1 < pattern.len() {
            index += 1;
            pattern[index]
        } else {
            pattern[index]
        };
        index += 1;

        if index + 1 < pattern.len() && pattern[index] == b'-' && pattern[index + 1] != b']' {
            let last = pattern[index + 1];
            ranges.push((first.min(last), first.max(last)));
            index += 2;
        } else {
            ranges.push((first, first));
        }
    }

    closed.then_some(CharacterClass {
        after: index,
        negate,
        ranges,
    })
}

fn collect_bus_devices(
    bus_root: &Path,
    devices: &mut Vec<Device>,
    warnings: &mut Vec<String>,
    include_hardware_ids: bool,
) -> Result<(), InventoryError> {
    let buses = match fs::read_dir(bus_root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };

    for bus in buses {
        let bus = match bus {
            Ok(entry) => entry,
            Err(_) => {
                warnings.push(
                    text(
                        "Ein Eintrag der Busse in sysfs ließ sich nicht lesen.",
                        "A sysfs bus entry could not be read.",
                    )
                    .to_owned(),
                );
                continue;
            }
        };
        let bus_name = sanitize(&bus.file_name().to_string_lossy());
        let entries = match fs::read_dir(bus.path().join("devices")) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => {
                warnings.push(localized!(
                    "Die Geräte am Bus {bus_name} ließen sich nicht lesen.",
                    "Devices on the {bus_name} bus could not be read."
                ));
                continue;
            }
        };

        for entry in entries {
            match entry {
                Ok(entry) => devices.push(read_device(
                    format!("bus/{bus_name}"),
                    entry.file_name().to_string_lossy().into_owned(),
                    entry.path(),
                    include_hardware_ids,
                )),
                Err(_) => warnings.push(localized!(
                    "Ein Gerät am Bus {bus_name} ließ sich nicht lesen.",
                    "A device entry on the {bus_name} bus could not be read."
                )),
            }
        }
    }

    Ok(())
}

fn collect_class_devices(
    class_root: &Path,
    devices: &mut Vec<Device>,
    warnings: &mut Vec<String>,
    include_hardware_ids: bool,
) {
    let classes = match fs::read_dir(class_root) {
        Ok(classes) => classes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return,
        Err(_) => {
            warnings.push(
                text(
                    "Die Geräteklassen in sysfs ließen sich nicht lesen.",
                    "The sysfs device classes could not be read.",
                )
                .to_owned(),
            );
            return;
        }
    };

    for class in classes {
        let class = match class {
            Ok(class) => class,
            Err(_) => {
                warnings.push(
                    text(
                        "Ein Eintrag der Geräteklassen in sysfs ließ sich nicht lesen.",
                        "A sysfs device class entry could not be read.",
                    )
                    .to_owned(),
                );
                continue;
            }
        };
        let class_name = sanitize(&class.file_name().to_string_lossy());
        let entries = match fs::read_dir(class.path()) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => {
                warnings.push(localized!(
                    "Die Geräteklasse {class_name} in sysfs ließ sich nicht lesen.",
                    "The sysfs {class_name} device class could not be read."
                ));
                continue;
            }
        };

        for entry in entries {
            match entry {
                Ok(entry) if entry.path().is_dir() => {
                    devices.push(read_device(
                        format!("class/{class_name}"),
                        entry.file_name().to_string_lossy().into_owned(),
                        entry.path(),
                        include_hardware_ids,
                    ));
                }
                Ok(_) => {}
                Err(_) => warnings.push(localized!(
                    "Ein Eintrag der Geräteklasse {class_name} in sysfs ließ sich nicht lesen.",
                    "An entry in the sysfs {class_name} device class could not be read."
                )),
            }
        }
    }
}

fn collect_temperature_sensors(
    sysfs_root: &Path,
    warnings: &mut Vec<String>,
) -> Vec<TemperatureSensor> {
    const MAX_SENSORS: usize = 4096;
    let mut sensors = Vec::new();

    for path in class_entry_paths(sysfs_root, "thermal", warnings) {
        let Some(temperature_millicelsius) = read_temperature(&path, "temp") else {
            continue;
        };
        if sensors.len() >= MAX_SENSORS {
            warnings.push(text("Es gibt mehr Temperatursensoren, als Zenit aufnimmt; die Liste ist unvollständig.", "Temperature sensor inventory reached its entry limit.").to_owned());
            return sensors;
        }
        sensors.push(TemperatureSensor {
            source: "class/thermal".to_owned(),
            id: "<redacted>".to_owned(),
            name: first_attribute(&path, &["type", "name"]),
            temperature_millicelsius,
        });
    }

    for path in class_entry_paths(sysfs_root, "hwmon", warnings) {
        let chip_name = read_attribute(&path, "name");
        let entries = match fs::read_dir(&path) {
            Ok(entries) => entries,
            Err(_) => {
                warnings.push(
                    text(
                        "Das Verzeichnis eines Sensors (hwmon) ließ sich nicht lesen.",
                        "A hardware-monitor sensor directory could not be read.",
                    )
                    .to_owned(),
                );
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    warnings.push(
                        text(
                            "Der Eintrag eines Sensors (hwmon) ließ sich nicht lesen.",
                            "A hardware-monitor sensor entry could not be read.",
                        )
                        .to_owned(),
                    );
                    continue;
                }
            };
            let file_name = entry.file_name();
            let Some(channel) = file_name
                .to_string_lossy()
                .strip_prefix("temp")
                .and_then(|name| name.strip_suffix("_input"))
                .filter(|channel| {
                    !channel.is_empty() && channel.bytes().all(|b| b.is_ascii_digit())
                })
                .map(str::to_owned)
            else {
                continue;
            };
            let Some(temperature_millicelsius) =
                read_temperature(&path, &format!("temp{channel}_input"))
            else {
                continue;
            };
            if sensors.len() >= MAX_SENSORS {
                warnings.push(text("Es gibt mehr Temperatursensoren, als Zenit aufnimmt; die Liste ist unvollständig.", "Temperature sensor inventory reached its entry limit.").to_owned());
                return sensors;
            }
            sensors.push(TemperatureSensor {
                source: "class/hwmon".to_owned(),
                id: "<redacted>".to_owned(),
                name: read_attribute(&path, &format!("temp{channel}_label"))
                    .or_else(|| chip_name.clone()),
                temperature_millicelsius,
            });
        }
    }

    sensors
}

fn class_entry_paths(sysfs_root: &Path, class: &str, warnings: &mut Vec<String>) -> Vec<PathBuf> {
    const MAX_CLASS_ENTRIES: usize = 8192;
    let root = sysfs_root.join("class").join(class);
    let entries = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(_) => {
            warnings.push(localized!(
                "Die Klasse {class} in sysfs ließ sich nicht lesen.",
                "The sysfs {class} class could not be read."
            ));
            return Vec::new();
        }
    };

    let mut paths = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) if entry.path().is_dir() => {
                if paths.len() >= MAX_CLASS_ENTRIES {
                    warnings.push(localized!("Die Klasse {class} in sysfs hat mehr Einträge, als Zenit aufnimmt; die Liste ist unvollständig.", "The sysfs {class} class reached its entry limit."));
                    break;
                }
                paths.push(entry.path());
            }
            Ok(_) => {}
            Err(_) => {
                warnings.push(localized!(
                    "Ein Eintrag der Klasse {class} in sysfs ließ sich nicht lesen.",
                    "An entry in the sysfs {class} class could not be read."
                ));
            }
        }
    }
    paths
}

fn read_temperature(path: &Path, attribute: &str) -> Option<i32> {
    let temperature = read_attribute(path, attribute)?.parse::<i64>().ok()?;
    (-273_150..=1_000_000)
        .contains(&temperature)
        .then_some(temperature as i32)
}

fn read_device(source: String, id: String, path: PathBuf, include_hardware_ids: bool) -> Device {
    let physical_path = fs::canonicalize(path.join("device")).unwrap_or_else(|_| path.clone());
    let name = first_attribute(
        &path,
        &[
            "product",
            "product_name",
            "name",
            "model_name",
            "model",
            "board_name",
            "label",
        ],
    )
    .or_else(|| {
        first_attribute(
            &physical_path,
            &[
                "product",
                "product_name",
                "name",
                "model_name",
                "model",
                "board_name",
                "label",
            ],
        )
    });
    let manufacturer = first_attribute(
        &path,
        &["manufacturer", "vendor_name", "sys_vendor", "board_vendor"],
    )
    .or_else(|| {
        first_attribute(
            &physical_path,
            &["manufacturer", "vendor_name", "sys_vendor", "board_vendor"],
        )
    });
    let modalias = first_attribute(&path, &["modalias"])
        .or_else(|| first_attribute(&physical_path, &["modalias"]));
    let driver_path = find_driver_path(&path);
    let is_network_interface = source == "class/net";
    let is_rfkill_device = source == "class/rfkill";
    let is_power_supply = source == "class/power_supply";

    Device {
        source,
        id: if include_hardware_ids {
            sanitize(&id)
        } else {
            "<redacted>".to_owned()
        },
        name,
        manufacturer,
        vendor_id: include_hardware_ids
            .then(|| {
                first_attribute(&path, &["vendor", "idVendor"])
                    .or_else(|| first_attribute(&physical_path, &["vendor", "idVendor"]))
            })
            .flatten(),
        product_id: include_hardware_ids
            .then(|| {
                first_attribute(&path, &["device", "idProduct"])
                    .or_else(|| first_attribute(&physical_path, &["device", "idProduct"]))
            })
            .flatten(),
        class: first_attribute(&path, &["class", "bDeviceClass"])
            .or_else(|| first_attribute(&physical_path, &["class", "bDeviceClass"])),
        kind: first_attribute(&path, &["type"])
            .or_else(|| first_attribute(&physical_path, &["type"])),
        status: first_attribute(&path, &["status"])
            .or_else(|| first_attribute(&physical_path, &["status"])),
        health: is_power_supply
            .then(|| first_attribute(&path, &["health"]))
            .flatten(),
        technology: is_power_supply
            .then(|| first_attribute(&path, &["technology"]))
            .flatten(),
        capacity_percent: first_attribute(&path, &["capacity"])
            .or_else(|| first_attribute(&physical_path, &["capacity"]))
            .and_then(|value| value.parse::<u8>().ok())
            .filter(|value| *value <= 100),
        online: first_attribute(&path, &["online"])
            .or_else(|| first_attribute(&physical_path, &["online"]))
            .and_then(|value| match value.as_str() {
                "0" => Some(false),
                "1" => Some(true),
                _ => None,
            }),
        energy_now_microwatt_hours: is_power_supply
            .then(|| read_unsigned_attribute(&path, "energy_now"))
            .flatten(),
        energy_full_microwatt_hours: is_power_supply
            .then(|| read_unsigned_attribute(&path, "energy_full"))
            .flatten(),
        power_now_microwatts: is_power_supply
            .then(|| read_unsigned_attribute(&path, "power_now"))
            .flatten(),
        voltage_now_microvolts: is_power_supply
            .then(|| read_unsigned_attribute(&path, "voltage_now"))
            .flatten(),
        cycle_count: is_power_supply
            .then(|| read_unsigned_attribute(&path, "cycle_count"))
            .flatten(),
        rfkill_soft_blocked: is_rfkill_device
            .then(|| read_boolean_attribute(&path, "soft"))
            .flatten(),
        rfkill_hard_blocked: is_rfkill_device
            .then(|| read_boolean_attribute(&path, "hard"))
            .flatten(),
        operational_state: first_attribute(&path, &["operstate"]),
        carrier: first_attribute(&path, &["carrier"]).and_then(|value| match value.as_str() {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        }),
        speed_mbps: first_attribute(&path, &["speed"])
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|value| *value > 0),
        wireless: is_network_interface.then(|| path.join("wireless").is_dir()),
        driver: driver_path
            .as_ref()
            .and_then(|driver_path| driver_path.file_name())
            .map(|name| sanitize(&name.to_string_lossy())),
        driver_module: driver_path
            .as_ref()
            .and_then(|driver_path| link_name(&driver_path.join("module"))),
        candidate_drivers: Vec::new(),
        blacklisted_candidates: Vec::new(),
        modalias,
    }
}

fn read_boolean_attribute(path: &Path, attribute: &str) -> Option<bool> {
    match fs::read_to_string(path.join(attribute)).ok()?.trim() {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

fn read_unsigned_attribute(path: &Path, attribute: &str) -> Option<u64> {
    read_attribute(path, attribute)?.parse::<u64>().ok()
}

fn first_attribute(path: &Path, attributes: &[&str]) -> Option<String> {
    attributes
        .iter()
        .find_map(|attribute| read_attribute(path, attribute))
}

fn read_attribute(path: &Path, attribute: &str) -> Option<String> {
    let value = fs::read_to_string(path.join(attribute)).ok()?;
    let value = sanitize(&value);
    (!value.is_empty()).then(|| value.to_owned())
}

fn sanitize(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

fn find_driver_path(path: &Path) -> Option<PathBuf> {
    fs::canonicalize(path.join("driver")).ok().or_else(|| {
        let device_path = fs::canonicalize(path.join("device")).ok()?;
        fs::canonicalize(device_path.join("driver")).ok()
    })
}

fn link_name(path: &Path) -> Option<String> {
    fs::read_link(path)
        .ok()?
        .file_name()
        .map(|name| sanitize(&name.to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock is after Unix epoch")
                .as_nanos();
            let path =
                std::env::temp_dir().join(format!("zenit-test-{}-{nonce}", std::process::id()));
            fs::create_dir_all(&path).expect("create fixture root");
            Self(path)
        }

        fn root(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write(path: &Path, contents: &str) {
        fs::create_dir_all(path.parent().expect("attribute parent exists"))
            .expect("create attribute parent");
        fs::write(path, contents).expect("write fixture attribute");
    }

    #[test]
    fn finds_bus_devices_and_bound_driver_without_collecting_serials() {
        let fixture = Fixture::new();
        let device = fixture.root().join("devices/pci0000:00/0000:00:02.0");
        let driver = fixture.root().join("bus/pci/drivers/i915");
        fs::create_dir_all(&device).expect("create device");
        fs::create_dir_all(&driver).expect("create driver");
        fs::create_dir_all(fixture.root().join("bus/pci/devices")).expect("create bus device list");
        symlink(&device, fixture.root().join("bus/pci/devices/0000:00:02.0")).expect("link device");
        symlink(&driver, device.join("driver")).expect("link driver");
        let module = fixture.root().join("module/i915");
        fs::create_dir_all(&module).expect("create module");
        symlink(&module, driver.join("module")).expect("link driver module");
        write(&device.join("vendor"), "0x8086\n");
        write(&device.join("device"), "0x1234\n");
        write(&device.join("class"), "0x030000\n");
        write(&device.join("serial"), "must-not-be-exported\n");
        write(&device.join("product"), "Adapter\u{1b}[31m");
        write(&device.join("modalias"), "pci:v00008086d00001234");

        let inventory =
            collect_inventory_with_hardware_ids(fixture.root()).expect("collect inventory");
        let device = inventory
            .devices
            .iter()
            .find(|device| device.id == "0000:00:02.0")
            .expect("PCI device is present");

        assert_eq!(device.source, "bus/pci");
        assert_eq!(device.vendor_id.as_deref(), Some("0x8086"));
        assert_eq!(device.product_id.as_deref(), Some("0x1234"));
        assert_eq!(device.class.as_deref(), Some("0x030000"));
        assert_eq!(device.driver.as_deref(), Some("i915"));
        assert_eq!(device.driver_module.as_deref(), Some("i915"));
        assert_eq!(device.name.as_deref(), Some("Adapter [31m"));
        assert!(device.candidate_drivers.is_empty());
        let json = serde_json::to_string(&inventory).expect("serialize inventory");
        assert!(!json.contains("must-not-be-exported"));
        assert!(!json.contains("pci:v00008086d00001234"));
    }

    #[test]
    fn finds_usb_class_devices_and_driver_through_device_link() {
        let fixture = Fixture::new();
        let target = fixture.root().join("devices/pci0000:00/usb1/1-2");
        let usb_class = fixture.root().join("class/net/eth0");
        let driver = fixture.root().join("bus/usb/drivers/usb-storage");
        fs::create_dir_all(&target).expect("create device");
        fs::create_dir_all(&driver).expect("create driver");
        fs::create_dir_all(&usb_class).expect("create class entry");
        fs::create_dir_all(fixture.root().join("bus/usb/devices"))
            .expect("create USB bus device list");
        symlink(&target, fixture.root().join("bus/usb/devices/1-2")).expect("link USB device");
        symlink(&driver, target.join("driver")).expect("link driver");
        write(&target.join("manufacturer"), "Example Vendor");
        write(&target.join("product"), "Example Adapter");
        write(&target.join("idVendor"), "1234");
        write(&target.join("idProduct"), "abcd");
        write(&target.join("bDeviceClass"), "00");
        symlink(&target, usb_class.join("device")).expect("link physical device");

        let inventory =
            collect_inventory_with_hardware_ids(fixture.root()).expect("collect inventory");
        let usb = inventory
            .devices
            .iter()
            .find(|device| device.source == "class/net" && device.id == "eth0")
            .expect("network class entry is present");

        assert_eq!(usb.name.as_deref(), Some("Example Adapter"));
        assert_eq!(usb.vendor_id.as_deref(), Some("1234"));
        assert_eq!(usb.product_id.as_deref(), Some("abcd"));
        assert_eq!(usb.driver.as_deref(), Some("usb-storage"));
        assert!(inventory
            .devices
            .iter()
            .any(|device| device.source == "bus/usb" && device.id == "1-2"));
    }

    #[test]
    fn discovers_classes_without_a_predefined_allowlist() {
        let fixture = Fixture::new();
        let custom_class_device = fixture.root().join("class/example-class/device-1");
        fs::create_dir_all(&custom_class_device).expect("create custom class device");
        write(&custom_class_device.join("name"), "Example Device");

        let inventory = collect_inventory(fixture.root()).expect("collect inventory");
        assert!(inventory.devices.iter().any(|device| {
            device.source == "class/example-class"
                && device.id == "<redacted>"
                && device.name.as_deref() == Some("Example Device")
        }));
    }

    #[test]
    fn reads_dmi_manufacturer_and_model_without_serials() {
        let fixture = Fixture::new();
        let dmi = fixture.root().join("class/dmi/id");
        fs::create_dir_all(&dmi).expect("create DMI sysfs class");
        write(&dmi.join("sys_vendor"), "Example Systems");
        write(&dmi.join("product_name"), "Example Laptop");
        write(&dmi.join("product_serial"), "private-serial-value");

        let inventory = collect_inventory(fixture.root()).expect("collect inventory");
        let device = inventory
            .devices
            .iter()
            .find(|device| device.source == "class/dmi")
            .expect("DMI identity entry is present");
        assert_eq!(device.name.as_deref(), Some("Example Laptop"));
        assert_eq!(device.manufacturer.as_deref(), Some("Example Systems"));
        let json = serde_json::to_string(&inventory).expect("serialize inventory");
        assert!(!json.contains("private-serial-value"));
    }

    #[test]
    fn reads_power_supply_state_with_validated_capacity() {
        let fixture = Fixture::new();
        let battery = fixture.root().join("class/power_supply/BAT0");
        fs::create_dir_all(&battery).expect("create power supply");
        write(&battery.join("type"), "Battery");
        write(&battery.join("status"), "Discharging");
        write(&battery.join("health"), "Good");
        write(&battery.join("technology"), "Li-ion");
        write(&battery.join("capacity"), "76");
        write(&battery.join("online"), "1");
        write(&battery.join("model_name"), "Example Battery");
        write(&battery.join("energy_now"), "12800000");
        write(&battery.join("energy_full"), "16000000");
        write(&battery.join("power_now"), "900000");
        write(&battery.join("voltage_now"), "12000000");
        write(&battery.join("cycle_count"), "52");

        let inventory = collect_inventory(fixture.root()).expect("collect inventory");
        let device = inventory
            .devices
            .iter()
            .find(|device| device.source == "class/power_supply")
            .expect("battery is present");
        assert_eq!(device.kind.as_deref(), Some("Battery"));
        assert_eq!(device.status.as_deref(), Some("Discharging"));
        assert_eq!(device.health.as_deref(), Some("Good"));
        assert_eq!(device.technology.as_deref(), Some("Li-ion"));
        assert_eq!(device.capacity_percent, Some(76));
        assert_eq!(device.online, Some(true));
        assert_eq!(device.name.as_deref(), Some("Example Battery"));
        assert_eq!(device.energy_now_microwatt_hours, Some(12_800_000));
        assert_eq!(device.energy_full_microwatt_hours, Some(16_000_000));
        assert_eq!(device.power_now_microwatts, Some(900_000));
        assert_eq!(device.voltage_now_microvolts, Some(12_000_000));
        assert_eq!(device.cycle_count, Some(52));

        write(&battery.join("capacity"), "101");
        write(&battery.join("energy_now"), "-1");
        write(&battery.join("cycle_count"), "unknown");
        let inventory = collect_inventory(fixture.root()).expect("collect inventory");
        let device = inventory
            .devices
            .iter()
            .find(|device| device.source == "class/power_supply")
            .expect("battery is present");
        assert_eq!(device.capacity_percent, None);
        assert_eq!(device.energy_now_microwatt_hours, None);
        assert_eq!(device.cycle_count, None);
    }

    #[test]
    fn reads_network_link_state_without_exporting_mac_addresses() {
        let fixture = Fixture::new();
        let interface = fixture.root().join("class/net/wlan0");
        fs::create_dir_all(&interface).expect("create network interface");
        fs::create_dir_all(interface.join("wireless")).expect("create wireless marker");
        write(&interface.join("operstate"), "up");
        write(&interface.join("carrier"), "1");
        write(&interface.join("speed"), "866");
        write(&interface.join("address"), "private-mac-value");

        let inventory = collect_inventory(fixture.root()).expect("collect inventory");
        let device = inventory
            .devices
            .iter()
            .find(|device| device.source == "class/net")
            .expect("network interface is present");
        assert_eq!(device.operational_state.as_deref(), Some("up"));
        assert_eq!(device.carrier, Some(true));
        assert_eq!(device.speed_mbps, Some(866));
        assert_eq!(device.wireless, Some(true));
        let json = serde_json::to_string(&inventory).expect("serialize inventory");
        assert!(!json.contains("private-mac-value"));
    }

    #[test]
    fn reads_rfkill_soft_and_hard_block_state() {
        let fixture = Fixture::new();
        let rfkill = fixture.root().join("class/rfkill/rfkill0");
        fs::create_dir_all(&rfkill).expect("create rfkill device");
        write(&rfkill.join("name"), "Example WLAN");
        write(&rfkill.join("type"), "wlan");
        write(&rfkill.join("soft"), "1");
        write(&rfkill.join("hard"), "0");

        let inventory = collect_inventory(fixture.root()).expect("collect inventory");
        let device = inventory
            .devices
            .iter()
            .find(|device| device.source == "class/rfkill")
            .expect("rfkill device is present");
        assert_eq!(device.id, "<redacted>");
        assert_eq!(device.kind.as_deref(), Some("wlan"));
        assert_eq!(device.rfkill_soft_blocked, Some(true));
        assert_eq!(device.rfkill_hard_blocked, Some(false));

        write(&rfkill.join("hard"), "invalid");
        let inventory = collect_inventory(fixture.root()).expect("collect invalid rfkill state");
        let device = inventory
            .devices
            .iter()
            .find(|device| device.source == "class/rfkill")
            .expect("rfkill device is present");
        assert_eq!(device.rfkill_hard_blocked, None);
    }

    #[test]
    fn reads_thermal_zone_and_hardware_monitor_temperatures() {
        let fixture = Fixture::new();
        let thermal = fixture.root().join("class/thermal/thermal_zone0");
        let hwmon = fixture.root().join("class/hwmon/hwmon0");
        fs::create_dir_all(&thermal).expect("create thermal zone");
        fs::create_dir_all(&hwmon).expect("create hardware monitor");
        write(&thermal.join("type"), "cpu-thermal");
        write(&thermal.join("temp"), "42000");
        write(&hwmon.join("name"), "example-chip");
        write(&hwmon.join("temp1_label"), "CPU Die");
        write(&hwmon.join("temp1_input"), "55500");
        write(&hwmon.join("temp2_input"), "1000001");

        let inventory = collect_inventory(fixture.root()).expect("collect inventory");
        let thermal_sensor = inventory
            .temperature_sensors
            .iter()
            .find(|sensor| sensor.source == "class/thermal")
            .expect("thermal-zone reading is present");
        assert_eq!(thermal_sensor.name.as_deref(), Some("cpu-thermal"));
        assert_eq!(thermal_sensor.temperature_millicelsius, 42_000);
        assert_eq!(thermal_sensor.id, "<redacted>");

        let hwmon_sensor = inventory
            .temperature_sensors
            .iter()
            .find(|sensor| sensor.source == "class/hwmon")
            .expect("hardware-monitor reading is present");
        assert_eq!(hwmon_sensor.name.as_deref(), Some("CPU Die"));
        assert_eq!(hwmon_sensor.temperature_millicelsius, 55_500);
        assert_eq!(inventory.temperature_sensors.len(), 2);
    }

    #[test]
    fn hardware_ids_are_redacted_by_default_and_explicitly_opt_in() {
        let fixture = Fixture::new();
        let device = fixture.root().join("bus/pci/devices/0000:00:02.0");
        fs::create_dir_all(&device).expect("create PCI device");
        write(&device.join("vendor"), "0x8086");
        write(&device.join("device"), "0x1234");
        write(&device.join("product"), "Graphics adapter");
        write(&device.join("modalias"), "pci:v00008086d00001234");

        let default = collect_inventory(fixture.root()).expect("collect redacted inventory");
        let device = &default.devices[0];
        assert_eq!(device.id, "<redacted>");
        assert_eq!(device.vendor_id, None);
        assert_eq!(device.product_id, None);
        let json = serde_json::to_string(&default).expect("serialize redacted inventory");
        assert!(!json.contains("0000:00:02.0"));
        assert!(!json.contains("0x8086"));
        assert!(!json.contains("0x1234"));
        assert!(!json.contains("pci:v00008086d00001234"));

        let opted_in = collect_inventory_with_hardware_ids(fixture.root())
            .expect("collect inventory with explicit hardware ID opt-in");
        let device = &opted_in.devices[0];
        assert_eq!(device.id, "0000:00:02.0");
        assert_eq!(device.vendor_id.as_deref(), Some("0x8086"));
        assert_eq!(device.product_id.as_deref(), Some("0x1234"));
    }

    #[test]
    fn resolves_local_driver_candidates_without_overriding_bound_drivers() {
        let fixture = Fixture::new();
        let device = fixture.root().join("bus/pci/devices/0000:00:02.0");
        fs::create_dir_all(&device).expect("create device");
        write(&device.join("modalias"), "pci:v00008086d00001234");

        let mut inventory =
            collect_inventory_with_hardware_ids(fixture.root()).expect("collect inventory");
        apply_module_alias_database(
            &mut inventory,
            "alias pci:v00008086d* i915\nalias pci:v00008086d00001234 fallback_driver\n",
        );
        let device = inventory
            .devices
            .iter()
            .find(|device| device.id == "0000:00:02.0")
            .expect("PCI device is present");

        assert_eq!(
            device.candidate_drivers,
            vec!["fallback_driver".to_owned(), "i915".to_owned()]
        );

        apply_module_blacklist(
            &mut inventory,
            "# blacklist ignored/module\nblacklist i915\nblacklist fallback-driver\n",
        );
        assert_eq!(
            inventory.devices[0].blacklisted_candidates,
            vec!["fallback_driver".to_owned(), "i915".to_owned()]
        );

        let mut inventory =
            collect_inventory_with_hardware_ids(fixture.root()).expect("collect inventory");
        inventory.devices[0].driver = Some("already_bound".to_owned());
        apply_module_alias_database(&mut inventory, "alias pci:v00008086d* candidate\n");
        assert!(inventory.devices[0].candidate_drivers.is_empty());
    }

    #[test]
    fn parses_only_valid_modprobe_blacklist_directives() {
        let modules = parse_module_blacklist(
            "# blacklist ignored\n\
             blacklist i915\n\
             blacklist fallback-driver # inline comment\n\
             blacklist invalid/module\n\
             blacklist extra argument\n\
             install blacklisted /bin/false\n",
        );
        assert!(modules.contains("i915"));
        assert!(modules.contains("fallback_driver"));
        assert_eq!(modules.len(), 2);
    }

    #[test]
    fn reports_blacklisted_module_dependencies_separately() {
        let mut inventory = Inventory {
            schema_version: INVENTORY_SCHEMA,
            devices: Vec::new(),
            temperature_sensors: Vec::new(),
            module_resolutions: vec![ModuleResolution {
                module: "iTCO_wdt".to_owned(),
                available: true,
                built_in: false,
                blacklisted: false,
                loaded: None,
                dependencies: vec!["iTCO_vendor_support".to_owned(), "intel_pmc_bxt".to_owned()],
                blacklisted_dependencies: Vec::new(),
                loaded_dependencies: None,
            }],
            warnings: Vec::new(),
        };
        apply_module_blacklist(&mut inventory, "blacklist intel_pmc_bxt\n");

        assert!(!inventory.module_resolutions[0].blacklisted);
        assert_eq!(
            inventory.module_resolutions[0].blacklisted_dependencies,
            vec!["intel_pmc_bxt".to_owned()]
        );
    }

    #[test]
    fn module_alias_matching_supports_linux_globs_and_rejects_bad_module_names() {
        let modules = resolve_module_alias(
            "usb:v1234pABCD",
            "alias usb:v????p[ABC]* usb_driver\n\
             alias usb:v1234pABCD rejected/module\n\
             alias pci:* unrelated\n",
        );
        assert_eq!(modules, vec!["usb_driver"]);
        assert!(resolve_module_alias("x", "alias x bad/module\n").is_empty());
    }

    #[test]
    fn firmware_names_must_be_relative_and_cannot_traverse_directories() {
        assert!(valid_firmware_name("intel/ibt-18-16-1.sfi"));
        assert!(!valid_firmware_name(""));
        assert!(!valid_firmware_name("/etc/passwd"));
        assert!(!valid_firmware_name("../outside.bin"));
        assert!(!valid_firmware_name("intel/../../outside.bin"));
        assert!(!valid_firmware_name("intel\\outside.bin"));
        assert!(!valid_firmware_name("intel/file\nother"));
    }

    #[test]
    fn parses_and_deduplicates_valid_cpu_microcode_revisions() {
        let microcode = parse_cpu_microcode(
            "processor : 0\nmicrocode : 0x0000002a\n\n\
             processor : 1\nmicrocode : 0X0000002A\n\n\
             processor : 2\nmicrocode : 0xnot-hex\n",
        );
        assert_eq!(microcode.processor_count, 3);
        assert_eq!(microcode.revisions, vec!["0x0000002a"]);
    }

    #[test]
    fn parses_only_valid_efi_boolean_variable_values() {
        assert_eq!(
            parse_uefi_boolean_variable(&[0x07, 0x00, 0x00, 0x00, 1]),
            Some(true)
        );
        assert_eq!(
            parse_uefi_boolean_variable(&[0x07, 0x00, 0x00, 0x00, 0]),
            Some(false)
        );
        assert_eq!(
            parse_uefi_boolean_variable(&[0x07, 0x00, 0x00, 0x00, 2]),
            None
        );
        assert_eq!(parse_uefi_boolean_variable(&[0, 0, 0, 0]), None);
        assert_eq!(parse_uefi_boolean_variable(&[0, 0, 0, 0, 1, 0]), None);
    }

    #[test]
    fn parses_only_known_kernel_lockdown_modes() {
        assert_eq!(
            parse_kernel_lockdown_mode("[integrity] none confidentiality"),
            Some("integrity".to_owned())
        );
        assert_eq!(
            parse_kernel_lockdown_mode("[none] integrity confidentiality"),
            Some("none".to_owned())
        );
        assert_eq!(parse_kernel_lockdown_mode("none integrity"), None);
        assert_eq!(parse_kernel_lockdown_mode("[unknown] none"), None);
    }

    #[test]
    fn rejects_a_missing_sysfs_root() {
        let fixture = Fixture::new();
        let missing = fixture.root().join("missing");
        assert!(matches!(
            collect_inventory(&missing),
            Err(InventoryError::SysfsUnavailable)
        ));
    }

    #[test]
    fn rejects_a_root_without_sysfs_bus_or_class_directories() {
        let fixture = Fixture::new();
        assert!(matches!(
            collect_inventory(fixture.root()),
            Err(InventoryError::SysfsUnavailable)
        ));
    }
}
