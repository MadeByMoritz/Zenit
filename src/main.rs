// SPDX-License-Identifier: LicenseRef-MOL-1.0
fn text(de: &'static str, en: &'static str) -> &'static str {
    if locale::german() {
        de
    } else {
        en
    }
}
/// `format!` with the German or the English wording.
macro_rules! localized {
    ($de:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if crate::locale::german() {
            format!($de $(, $arg)*)
        } else {
            format!($en $(, $arg)*)
        }
    };
}
macro_rules! localized_line {
 ($out:expr,$de:literal,$en:literal $(,$arg:expr)* $(,)?)=>{
 if crate::locale::german(){writeln!($out,$de $(,$arg)*)}else{writeln!($out,$en $(,$arg)*)}
 };
}
mod bios;
mod manage;
use zenit::locale;
mod touchpad;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Read;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, ExitCode, Stdio};
use std::thread;
use std::time::{Duration, Instant};

fn main() -> ExitCode {
    match parse_args(arguments(std::env::args_os().skip(1))) {
        Ok(Command::Touchpad { json, apply }) => exit_after_output(touchpad::run(json, apply)),
        Ok(Command::Bios(action)) => exit_after_output(bios::run(&action)),
        Ok(Command::Manage(action)) => exit_after_output(manage::run(&action)),
        Ok(Command::Help) => exit_after_output(print_help()),
        Ok(Command::Version) => exit_after_output(write_stdout(|output| {
            writeln!(output, "zenit {}", env!("CARGO_PKG_VERSION"))
        })),
        Ok(Command::Inventory {
            json,
            include_hardware_ids,
        }) => match print_inventory(json, include_hardware_ids) {
            Ok(code) => code,
            Err(message) => {
                eprintln!("zenit: {message}");
                ExitCode::FAILURE
            }
        },
        Ok(Command::Firmware { json }) => match print_firmware(json) {
            Ok(code) => code,
            Err(message) => {
                eprintln!("zenit: {message}");
                ExitCode::FAILURE
            }
        },
        Ok(Command::Diagnose { json }) => match print_diagnostics(json) {
            Ok(code) => code,
            Err(message) => {
                eprintln!("zenit: {message}");
                ExitCode::FAILURE
            }
        },
        Ok(Command::Packages { json }) => match print_packages(json) {
            Ok(code) => code,
            Err(message) => {
                eprintln!("zenit: {message}");
                ExitCode::FAILURE
            }
        },
        Err(message) => {
            eprintln!("zenit: {message}");
            ExitCode::FAILURE
        }
    }
}

/// The command line as text. An argument that is not UTF-8 is no command
/// of Zenit; it is kept in a readable form so that the usual message about
/// the call follows, where `std::env::args` would end the program abruptly.
fn arguments(args: impl Iterator<Item = std::ffi::OsString>) -> Vec<String> {
    args.map(|argument| argument.to_string_lossy().into_owned())
        .collect()
}

fn exit_after_output(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("zenit: {message}");
            ExitCode::FAILURE
        }
    }
}

fn write_stdout(write_output: impl FnOnce(&mut dyn Write) -> io::Result<()>) -> Result<(), String> {
    let stdout = io::stdout();
    let mut output = BufWriter::new(stdout.lock());
    match write_output(&mut output).and_then(|()| output.flush()) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(error) => Err(format!(
            "{}: {error}",
            text("Ausgabe fehlgeschlagen", "stdout write failed")
        )),
    }
}

enum Command {
    Bios(String),
    Manage(String),
    Touchpad {
        json: bool,
        apply: bool,
    },
    Help,
    Version,
    Firmware {
        json: bool,
    },
    Diagnose {
        json: bool,
    },
    Packages {
        json: bool,
    },
    Inventory {
        json: bool,
        include_hardware_ids: bool,
    },
}

fn parse_args(args: Vec<String>) -> Result<Command, String> {
    let mut args = args.into_iter();
    let Some(command) = args.next() else {
        return Ok(Command::Help);
    };

    match command.as_str() {
        "bios" => match (args.next(), args.next()) {
            (None, None) => Ok(Command::Bios("status".into())),
            (Some(a), None) if matches!(a.as_str(), "status" | "refresh" | "update" | "wizard") => {
                Ok(Command::Bios(a))
            }
            _ => Err(usage()),
        },
        "manage" => match (args.next(), args.next()) {
            (Some(a), None) if manage::ACTIONS.contains(&a.as_str()) => Ok(Command::Manage(a)),
            _ => Err(usage()),
        },
        "touchpad" => {
            let (mut json, mut apply) = (false, false);
            for arg in args {
                match arg.as_str() {
                    "--json" if !json => json = true,
                    "--apply" if !apply => apply = true,
                    _ => return Err(usage()),
                }
            }
            Ok(Command::Touchpad { json, apply })
        }
        "--help" | "-h" if args.next().is_none() => Ok(Command::Help),
        "--version" | "-V" if args.next().is_none() => Ok(Command::Version),
        "firmware" => {
            let mut json = false;
            for argument in args {
                match argument.as_str() {
                    "--json" if !json => json = true,
                    _ => return Err(usage()),
                }
            }
            Ok(Command::Firmware { json })
        }
        "diagnose" => {
            let mut json = false;
            for argument in args {
                match argument.as_str() {
                    "--json" if !json => json = true,
                    _ => return Err(usage()),
                }
            }
            Ok(Command::Diagnose { json })
        }
        "packages" => {
            let mut json = false;
            for argument in args {
                match argument.as_str() {
                    "--json" if !json => json = true,
                    _ => return Err(usage()),
                }
            }
            Ok(Command::Packages { json })
        }
        "inventory" => {
            let mut json = false;
            let mut include_hardware_ids = false;
            for argument in args {
                match argument.as_str() {
                    "--json" if !json => json = true,
                    "--include-hardware-ids" if !include_hardware_ids => {
                        include_hardware_ids = true
                    }
                    _ => return Err(usage()),
                }
            }
            Ok(Command::Inventory {
                json,
                include_hardware_ids,
            })
        }
        _ => Err(usage()),
    }
}

fn usage() -> String {
    let usage="usage: zenit [--help|--version|bios [status|refresh|update|wizard]|manage ACTION|touchpad [--apply] [--json]|inventory [--json] [--include-hardware-ids]|firmware [--json]|diagnose [--json]|packages [--json]]"
        .to_owned();
    usage.replacen("usage:", text("Aufruf:", "usage:"), 1)
}

