// SPDX-License-Identifier: LicenseRef-MOL-1.0
use super::{apt_command, output, safe_changes, Plan, Result, DIR};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Clean,
    Applied,
    MissingSource,
    Blocked,
    Failed,
}
#[derive(Serialize, Deserialize, Debug)]
pub(super) struct Check {
    at: u64,
    outcome: Outcome,
    installed: usize,
    unavailable: usize,
    modules: usize,
}

#[derive(Default, Serialize, Debug)]
pub(super) struct Preview {
    pub(super) state: &'static str,
    versions: BTreeMap<String, String>,
    extra: usize,
}
fn explain(names: &BTreeSet<String>, remove: bool, text: &str) -> Preview {
    let mut versions = BTreeMap::new();
    let mut other = BTreeSet::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(op @ ("Inst" | "Conf" | "Remv" | "Purg")) = parts.next() else {
            continue;
        };
        let Some(pkg) = parts.next() else { continue };
        if !names.contains(pkg) {
            other.insert(pkg);
            continue;
        }
        if matches!(op, "Inst" | "Remv") {
            if let Some(v) = parts.next() {
                versions.insert(pkg.into(), v.trim_matches(['[', ']', '(', ')']).to_owned());
            }
        }
    }
    Preview {
        state: if safe_changes(text, names, remove) {
            "ready"
        } else {
            "blocked"
        },
        versions,
        extra: other.len(),
    }
}
pub(super) fn preview(names: &BTreeSet<String>, remove: bool) -> Preview {
    if names.is_empty() {
        return Preview {
            state: "empty",
            ..Default::default()
        };
    }
    match output(&mut apt_command(names, remove, true)) {
        Ok(s) => explain(names, remove, &s),
        Err(_) => Preview {
            state: "error",
            ..Default::default()
        },
    }
}
pub(super) fn read(dir: &Path) -> io::Result<Vec<Check>> {
    match fs::read(dir.join("checks.json")) {
        Ok(buf) => serde_json::from_slice(&buf).map_err(io::Error::other),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}
fn append(dir: &Path, item: Check) -> io::Result<()> {
    let mut checks = read(dir)?;
    checks.insert(0, item);
    checks.truncate(20);
    let tmp = dir.join("checks.tmp");
    fs::write(&tmp, serde_json::to_vec(&checks)?)?;
    fs::rename(tmp, dir.join("checks.json"))
}
#[derive(Default)]
pub(super) struct Run {
    pub(super) installed: usize,
    pub(super) unavailable: usize,
    pub(super) modules: usize,
    pub(super) blocked: bool,
    pub(super) missing: bool,
}
impl Run {
    fn finish(self, success: bool) -> Check {
        let outcome = if self.blocked {
            Outcome::Blocked
        } else if self.missing {
            Outcome::MissingSource
        } else if !success {
            Outcome::Failed
        } else if self.installed + self.modules > 0 {
            Outcome::Applied
        } else {
            Outcome::Clean
        };
        Check {
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            outcome,
            installed: self.installed,
            unavailable: self.unavailable,
            modules: self.modules,
        }
    }
    pub(super) fn record(self, result: Result<()>) -> Result<()> {
        let saved = append(Path::new(DIR), self.finish(result.is_ok()));
        result.and(saved.map_err(|e| {
            localized!(
                "Der Prüfverlauf ließ sich nicht speichern: {e}",
                "cannot save check history: {e}"
            )
        }))
    }
}
pub(super) fn attach(p: &mut Plan) {
    p.preview = preview(&p.install, false);
    if super::valid_undo(&p.rollback) {
        p.undo = preview(&p.rollback.keys().cloned().collect(), true);
    } else {
        p.undo.state = "changed";
    }
    p.checks = read(Path::new(DIR)).ok();
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dry_run_and_extra_changes() {
        let n = BTreeSet::from(["example".into()]);
        let p = explain(
            &n,
            false,
            "Inst example (2.1 Debian)\nConf example (2.1 Debian)",
        );
        assert_eq!(p.state, "ready");
        assert_eq!(p.versions["example"], "2.1");
        let p = explain(&n, false, "Inst example (2.1 Debian)\nRemv extra [4]");
        assert_eq!((p.state, p.extra), ("blocked", 1));
        assert_eq!(explain(&n, true, "Remv example [1]").state, "ready");
    }
    #[test]
    fn bounded_newest_first_and_no_raw_errors() {
        let dir = std::env::temp_dir().join(format!("zenit-history-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        for i in 0..23 {
            append(
                &dir,
                Run {
                    installed: i,
                    ..Default::default()
                }
                .finish(i != 22),
            )
            .unwrap();
        }
        let entries = read(&dir).unwrap();
        assert_eq!(entries.len(), 20);
        assert_eq!(entries[0].installed, 22);
        assert_eq!(entries[0].outcome, Outcome::Failed);
        assert_eq!(entries[19].installed, 3);
        fs::write(dir.join("checks.json"), "bad").unwrap();
        assert!(read(&dir).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn outcomes() {
        assert_eq!(Run::default().finish(true).outcome, Outcome::Clean);
        assert_eq!(
            Run {
                missing: true,
                ..Default::default()
            }
            .finish(false)
            .outcome,
            Outcome::MissingSource
        );
        assert_eq!(
            Run {
                blocked: true,
                ..Default::default()
            }
            .finish(false)
            .outcome,
            Outcome::Blocked
        );
    }
}