fn print_inventory(as_json: bool, include_hardware_ids: bool) -> Result<ExitCode, String> {
    let inventory = collect_host_inventory(include_hardware_ids).map_err(|error| {
        format!(
            "{}: {error}",
            text(
                "Hardwareerkennung fehlgeschlagen",
                "hardware inventory failed"
            )
        )
    })?;

    if as_json {
        let json = serde_json::to_vec_pretty(&inventory).map_err(|error| {
            format!(
                "{}: {error}",
                text(
                    "JSON-Ausgabe fehlgeschlagen",
                    "could not serialize JSON output"
                )
            )
        })?;
        write_stdout(|output| {
            output.write_all(&json)?;
            output.write_all(b"\n")
        })?;
    } else {
        write_stdout(|output| {
            localized_line!(
                output,
                "Zenit-Hardwareübersicht ({})",
                "Zenit hardware inventory ({})",
                inventory.schema_version
            )?;
            for device in &inventory.devices {
                let name = device
                    .name
                    .as_deref()
                    .unwrap_or(text("unbekanntes Gerät", "unknown device"));
                let driver = device
                    .driver
                    .as_deref()
                    .unwrap_or(text("kein Treiber zugeordnet", "no driver bound"));
                let candidates = if device.candidate_drivers.is_empty() {
                    text("keine", "none").to_owned()
                } else {
                    device.candidate_drivers.join(", ")
                };
                let blacklisted = if device.blacklisted_candidates.is_empty() {
                    text("keine", "none").to_owned()
                } else {
                    device.blacklisted_candidates.join(", ")
                };
                localized_line!(output,"{} {}: {name} [Hersteller={}, Produkt={}, Klasse={}, Treiber={driver}, Kandidaten={candidates}, ausdrücklich gesperrt={blacklisted}]","{} {}: {name} [vendor={}, product={}, class={}, driver={driver}, candidates={candidates}, explicitly_blacklisted={blacklisted}]",
                    device.source,
                    device.id,
                    device.vendor_id.as_deref().unwrap_or(text("unbekannt","unknown")),
                    device.product_id.as_deref().unwrap_or(text("unbekannt","unknown")),
                    device.class.as_deref().unwrap_or(text("unbekannt","unknown")),
                )?;
            }
            if inventory.devices.is_empty() {
                localized_line!(
                    output,
                    "Keine Geräte in den geprüften sysfs-Bussen und Klassen gefunden.",
                    "No devices found in the sysfs buses and classes Zenit scans."
                )?;
            }
            for resolution in &inventory.module_resolutions {
                let state = if resolution.built_in {
                    text("integriert", "built-in")
                } else if resolution.available {
                    text("Moduldateien verfügbar", "module files available")
                } else {
                    text("nicht aufgelöst", "not resolved")
                };
                let blacklist = if resolution.blacklisted {
                    text("; ausdrücklich gesperrt", "; explicitly blacklisted")
                } else {
                    ""
                };
                let loaded = match resolution.loaded {
                    Some(true) => text("ja", "yes"),
                    Some(false) => text("nein", "no"),
                    None => text("unbekannt", "unknown"),
                };
                let dependencies = if resolution.dependencies.is_empty() {
                    text("keine", "none").to_owned()
                } else {
                    resolution.dependencies.join(", ")
                };
                let loaded_dependencies = resolution
                    .loaded_dependencies
                    .as_ref()
                    .map(|modules| {
                        if modules.is_empty() {
                            text("keine", "none").to_owned()
                        } else {
                            modules.join(", ")
                        }
                    })
                    .unwrap_or_else(|| text("unbekannt", "unknown").to_owned());
                let blacklisted_dependencies = if resolution.blacklisted_dependencies.is_empty() {
                    text("keine", "none").to_owned()
                } else {
                    resolution.blacklisted_dependencies.join(", ")
                };
                localized_line!(output,"Modulkandidat {}: {state}{blacklist} [geladen={loaded}, Abhängigkeiten={dependencies}, geladene Abhängigkeiten={loaded_dependencies}, gesperrte Abhängigkeiten={blacklisted_dependencies}]","candidate module {}: {state}{blacklist} [loaded={loaded}, dependencies={dependencies}, loaded_dependencies={loaded_dependencies}, blacklisted_dependencies={blacklisted_dependencies}]",
                    resolution.module
                )?;
            }
            for sensor in &inventory.temperature_sensors {
                localized_line!(
                    output,
                    "Temperatursensor {} {}: {} Tausendstel Grad Celsius",
                    "temperature sensor {} {}: {} millidegrees_celsius",
                    sensor.source,
                    sensor
                        .name
                        .as_deref()
                        .unwrap_or(text("unbekannt", "unknown")),
                    sensor.temperature_millicelsius
                )?;
            }
            Ok(())
        })?;
        for warning in &inventory.warnings {
            eprintln!("{}: {warning}", text("Warnung", "Warning"));
        }
    }

    Ok(ExitCode::SUCCESS)
}

fn collect_host_inventory(
    include_hardware_ids: bool,
) -> Result<zenit::Inventory, zenit::InventoryError> {
    let mut inventory = if include_hardware_ids {
        zenit::collect_inventory_with_hardware_ids(Path::new("/sys"))?
    } else {
        zenit::collect_inventory(Path::new("/sys"))?
    };
    add_local_driver_candidates(&mut inventory);
    Ok(inventory)
}

fn add_local_driver_candidates(inventory: &mut zenit::Inventory) {
    let result = kernel_module_directory().and_then(|module_directory| {
        let aliases_path = module_directory.join("modules.alias");
        let metadata = std::fs::metadata(&aliases_path)?;
        if metadata.len() > 64 * 1024 * 1024 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "module alias database is too large",
            ));
        }
        std::fs::read_to_string(aliases_path)
    });

    match result {
        Ok(aliases) => {
            zenit::apply_module_alias_database(inventory, &aliases);
            add_builtin_driver_candidates(inventory);
            add_module_dependency_evidence(inventory);
            add_blacklisted_candidate_evidence(inventory);
        }
        Err(_) => inventory.warnings.push(
            text("Die Alias-Datenbank der Kernelmodule fehlt; passende Treiber wurden nicht ermittelt.", "The local kernel module alias database is unavailable; driver candidates were not resolved.")
                .to_owned(),
        ),
    }
}

fn add_blacklisted_candidate_evidence(inventory: &mut zenit::Inventory) {
    if !inventory
        .devices
        .iter()
        .any(|device| !device.candidate_drivers.is_empty())
    {
        return;
    }

    let Some(modprobe) = ["/usr/sbin/modprobe", "/sbin/modprobe"]
        .into_iter()
        .find(|path| Path::new(path).is_file())
    else {
        inventory.warnings.push(
            text(
                "modprobe fehlt; gesperrte Module wurden nicht geprüft.",
                "modprobe is unavailable; driver-candidate blacklist status was not checked.",
            )
            .to_owned(),
        );
        return;
    };

    let deadline = Instant::now() + Duration::from_secs(3);
    match run_bounded_command_with_limit(
        modprobe,
        &["--showconfig"],
        deadline,
        8 * 1024 * 1024,
    ) {
        Ok(output) if output.status.success() => match String::from_utf8(output.stdout) {
            Ok(configuration) => zenit::apply_module_blacklist(inventory, &configuration),
            Err(_) => inventory.warnings.push(
                text("Die modprobe-Konfiguration ließ sich nicht auswerten; gesperrte Module wurden nicht geprüft.", "The local modprobe configuration could not be decoded; blacklist status was not checked.")
                    .to_owned(),
            ),
        },
        _ => inventory.warnings.push(
            text("Die modprobe-Konfiguration ließ sich nicht lesen; gesperrte Module wurden nicht geprüft.", "The local modprobe configuration could not be read; blacklist status was not checked.")
                .to_owned(),
        ),
    }
}

fn add_module_dependency_evidence(inventory: &mut zenit::Inventory) {
    let modules: BTreeSet<_> = inventory
        .devices
        .iter()
        .flat_map(|device| device.candidate_drivers.iter().cloned())
        .filter(|module| zenit::is_valid_module_name(module))
        .collect();
    if modules.is_empty() {
        return;
    }

    let Some(modprobe) = ["/usr/sbin/modprobe", "/sbin/modprobe"]
        .into_iter()
        .find(|path| Path::new(path).is_file())
    else {
        inventory.warnings.push(
            text(
                "modprobe fehlt; die Abhängigkeiten der Treiber wurden nicht geprüft.",
                "modprobe is unavailable; candidate module dependency resolution was not checked.",
            )
            .to_owned(),
        );
        return;
    };

    let deadline = Instant::now() + Duration::from_secs(3);
    for (index, module) in modules.into_iter().enumerate() {
        if index >= 128 || Instant::now() >= deadline {
            inventory.warnings.push(
                text("Die Abfrage der Modulabhängigkeiten hat ihre Grenze für Zeit oder Anzahl erreicht; einige Treiber sind möglicherweise ungeprüft.", "Candidate module dependency lookup reached its time or module limit; some candidates may be unchecked.")
                    .to_owned(),
            );
            break;
        }

        match run_bounded_command(modprobe, &["--show-depends", &module], deadline) {
            Ok(output) if output.status.success() => {
                if let Some(resolution) = parse_module_resolution(&module, &output.stdout) {
                    let mut resolution = resolution;
                    resolution.loaded = if resolution.built_in {
                        Some(true)
                    } else {
                        module_load_state(Path::new("/sys/module"), &resolution.module)
                    };
                    resolution.loaded_dependencies = loaded_dependency_names(
                        Path::new("/sys/module"),
                        &resolution.dependencies,
                    );
                    inventory.module_resolutions.push(resolution);
                } else {
                    inventory.warnings.push(
                        text("Eine Antwort zu den Abhängigkeiten eines Moduls ließ sich nicht auswerten.", "A candidate module dependency result could not be interpreted.")
                            .to_owned(),
                    );
                }
            }
            _ => inventory.warnings.push(
                text("Eine Abfrage der Abhängigkeiten eines Moduls ist gescheitert; ob dieser Treiber verfügbar ist, ist unbekannt.", "A candidate module dependency query failed; that candidate's availability is unknown.")
                    .to_owned(),
            ),
        }
    }
}

fn module_load_state(module_root: &Path, module: &str) -> Option<bool> {
    if !zenit::is_valid_module_name(module) || !module_root.is_dir() {
        return None;
    }
    module_root
        .join(normalize_module_name(module))
        .try_exists()
        .ok()
}

fn loaded_dependency_names(module_root: &Path, dependencies: &[String]) -> Option<Vec<String>> {
    dependencies
        .iter()
        .map(|module| module_load_state(module_root, module))
        .collect::<Option<Vec<_>>>()
        .map(|states| {
            dependencies
                .iter()
                .zip(states)
                .filter(|(_, loaded)| *loaded)
                .map(|(module, _)| module.clone())
                .collect()
        })
}

fn parse_module_resolution(
    requested_module: &str,
    output: &[u8],
) -> Option<zenit::ModuleResolution> {
    if !zenit::is_valid_module_name(requested_module) {
        return None;
    }
    let output = std::str::from_utf8(output).ok()?;
    let requested = normalize_module_name(requested_module);
    let mut available = false;
    let mut built_in = false;
    let mut dependencies = BTreeSet::new();

    for line in output.lines() {
        let mut fields = line.split_ascii_whitespace();
        match (fields.next(), fields.next(), fields.next()) {
            (Some("builtin"), Some(module), None) if zenit::is_valid_module_name(module) => {
                let module = normalize_module_name(module);
                if module == requested {
                    available = true;
                    built_in = true;
                } else {
                    dependencies.insert(module);
                }
            }
            (Some("insmod"), Some(path), _) => {
                let Some(module) = module_name_from_path(path) else {
                    continue;
                };
                if module == requested {
                    available = true;
                } else {
                    dependencies.insert(module);
                }
            }
            _ => {}
        }
    }

    Some(zenit::ModuleResolution {
        module: requested_module.to_owned(),
        available,
        built_in,
        blacklisted: false,
        loaded: None,
        dependencies: dependencies.into_iter().collect(),
        blacklisted_dependencies: Vec::new(),
        loaded_dependencies: None,
    })
}

fn module_name_from_path(path: &str) -> Option<String> {
    if !Path::new(path).is_absolute() {
        return None;
    }
    let file_name = Path::new(path).file_name()?.to_str()?;
    let module_file = [".ko.zst", ".ko.xz", ".ko.gz", ".ko.lz4", ".ko"]
        .into_iter()
        .find_map(|extension| file_name.strip_suffix(extension))?;
    zenit::is_valid_module_name(module_file).then(|| normalize_module_name(module_file))
}

fn print_firmware(as_json: bool) -> Result<ExitCode, String> {
    let report = collect_firmware_report();
    if as_json {
        let json = serde_json::to_vec_pretty(&report).map_err(|error| {
            format!(
                "{}: {error}",
                text(
                    "JSON-Ausgabe fehlgeschlagen",
                    "could not serialize JSON output"
                )
            )
        })?;
        write_stdout(|output| {
            output.write_all(&json)?;
            output.write_all(b"\n")
        })?;
    } else {
        write_stdout(|output| {
            localized_line!(
                output,
                "Zenit-Firmwareübersicht ({})",
                "Zenit firmware inventory ({})",
                report.schema_version
            )?;
            localized_line!(
                output,
                "CPU-Mikrocode: {} Prozessoren, Revisionen {}",
                "CPU microcode: {} processors, revisions {}",
                report.cpu_microcode.processor_count,
                if report.cpu_microcode.revisions.is_empty() {
                    text("nicht gemeldet", "not exposed").to_owned()
                } else {
                    report.cpu_microcode.revisions.join(", ")
                }
            )?;
            writeln!(
                output,
                "UEFI Secure Boot: {}",
                secure_boot_label(report.secure_boot_enabled)
            )?;
            localized_line!(
                output,
                "Kernel-Sperrmodus: {}",
                "Kernel lockdown: {}",
                report
                    .kernel_lockdown_mode
                    .as_deref()
                    .unwrap_or(text("nicht gemeldet", "not exposed"))
            )?;
            for module in &report.modules {
                if !module.metadata_available {
                    localized_line!(
                        output,
                        "{}: Modulmetadaten nicht verfügbar",
                        "{}: module metadata unavailable",
                        module.module
                    )?;
                    continue;
                }
                if module.files.is_empty() {
                    localized_line!(
                        output,
                        "{}: keine Firmwareangaben",
                        "{}: no firmware declarations",
                        module.module
                    )?;
                    continue;
                }
                for firmware in &module.files {
                    writeln!(
                        output,
                        "{}: {} ({})",
                        module.module,
                        firmware.name,
                        if firmware.present {
                            text("vorhanden", "present")
                        } else {
                            text("nicht gefunden", "not found")
                        }
                    )?;
                }
            }
            Ok(())
        })?;
        for warning in &report.warnings {
            eprintln!("{}: {warning}", text("Warnung", "Warning"));
        }
    }

    Ok(ExitCode::SUCCESS)
}

fn collect_firmware_report() -> zenit::FirmwareInventory {
    let platform = collect_firmware_platform_evidence();
    let inventory = match collect_host_inventory(false) {
        Ok(inventory) => inventory,
        Err(_) => {
            let mut warnings = vec![text(
                "Die Hardwareliste in sysfs ließ sich nicht lesen.",
                "The sysfs hardware inventory could not be read.",
            )
            .to_owned()];
            warnings.extend(platform.warnings);
            return zenit::FirmwareInventory {
                schema_version: zenit::FIRMWARE_SCHEMA,
                cpu_microcode: platform.cpu_microcode,
                secure_boot_enabled: platform.secure_boot_enabled,
                kernel_lockdown_mode: platform.kernel_lockdown_mode,
                modules: Vec::new(),
                warnings,
            };
        }
    };
    firmware_report_for_inventory(&inventory, platform)
}

struct FirmwarePlatformEvidence {
    cpu_microcode: zenit::CpuMicrocode,
    secure_boot_enabled: Option<bool>,
    kernel_lockdown_mode: Option<String>,
    warnings: Vec<String>,
}

fn collect_firmware_platform_evidence() -> FirmwarePlatformEvidence {
    let mut warnings = Vec::new();
    let cpuinfo = read_bounded_file(Path::new("/proc/cpuinfo"))
        .and_then(|contents| String::from_utf8(contents).ok());
    let cpu_microcode = if let Some(cpuinfo) = cpuinfo {
        let microcode = zenit::parse_cpu_microcode(&cpuinfo);
        if microcode.revisions.is_empty() {
            warnings.push(
                text(
                    "/proc/cpuinfo nennt keinen Mikrocode-Stand des Prozessors.",
                    "No CPU microcode revision was exposed by /proc/cpuinfo.",
                )
                .to_owned(),
            );
        }
        microcode
    } else {
        warnings.push(
            text(
                "Der Mikrocode-Stand ließ sich nicht aus /proc/cpuinfo lesen.",
                "CPU microcode evidence could not be read from /proc/cpuinfo.",
            )
            .to_owned(),
        );
        zenit::CpuMicrocode {
            processor_count: 0,
            revisions: Vec::new(),
        }
    };

    let secure_boot = read_bounded_file(Path::new(
        "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c",
    ))
    .as_deref()
    .and_then(zenit::parse_uefi_boolean_variable);
    // Without UEFI there is no Secure Boot to report on.
    if secure_boot.is_none() && Path::new("/sys/firmware/efi").exists() {
        warnings.push(
            text(
                "Der Zustand von Secure Boot ist über die EFI-Variablen nicht lesbar.",
                "Secure Boot state was not exposed by the EFI variable filesystem.",
            )
            .to_owned(),
        );
    }
    let kernel_lockdown_mode = read_bounded_file(Path::new("/sys/kernel/security/lockdown"))
        .and_then(|contents| String::from_utf8(contents).ok())
        .and_then(|contents| zenit::parse_kernel_lockdown_mode(&contents));

    FirmwarePlatformEvidence {
        cpu_microcode,
        secure_boot_enabled: secure_boot,
        kernel_lockdown_mode,
        warnings,
    }
}

fn secure_boot_label(enabled: Option<bool>) -> &'static str {
    match enabled {
        Some(true) => text("aktiviert", "enabled"),
        Some(false) => text("deaktiviert", "disabled"),
        None => text("nicht gemeldet", "not exposed"),
    }
}

fn firmware_report_for_inventory(
    inventory: &zenit::Inventory,
    platform: FirmwarePlatformEvidence,
) -> zenit::FirmwareInventory {
    let mut module_names = BTreeSet::new();
    for device in &inventory.devices {
        if let Some(module) = device.driver_module.as_deref() {
            if zenit::is_valid_module_name(module) {
                module_names.insert(module.to_owned());
            }
        }
        module_names.extend(
            device
                .candidate_drivers
                .iter()
                .filter(|module| zenit::is_valid_module_name(module))
                .cloned(),
        );
    }
    for resolution in &inventory.module_resolutions {
        if zenit::is_valid_module_name(&resolution.module) {
            module_names.insert(resolution.module.clone());
        }
        module_names.extend(
            resolution
                .dependencies
                .iter()
                .filter(|module| zenit::is_valid_module_name(module))
                .cloned(),
        );
    }

    let mut warnings = inventory.warnings.clone();
    warnings.extend(platform.warnings);
    if inventory
        .devices
        .iter()
        .any(|device| device.driver.is_some() && device.driver_module.is_none())
    {
        warnings.push(
            text("Die Firmware-Angaben sind nicht für jeden geladenen Treiber geprüft; sysfs nennt für einige Treiber kein Modul.", "Firmware metadata is not checked for every bound driver; sysfs does not expose a module link for some drivers.")
                .to_owned(),
        );
    }
    let modinfo = ["/usr/sbin/modinfo", "/sbin/modinfo"]
        .into_iter()
        .find(|path| Path::new(path).is_file());
    let builtin_metadata = read_builtin_metadata();
    if builtin_metadata.is_none() {
        warnings.push(
            text("Die Angaben der fest eingebauten Kernelmodule fehlen; einige Firmware-Angaben fehlen möglicherweise.", "Built-in kernel module metadata was unavailable; some firmware declarations may be missing.")
                .to_owned(),
        );
    }
    let mut modules = Vec::new();
    let mut timed_out = false;
    let mut unavailable_metadata = false;
    let overall_deadline = Instant::now() + Duration::from_secs(3);

    for module in module_names {
        let builtin_key = normalize_module_name(&module);
        let metadata = builtin_metadata
            .as_ref()
            .and_then(|metadata| {
                metadata.modules.contains(&builtin_key).then(|| {
                    metadata
                        .firmware
                        .get(&builtin_key)
                        .cloned()
                        .unwrap_or_default()
                })
            })
            .or_else(|| {
                if timed_out || Instant::now() >= overall_deadline {
                    timed_out = true;
                    return None;
                }
                let Some(modinfo) = modinfo else {
                    unavailable_metadata = true;
                    return None;
                };
                match query_module_firmware(modinfo, &module, overall_deadline) {
                    Ok(result) => {
                        if result.is_none() {
                            unavailable_metadata = true;
                        }
                        result
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::TimedOut => {
                        timed_out = true;
                        None
                    }
                    Err(_) => {
                        unavailable_metadata = true;
                        None
                    }
                }
            });

        let files = metadata
            .as_ref()
            .map(|names| {
                names
                    .iter()
                    .map(|name| zenit::FirmwareFile {
                        name: name.clone(),
                        present: firmware_file_present(name),
                    })
                    .collect()
            })
            .unwrap_or_default();
        modules.push(zenit::ModuleFirmware {
            module,
            metadata_available: metadata.is_some(),
            files,
        });
    }

    if unavailable_metadata {
        warnings.push(
            text(
                "Für mindestens ein Modul fehlen die Firmware-Angaben.",
                "Firmware metadata was unavailable for one or more local modules.",
            )
            .to_owned(),
        );
    }
    if timed_out {
        warnings.push(
            text("Die Abfrage der Firmware-Angaben hat ihre Zeitgrenze erreicht; einige Module wurden nicht geprüft.", "Firmware metadata lookup reached its time limit; some modules were not checked.")
                .to_owned(),
        );
    }

    zenit::FirmwareInventory {
        schema_version: zenit::FIRMWARE_SCHEMA,
        cpu_microcode: platform.cpu_microcode,
        secure_boot_enabled: platform.secure_boot_enabled,
        kernel_lockdown_mode: platform.kernel_lockdown_mode,
        modules,
        warnings,
    }
}

#[derive(Serialize)]
struct DiagnosticsReport {
    schema_version: &'static str,
    inventory: zenit::Inventory,
    firmware: zenit::FirmwareInventory,
    packages: PackageInventory,
}

fn print_diagnostics(as_json: bool) -> Result<ExitCode, String> {
    let inventory = collect_host_inventory(false).map_err(|error| {
        format!(
            "{}: {error}",
            text(
                "Hardwarediagnose fehlgeschlagen",
                "hardware diagnostics failed"
            )
        )
    })?;
    let firmware = firmware_report_for_inventory(&inventory, collect_firmware_platform_evidence());
    let packages = collect_package_report(&inventory);
    let report = DiagnosticsReport {
        schema_version: "zenit-diagnostics-v1",
        inventory,
        firmware,
        packages,
    };

    if as_json {
        let json = serde_json::to_vec_pretty(&report).map_err(|error| {
            format!(
                "{}: {error}",
                text(
                    "JSON-Diagnose fehlgeschlagen",
                    "could not serialize JSON diagnostics"
                )
            )
        })?;
        write_stdout(|output| {
            output.write_all(&json)?;
            output.write_all(b"\n")
        })?;
    } else {
        let total = report.inventory.devices.len();
        let temperature_sensors = report.inventory.temperature_sensors.len();
        let bound = report
            .inventory
            .devices
            .iter()
            .filter(|device| device.driver.is_some())
            .count();
        let candidate_devices = report
            .inventory
            .devices
            .iter()
            .filter(|device| !device.candidate_drivers.is_empty())
            .count();
        let blacklisted_modules = report
            .inventory
            .module_resolutions
            .iter()
            .filter(|module| module.blacklisted)
            .count();
        let blacklisted_dependencies = report
            .inventory
            .module_resolutions
            .iter()
            .map(|module| module.blacklisted_dependencies.len())
            .sum::<usize>();
        let resolved_modules = report
            .inventory
            .module_resolutions
            .iter()
            .filter(|module| module.available)
            .count();
        let loaded_modules = report
            .inventory
            .module_resolutions
            .iter()
            .filter(|module| module.loaded == Some(true))
            .count();
        let unresolved = report
            .inventory
            .devices
            .iter()
            .filter(|device| device.driver.is_none() && device.candidate_drivers.is_empty())
            .count();
        let firmware_files: Vec<_> = report
            .firmware
            .modules
            .iter()
            .flat_map(|module| &module.files)
            .collect();
        let package_owned_modules = report
            .packages
            .modules
            .iter()
            .filter(|module| module.source == "dpkg-owned")
            .count();
        write_stdout(|output| {
            localized_line!(
                output,
                "Zenit-Diagnose ({})",
                "Zenit diagnostics ({})",
                report.schema_version
            )?;
            localized_line!(output, "sysfs-Einträge: {total}", "sysfs entries: {total}")?;
            localized_line!(
                output,
                "Temperaturmesswerte: {temperature_sensors}",
                "temperature sensor readings: {temperature_sensors}"
            )?;
            localized_line!(
                output,
                "Einträge mit zugeordnetem Treiber: {bound}",
                "bound driver entries: {bound}"
            )?;
            localized_line!(
                output,
                "Einträge mit lokalen Treiberkandidaten: {candidate_devices}",
                "entries with local driver candidates: {candidate_devices}"
            )?;
            localized_line!(
                output,
                "Ausdrücklich gesperrte Modulkandidaten: {blacklisted_modules}",
                "candidate modules with explicit blacklist directives: {blacklisted_modules}"
            )?;
            localized_line!(
                output,
                "Ausdrücklich gesperrte Abhängigkeiten: {blacklisted_dependencies}",
                "dependencies with explicit blacklist directives: {blacklisted_dependencies}"
            )?;
            localized_line!(
                output,
                "Modulkandidaten mit lokal aufgelösten Abhängigkeiten: {resolved_modules}/{}",
                "candidate modules with local dependency resolution: {resolved_modules}/{}",
                report.inventory.module_resolutions.len()
            )?;
            localized_line!(
                output,
                "Bereits im Kernel vorhandene Module: {loaded_modules}",
                "candidate modules already present in the kernel: {loaded_modules}"
            )?;
            localized_line!(
                output,
                "Einträge ohne Treiberkandidaten: {unresolved} (Unterstützung unbekannt)",
                "entries without a driver candidate: {unresolved} (not classified as unsupported)"
            )?;
            localized_line!(
                output,
                "Angegebene Firmwaredateien: {} vorhanden, {} nicht gefunden",
                "declared firmware files: {} present, {} not found",
                firmware_files.iter().filter(|file| file.present).count(),
                firmware_files.iter().filter(|file| !file.present).count()
            )?;
            localized_line!(
                output,
                "Kernelmodule mit dpkg-Paketzuordnung: {package_owned_modules}",
                "kernel modules with dpkg package provenance: {package_owned_modules}"
            )?;
            localized_line!(
                output,
                "CPU-Mikrocode-Revisionen: {}",
                "CPU microcode revisions: {}",
                if report.firmware.cpu_microcode.revisions.is_empty() {
                    text("nicht gemeldet", "not exposed").to_owned()
                } else {
                    report.firmware.cpu_microcode.revisions.join(", ")
                }
            )?;
            writeln!(
                output,
                "UEFI Secure Boot: {}",
                secure_boot_label(report.firmware.secure_boot_enabled)
            )?;
            localized_line!(
                output,
                "Kernel-Sperrmodus: {}",
                "Kernel lockdown: {}",
                report
                    .firmware
                    .kernel_lockdown_mode
                    .as_deref()
                    .unwrap_or(text("nicht gemeldet", "not exposed"))
            )
        })?;
        for warning in report
            .inventory
            .warnings
            .iter()
            .chain(report.firmware.warnings.iter())
            .chain(report.packages.warnings.iter())
        {
            eprintln!("{}: {warning}", text("Warnung", "Warning"));
        }
    }

    Ok(ExitCode::SUCCESS)
}

#[derive(Serialize)]
struct PackageInventory {
    schema_version: &'static str,
    modules: Vec<ModulePackage>,
    warnings: Vec<String>,
}

#[derive(Serialize)]
struct ModulePackage {
    module: String,
    source: &'static str,
    packages: Vec<String>,
}

fn print_packages(as_json: bool) -> Result<ExitCode, String> {
    let inventory = collect_host_inventory(false).map_err(|error| {
        localized!(
            "Die Kernelmodule ließen sich nicht einlesen: {error}",
            "kernel module inventory failed: {error}"
        )
    })?;
    let report = collect_package_report(&inventory);

    if as_json {
        let json = serde_json::to_vec_pretty(&report).map_err(|error| {
            localized!(
                "Der Paketbericht ließ sich nicht ausgeben: {error}",
                "could not serialize package report: {error}"
            )
        })?;
        write_stdout(|output| {
            output.write_all(&json)?;
            output.write_all(b"\n")
        })?;
    } else {
        write_stdout(|output| {
            localized_line!(
                output,
                "Zenit-Paketzuordnung der Kernelmodule ({})",
                "Zenit kernel module package evidence ({})",
                report.schema_version
            )?;
            for module in &report.modules {
                let packages = if module.packages.is_empty() {
                    text("keine dpkg-Zuordnung", "no dpkg owner").to_owned()
                } else {
                    module.packages.join(", ")
                };
                writeln!(
                    output,
                    "{}: {} ({packages})",
                    module.module,
                    source_text(module.source)
                )?;
            }
            Ok(())
        })?;
        for warning in &report.warnings {
            eprintln!("{}: {warning}", text("Warnung", "Warning"));
        }
    }

    Ok(ExitCode::SUCCESS)
}

fn collect_package_report(inventory: &zenit::Inventory) -> PackageInventory {
    let mut module_names = BTreeSet::new();
    for device in &inventory.devices {
        if let Some(module) = device.driver_module.as_deref() {
            if zenit::is_valid_module_name(module) {
                module_names.insert(module.to_owned());
            }
        }
        module_names.extend(
            device
                .candidate_drivers
                .iter()
                .filter(|module| zenit::is_valid_module_name(module))
                .cloned(),
        );
    }
    for resolution in &inventory.module_resolutions {
        if zenit::is_valid_module_name(&resolution.module) {
            module_names.insert(resolution.module.clone());
        }
        module_names.extend(
            resolution
                .dependencies
                .iter()
                .filter(|module| zenit::is_valid_module_name(module))
                .cloned(),
        );
    }

    let builtin_modules = read_builtin_metadata().map(|metadata| metadata.modules);
    let modinfo = ["/usr/sbin/modinfo", "/sbin/modinfo"]
        .into_iter()
        .find(|path| Path::new(path).is_file());
    let dpkg_query = ["/usr/bin/dpkg-query", "/bin/dpkg-query"]
        .into_iter()
        .find(|path| Path::new(path).is_file());
    let modules_directory = kernel_module_directory().ok();
    let mut warnings = inventory.warnings.clone();
    let mut records = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut timed_out = false;

    for module in module_names {
        let key = normalize_module_name(&module);
        if builtin_modules
            .as_ref()
            .is_some_and(|builtins| builtins.contains(&key))
        {
            records.push(ModulePackage {
                module,
                source: "built-in",
                packages: Vec::new(),
            });
            continue;
        }

        let Some(modinfo) = modinfo else {
            warnings.push(
                text(
                    "modinfo fehlt; die Herkunft der Module wurde nicht geprüft.",
                    "modinfo is unavailable; module package provenance was not checked.",
                )
                .to_owned(),
            );
            records.push(ModulePackage {
                module,
                source: "unavailable",
                packages: Vec::new(),
            });
            continue;
        };
        if Instant::now() >= deadline {
            timed_out = true;
            records.push(ModulePackage {
                module,
                source: "not-checked",
                packages: Vec::new(),
            });
            continue;
        }

        let module_path = match run_bounded_command(modinfo, &["-n", &module], deadline) {
            Ok(output) if output.status.success() => String::from_utf8(output.stdout)
                .ok()
                .map(|path| path.trim().to_owned())
                .filter(|path| !path.is_empty()),
            Err(error) if error.kind() == std::io::ErrorKind::TimedOut => {
                timed_out = true;
                None
            }
            _ => None,
        };
        let Some(module_path) = module_path else {
            records.push(ModulePackage {
                module,
                source: "metadata-unavailable",
                packages: Vec::new(),
            });
            continue;
        };
        if module_path == "(builtin)" {
            records.push(ModulePackage {
                module,
                source: "built-in",
                packages: Vec::new(),
            });
            continue;
        }
        let path = Path::new(&module_path);
        let path_is_local = modules_directory
            .as_deref()
            .is_some_and(|root| is_local_module_path(path, root));
        if !path_is_local || !path.is_file() {
            records.push(ModulePackage {
                module,
                source: "module-file-unavailable",
                packages: Vec::new(),
            });
            continue;
        }
        let Some(dpkg_query) = dpkg_query else {
            warnings.push(
                text(
                    "dpkg-query fehlt; die Pakete der Module wurden nicht ermittelt.",
                    "dpkg-query is unavailable; module package owners were not checked.",
                )
                .to_owned(),
            );
            records.push(ModulePackage {
                module,
                source: "module-file-present",
                packages: Vec::new(),
            });
            continue;
        };
        if Instant::now() >= deadline {
            timed_out = true;
            records.push(ModulePackage {
                module,
                source: "not-checked",
                packages: Vec::new(),
            });
            continue;
        }
        let mut packages = Vec::new();
        for spelling in owner_lookup_paths(path) {
            if !packages.is_empty() || Instant::now() >= deadline {
                break;
            }
            match run_bounded_command(dpkg_query, &["-S", &spelling], deadline) {
                Ok(output) if output.status.success() => {
                    packages = parse_package_owners(&output.stdout);
                }
                Err(error) if error.kind() == std::io::ErrorKind::TimedOut => timed_out = true,
                _ => {}
            }
        }
        records.push(ModulePackage {
            module,
            source: if packages.is_empty() {
                "module-file-present"
            } else {
                "dpkg-owned"
            },
            packages,
        });
    }

    if timed_out {
        warnings.push(
            text("Die Zuordnung der Kernelmodule zu Paketen hat ihre Zeitgrenze erreicht; einige Einträge wurden nicht geprüft.", "Kernel module package lookup reached its time limit; some entries were not checked.")
                .to_owned(),
        );
    }

    PackageInventory {
        schema_version: "zenit-packages-v1",
        modules: records,
        warnings,
    }
}

/// The spellings of a module file that dpkg may know it by, the real one
/// first. With a merged /usr `modinfo` names `/lib/modules/…`, while the
/// kernel package lists the same file as `/usr/lib/modules/…`; asking dpkg
/// only for the first found no owner for any module.
fn owner_lookup_paths(path: &Path) -> Vec<String> {
    let mut spellings = Vec::new();
    for candidate in [std::fs::canonicalize(path).ok(), Some(path.to_owned())] {
        let Some(text) = candidate.as_deref().and_then(Path::to_str) else {
            continue;
        };
        if !spellings.iter().any(|known| known == text) {
            spellings.push(text.to_owned());
        }
    }
    spellings
}

fn parse_package_owners(output: &[u8]) -> Vec<String> {
    let mut packages = output
        .split(|byte| *byte == b'\n')
        .filter_map(|line| std::str::from_utf8(line).ok())
        .filter_map(|line| line.split_once(": ").map(|(package, _)| package.trim()))
        .filter(|package| {
            !package.is_empty()
                && package.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'.' | b'-' | b':')
                })
        })
        .map(str::to_owned)
        .collect::<Vec<_>>();
    packages.sort_unstable();
    packages.dedup();
    packages
}

fn query_module_firmware(
    modinfo: &str,
    module: &str,
    overall_deadline: Instant,
) -> std::io::Result<Option<Vec<String>>> {
    if !zenit::is_valid_module_name(module) {
        return Ok(None);
    }
    let output = run_bounded_command(modinfo, &["-F", "firmware", module], overall_deadline)?;
    if !output.status.success() {
        return Ok(None);
    }

    let mut firmware_names = output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter_map(|line| std::str::from_utf8(line).ok())
        .map(str::trim)
        .filter(|name| zenit::valid_firmware_name(name))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    firmware_names.sort_unstable();
    firmware_names.dedup();
    Ok(Some(firmware_names))
}

struct BuiltinMetadata {
    modules: HashSet<String>,
    firmware: HashMap<String, Vec<String>>,
}

fn read_builtin_metadata() -> Option<BuiltinMetadata> {
    let directory = kernel_module_directory().ok()?;
    let modules_path = directory.join("modules.builtin");
    let modinfo_path = directory.join("modules.builtin.modinfo");
    let modules_data = read_bounded_file(&modules_path)?;
    let modinfo_data = read_bounded_file(&modinfo_path)?;
    parse_builtin_metadata(&modules_data, &modinfo_data)
}

fn parse_builtin_metadata(modules_data: &[u8], modinfo_data: &[u8]) -> Option<BuiltinMetadata> {
    let modules = std::str::from_utf8(modules_data)
        .ok()?
        .lines()
        .filter_map(|path| Path::new(path).file_stem()?.to_str())
        .filter(|module| zenit::is_valid_module_name(module))
        .map(normalize_module_name)
        .collect();

    let mut firmware = HashMap::<String, Vec<String>>::new();
    for record in modinfo_data.split(|byte| *byte == 0) {
        let Ok(record) = std::str::from_utf8(record) else {
            continue;
        };
        let Some((key, value)) = record.split_once('=') else {
            continue;
        };
        let Some((module, field)) = key.rsplit_once('.') else {
            continue;
        };
        if field == "firmware"
            && zenit::is_valid_module_name(module)
            && zenit::valid_firmware_name(value)
        {
            firmware
                .entry(normalize_module_name(module))
                .or_default()
                .push(value.to_owned());
        }
    }
    for names in firmware.values_mut() {
        names.sort_unstable();
        names.dedup();
    }

    Some(BuiltinMetadata { modules, firmware })
}

fn read_bounded_file(path: &Path) -> Option<Vec<u8>> {
    read_bounded_file_with_limit(path, 64 * 1024 * 1024)
}

fn read_bounded_file_with_limit(path: &Path, max_bytes: usize) -> Option<Vec<u8>> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() > max_bytes as u64 {
        return None;
    }
    let mut contents = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(max_bytes as u64 + 1)
        .read_to_end(&mut contents)
        .ok()?;
    (contents.len() <= max_bytes).then_some(contents)
}

fn kernel_module_directory() -> std::io::Result<PathBuf> {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease")?;
    let release = release.trim();
    if !is_safe_kernel_release(release) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid kernel release",
        ));
    }
    Ok(Path::new("/lib/modules").join(release))
}

fn is_safe_kernel_release(release: &str) -> bool {
    !release.is_empty()
        && release.len() <= 128
        && release
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'+' | b'-'))
        && Path::new(release)
            .components()
            .all(|component| matches!(component, std::path::Component::Normal(_)))
}

fn is_local_module_path(path: &Path, modules_directory: &Path) -> bool {
    path.is_absolute()
        && path.starts_with(modules_directory)
        && path.components().all(|component| {
            matches!(
                component,
                std::path::Component::RootDir | std::path::Component::Normal(_)
            )
        })
}

fn normalize_module_name(module: &str) -> String {
    module.replace('-', "_")
}

fn firmware_file_present(name: &str) -> bool {
    firmware_file_present_in(
        name,
        &[Path::new("/lib/firmware"), Path::new("/usr/lib/firmware")],
    )
}

fn firmware_file_present_in(name: &str, roots: &[&Path]) -> bool {
    if !zenit::valid_firmware_name(name) {
        return false;
    }
    roots.iter().any(|root| {
        let path = root.join(name);
        path.is_file()
            || [".xz", ".zst", ".gz"].iter().any(|suffix| {
                let mut compressed = path.as_os_str().to_os_string();
                compressed.push(suffix);
                Path::new(&compressed).is_file()
            })
    })
}

fn add_builtin_driver_candidates(inventory: &mut zenit::Inventory) {
    let mut device_indexes = std::collections::HashMap::<String, Vec<usize>>::new();
    for (index, device) in inventory.devices.iter().enumerate() {
        if device.driver.is_none() && device.candidate_drivers.is_empty() {
            if let Some(modalias) = device
                .modalias
                .as_deref()
                .filter(|value| is_safe_modalias(value))
            {
                device_indexes
                    .entry(modalias.to_owned())
                    .or_default()
                    .push(index);
            }
        }
    }

    if device_indexes.is_empty() {
        return;
    }

    let Some(modprobe) = ["/usr/sbin/modprobe", "/sbin/modprobe"]
        .into_iter()
        .find(|path| Path::new(path).is_file())
    else {
        inventory.warnings.push(
            text(
                "modprobe fehlt; fest eingebaute Treiber ließen sich nicht ermitteln.",
                "modprobe is unavailable; built-in driver candidates could not be resolved.",
            )
            .to_owned(),
        );
        return;
    };

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut aliases = device_indexes.into_iter().collect::<Vec<_>>();
    aliases.sort_unstable_by(|left, right| left.0.cmp(&right.0));

    for (alias_index, (alias, indexes)) in aliases.iter().enumerate() {
        if alias_index >= 128 || Instant::now() >= deadline {
            inventory.warnings.push(
                text("Die Suche nach passenden Treibern hat ihre Grenze für Zeit oder Anzahl erreicht; einige Treiber fehlen möglicherweise.", "Local driver-candidate lookup reached its time or alias limit; some candidates may be missing.")
                    .to_owned(),
            );
            break;
        }
        match resolve_builtin_alias(modprobe, alias, deadline) {
            Ok(modules) => {
                for index in indexes {
                    inventory.devices[*index].candidate_drivers = modules.clone();
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                inventory.warnings.push(
                    text(
                        "Die Auflösung der Modul-Aliase ließ sich nicht starten.",
                        "The local module alias resolver could not be started.",
                    )
                    .to_owned(),
                );
                break;
            }
            Err(_) => {
                inventory.warnings.push(
                    text("Einige fest eingebaute Treiber ließen sich innerhalb der Grenzen nicht ermitteln.", "Some local built-in driver candidates could not be resolved within the safe lookup limits.")
                        .to_owned(),
                );
                break;
            }
        }
    }
}

fn is_safe_modalias(alias: &str) -> bool {
    !alias.is_empty()
        && alias.len() <= 4096
        && alias.is_ascii()
        && alias.contains(':')
        && alias.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'_' | b'.' | b'-' | b'+')
        })
}

fn resolve_builtin_alias(
    modprobe: &str,
    alias: &str,
    overall_deadline: Instant,
) -> std::io::Result<Vec<String>> {
    let output = run_bounded_command(modprobe, &["--resolve-alias", alias], overall_deadline)?;
    if !output.status.success() {
        return Ok(Vec::new());
    }
    let mut modules = output
        .stdout
        .split(|byte| byte.is_ascii_whitespace())
        .filter_map(|module| std::str::from_utf8(module).ok())
        .filter(|module| {
            !module.is_empty()
                && module
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        })
        .map(str::to_owned)
        .collect::<Vec<_>>();
    modules.sort_unstable();
    modules.dedup();
    Ok(modules)
}

fn run_bounded_command(
    program: &str,
    arguments: &[&str],
    overall_deadline: Instant,
) -> std::io::Result<std::process::Output> {
    run_bounded_command_with_limit(program, arguments, overall_deadline, 1024 * 1024)
}

fn run_bounded_command_with_limit(
    program: &str,
    arguments: &[&str],
    overall_deadline: Instant,
    max_output_bytes: usize,
) -> std::io::Result<std::process::Output> {
    let mut child = ProcessCommand::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdout = child.stdout.take().ok_or_else(|| {
        std::io::Error::other("local metadata command did not provide an output stream")
    })?;
    let reader = thread::spawn(move || {
        let mut output = Vec::new();
        let mut buffer = [0; 8192];
        let mut exceeded_limit = false;
        loop {
            let count = stdout.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            let remaining = max_output_bytes.saturating_sub(output.len());
            output.extend_from_slice(&buffer[..count.min(remaining)]);
            exceeded_limit |= count > remaining;
        }
        if exceeded_limit {
            Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "local metadata output exceeded its size limit",
            ))
        } else {
            Ok(output)
        }
    });
    let deadline = (Instant::now() + Duration::from_millis(250)).min(overall_deadline);

    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err(error);
            }
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "local metadata query timed out",
            ));
        }
        thread::sleep(Duration::from_millis(5));
    };

    let stdout = reader
        .join()
        .map_err(|_| std::io::Error::other("local metadata output reader failed"))??;
    Ok(std::process::Output {
        status,
        stdout,
        stderr: Vec::new(),
    })
}

fn print_help() -> Result<(), String> {
    let help = format!("{}\n\n{}\n  \
         zenit inventory [--json] [--include-hardware-ids]\n  \
         zenit firmware [--json]\n  \
         zenit diagnose [--json]\n  \
         zenit packages [--json]\n  \
         zenit bios [status|refresh|update|wizard]\n  \
         zenit manage plan|apply|enable|disable|rollback|profile-on|profile-off|automatic\n  \
         zenit touchpad [--json] [--apply] ({})\n  \
         zenit --help\n  \
         zenit --version\n\n\
         {}",
 text("Zenit – Linux-Hardwareübersicht","Zenit – Linux hardware inventory"),
 text("Aufruf:", "Usage:"),
 text("hid_rmi für ein ungebundenes SV9-Touchpad laden","load hid_rmi for an unbound SV9 pad"),
 text("inventory und manage plan ändern nichts. Systemänderungen erfordern Administratorrechte. inventory zeigt lokale Kernelmodule an und verbirgt Hardware-IDs, sofern sie nicht ausdrücklich angefordert wurden. firmware prüft lokale Dateien und installiert nichts.",
 "inventory and manage plan are read-only. System changes require administrator privileges. inventory lists local kernel module candidates and redacts hardware IDs unless explicitly requested. firmware checks local files and does not install firmware."));
    write_stdout(|output| writeln!(output, "{help}"))
}

/// How a module was found, in words. The JSON report keeps the token.
fn source_text(source: &'static str) -> &'static str {
    match source {
        "built-in" => text("fest im Kernel", "built into the kernel"),
        "unavailable" => text("nicht verfügbar", "unavailable"),
        "not-checked" => text("nicht geprüft", "not checked"),
        "metadata-unavailable" => text("Angaben fehlen", "metadata unavailable"),
        "module-file-unavailable" => text("Moduldatei fehlt", "module file unavailable"),
        "module-file-present" => text("Moduldatei vorhanden", "module file present"),
        "dpkg-owned" => text("aus einem Paket", "owned by a package"),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_argument_that_is_not_utf8_is_an_unknown_command() {
        use std::os::unix::ffi::OsStringExt;
        let odd = std::ffi::OsString::from_vec(vec![0xff, 0xfe]);
        let arguments = arguments([odd].into_iter());
        assert_eq!(arguments.len(), 1);
        assert!(parse_args(arguments).is_err());
    }

    #[test]
    fn module_owners_are_looked_up_under_the_real_path_first() {
        let root = std::env::temp_dir().join(format!("zenit-owner-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let modules = root.join("usr/lib/modules/6.12");
        std::fs::create_dir_all(&modules).unwrap();
        std::fs::write(modules.join("ahci.ko.xz"), b"").unwrap();
        // Merged /usr: /lib is a link to usr/lib.
        std::os::unix::fs::symlink("usr/lib", root.join("lib")).unwrap();
        let real = std::fs::canonicalize(&root).unwrap();

        let named_by_modinfo = real.join("lib/modules/6.12/ahci.ko.xz");
        assert_eq!(
            owner_lookup_paths(&named_by_modinfo),
            [
                real.join("usr/lib/modules/6.12/ahci.ko.xz")
                    .to_str()
                    .unwrap()
                    .to_owned(),
                named_by_modinfo.to_str().unwrap().to_owned(),
            ]
        );
        // Without a link there is one spelling, and a missing file keeps its name.
        let direct = real.join("usr/lib/modules/6.12/ahci.ko.xz");
        assert_eq!(owner_lookup_paths(&direct), [direct.to_str().unwrap()]);
        let missing = real.join("lib/modules/6.12/gone.ko");
        assert_eq!(owner_lookup_paths(&missing), [missing.to_str().unwrap()]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejects_unknown_commands() {
        assert!(parse_args(vec!["install-drivers".to_owned()]).is_err());
    }

    #[test]
    fn accepts_json_inventory_command() {
        assert!(matches!(
            parse_args(vec![
                "inventory".to_owned(),
                "--json".to_owned(),
                "--include-hardware-ids".to_owned()
            ]),
            Ok(Command::Inventory {
                json: true,
                include_hardware_ids: true
            })
        ));
    }

    #[test]
    fn accepts_firmware_json_command_and_rejects_duplicate_flags() {
        assert!(matches!(
            parse_args(vec!["firmware".to_owned(), "--json".to_owned()]),
            Ok(Command::Firmware { json: true })
        ));
        assert!(parse_args(vec![
            "firmware".to_owned(),
            "--json".to_owned(),
            "--json".to_owned()
        ])
        .is_err());
    }

    #[test]
    fn accepts_privacy_safe_diagnostics_json_command() {
        assert!(matches!(
            parse_args(vec!["diagnose".to_owned(), "--json".to_owned()]),
            Ok(Command::Diagnose { json: true })
        ));
        assert!(parse_args(vec![
            "diagnose".to_owned(),
            "--include-hardware-ids".to_owned()
        ])
        .is_err());
    }

    #[test]
    fn accepts_package_provenance_json_command() {
        assert!(matches!(
            parse_args(vec!["packages".to_owned(), "--json".to_owned()]),
            Ok(Command::Packages { json: true })
        ));
    }

    #[test]
    fn package_owner_parser_validates_and_deduplicates_output() {
        let output = b"linux-image-6.1: /lib/modules/file.ko\n\
                       linux-image-6.1: /lib/modules/file.ko\n\
                       bad/package: /lib/modules/evil.ko\n";
        assert_eq!(
            parse_package_owners(output),
            vec!["linux-image-6.1".to_owned()]
        );
    }

    #[test]
    fn parses_module_dependencies_without_exporting_module_paths() {
        let resolution = parse_module_resolution(
            "iTCO_wdt",
            b"insmod /lib/modules/6.1/kernel/drivers/watchdog/iTCO_vendor_support.ko\n\
              insmod /lib/modules/6.1/kernel/drivers/watchdog/iTCO_wdt.ko.xz\n",
        )
        .expect("parse module dependency output");
        assert!(resolution.available);
        assert!(!resolution.built_in);
        assert_eq!(
            resolution.dependencies,
            vec!["iTCO_vendor_support".to_owned()]
        );
        let json = serde_json::to_string(&resolution).expect("serialize resolution");
        assert!(!json.contains("/lib/modules"));

        let builtin = parse_module_resolution("acpi_cpufreq", b"builtin acpi_cpufreq\n")
            .expect("parse built-in module output");
        assert!(builtin.available);
        assert!(builtin.built_in);
    }

    #[test]
    fn checks_loaded_modules_without_accepting_unsafe_names() {
        let root = std::env::temp_dir().join(format!(
            "zenit-module-state-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock is after Unix epoch")
                .as_nanos()
        ));
        let loaded = root.join("example_module");
        std::fs::create_dir_all(&loaded).expect("create loaded module fixture");

        assert_eq!(module_load_state(&root, "example-module"), Some(true));
        assert_eq!(module_load_state(&root, "not_loaded"), Some(false));
        assert_eq!(module_load_state(&root, "../unsafe"), None);
        assert_eq!(
            loaded_dependency_names(
                &root,
                &["example-module".to_owned(), "not_loaded".to_owned()]
            ),
            Some(vec!["example-module".to_owned()])
        );
        assert_eq!(
            module_load_state(&root.join("missing-root"), "example-module"),
            None
        );

        std::fs::remove_dir_all(root).expect("remove module state fixture");
    }

    #[test]
    fn reads_firmware_declarations_from_builtin_metadata_records() {
        let metadata = parse_builtin_metadata(
            b"kernel/drivers/example/example-driver.ko\n",
            b"example_driver.firmware=vendor/example.bin\0example_driver.license=GPL\0",
        )
        .expect("parse built-in module metadata");
        assert!(metadata.modules.contains("example_driver"));
        assert_eq!(
            metadata.firmware.get("example_driver"),
            Some(&vec!["vendor/example.bin".to_owned()])
        );
    }

    #[test]
    fn bounded_file_reads_reject_contents_over_the_limit() {
        let root = std::env::temp_dir().join(format!(
            "zenit-bounded-file-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock is after Unix epoch")
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).expect("create bounded file fixture");
        let path = root.join("metadata");
        std::fs::write(&path, b"abc").expect("write bounded file fixture");

        assert_eq!(
            read_bounded_file_with_limit(&path, 3),
            Some(b"abc".to_vec())
        );
        assert_eq!(read_bounded_file_with_limit(&path, 2), None);

        std::fs::remove_dir_all(root).expect("remove bounded file fixture");
    }

    #[test]
    fn validates_kernel_release_and_module_paths_before_package_queries() {
        assert!(is_safe_kernel_release("6.17.13-2-pve"));
        assert!(!is_safe_kernel_release(""));
        assert!(!is_safe_kernel_release(".."));
        assert!(!is_safe_kernel_release("../etc"));

        let root = Path::new("/lib/modules/6.1");
        assert!(is_local_module_path(
            Path::new("/lib/modules/6.1/kernel/drivers/example.ko"),
            root
        ));
        assert!(!is_local_module_path(Path::new("/etc/passwd"), root));
        assert!(!is_local_module_path(
            Path::new("/lib/modules/6.1/../../etc/passwd"),
            root
        ));
    }

    #[test]
    fn detects_compressed_firmware_files_without_accepting_traversal() {
        let root = std::env::temp_dir().join(format!(
            "zenit-firmware-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock is after Unix epoch")
                .as_nanos()
        ));
        let firmware = root.join("vendor/example.bin.zst");
        std::fs::create_dir_all(firmware.parent().expect("firmware parent"))
            .expect("create firmware fixture");
        std::fs::write(&firmware, b"fixture").expect("write compressed firmware fixture");

        assert!(firmware_file_present_in(
            "vendor/example.bin",
            &[root.as_path()]
        ));
        assert!(!firmware_file_present_in(
            "../outside.bin",
            &[root.as_path()]
        ));

        std::fs::remove_dir_all(root).expect("remove firmware fixture");
    }

    #[test]
    fn identifiers_require_explicit_opt_in_and_duplicate_flags_are_rejected() {
        assert!(matches!(
            parse_args(vec!["inventory".to_owned()]),
            Ok(Command::Inventory {
                json: false,
                include_hardware_ids: false
            })
        ));
        assert!(parse_args(vec![
            "inventory".to_owned(),
            "--json".to_owned(),
            "--json".to_owned()
        ])
        .is_err());
    }

    #[test]
    fn only_exact_safe_modaliases_are_passed_to_the_builtin_resolver() {
        assert!(is_safe_modalias("pci:v00008086d00001234"));
        assert!(!is_safe_modalias(""));
        assert!(!is_safe_modalias("--help"));
        assert!(!is_safe_modalias("pci:*"));
        assert!(!is_safe_modalias("pci:v1234\n--help"));
    }
}
