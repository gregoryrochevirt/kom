// SPDX-License-Identifier: AGPL-3.0-or-later
//! kom settings carried in the `.kbak` application backup (`data/settings.json`), platform independent:
//! every value kom keeps under `HKCU\Software\kom` plus *Start with Windows* (Run key). `None` = value absent
//! from the registry (kom uses its default); a restore writes the present values and deletes the absent ones,
//! so the settings come back exactly as they were. The passphrase of the scheduled backups is not carried
//! (it is encrypted for the Windows account with DPAPI and would be useless on another one).
//! Also: retention of the backup copies and "is a scheduled backup due".

use serde::{Deserialize, Serialize};

pub const APP: &str = "kom";
pub const SPEEDS: [u32; 5] = [9600, 19200, 38400, 57600, 115200];
pub const KEEP_DEFAULT: u32 = 14;
pub const KEEP_CHOICES: [u32; 4] = [7, 14, 30, 90];
/// scheduled backup: 0 = off, 1 = at each start of kom, 2 = daily (at start if the last one is older than 24 h,
/// then every 24 h while kom runs)
pub const SCHEDULE_OFF: u32 = 0;
pub const SCHEDULE_STARTUP: u32 = 1;
pub const SCHEDULE_DAILY: u32 = 2;
const MAX_TEXT: usize = 1000;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// PuTTY speed (Speed, DWORD)
    pub speed: Option<u32>,
    /// putty.exe chosen by the user (PuttyPath, REG_SZ)
    pub putty_path: Option<String>,
    /// update check at startup (CheckAtStartup, DWORD 0/1)
    pub check_at_startup: Option<u32>,
    /// notification theme (Theme, DWORD 0 Auto / 1 Light / 2 Dark)
    pub theme: Option<u32>,
    /// GitHub repository of the updates (UpdateRepo, REG_SZ "owner/repo")
    pub update_repo: Option<String>,
    /// Start with Windows (HKCU\...\Run\kom present)
    pub start_with_windows: bool,
    /// scheduled backup destination folder (BackupDir, REG_SZ: local, mapped drive or UNC)
    pub backup_dir: Option<String>,
    /// copies kept in the destination (BackupKeep, DWORD)
    pub backup_keep: Option<u32>,
    /// scheduled backup (BackupSchedule, DWORD, see SCHEDULE_*)
    pub backup_schedule: Option<u32>,
}

pub fn repo_ok(r: &str) -> bool {
    let mut parts = r.split('/');
    let ok = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c));
    matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(b), None) if ok(a) && ok(b))
}

fn text_ok(s: &str) -> bool { !s.is_empty() && s.len() <= MAX_TEXT && !s.chars().any(|c| c.is_control()) }

impl Settings {
    /// values a restore may write (an edited or forged settings.json is refused as a whole)
    pub fn validate(&self) -> Result<(), String> {
        if let Some(v) = self.speed { if !SPEEDS.contains(&v) { return Err(format!("speed {v}")); } }
        if let Some(p) = &self.putty_path { if !text_ok(p) { return Err("putty_path".into()); } }
        if let Some(v) = self.check_at_startup { if v > 1 { return Err(format!("check_at_startup {v}")); } }
        if let Some(v) = self.theme { if v > 2 { return Err(format!("theme {v}")); } }
        if let Some(r) = &self.update_repo { if !r.is_empty() && !repo_ok(r) { return Err(format!("update_repo {r}")); } }
        if let Some(d) = &self.backup_dir { if !text_ok(d) { return Err("backup_dir".into()); } }
        if let Some(v) = self.backup_keep { if !(1..=999).contains(&v) { return Err(format!("backup_keep {v}")); } }
        if let Some(v) = self.backup_schedule { if v > SCHEDULE_DAILY { return Err(format!("backup_schedule {v}")); } }
        Ok(())
    }

    /// drops the values a restore would refuse (registry edited by hand), so that an export always re-imports
    pub fn sanitized(mut self) -> Settings {
        if self.speed.is_some_and(|v| !SPEEDS.contains(&v)) { self.speed = None; }
        if self.putty_path.as_deref().is_some_and(|p| !text_ok(p)) { self.putty_path = None; }
        if self.check_at_startup.is_some_and(|v| v > 1) { self.check_at_startup = Some(1); }
        if self.theme.is_some_and(|v| v > 2) { self.theme = None; }
        if self.update_repo.as_deref().is_some_and(|r| !r.is_empty() && !repo_ok(r)) { self.update_repo = None; }
        if self.backup_dir.as_deref().is_some_and(|d| !text_ok(d)) { self.backup_dir = None; }
        if self.backup_keep.is_some_and(|v| !(1..=999).contains(&v)) { self.backup_keep = None; }
        if self.backup_schedule.is_some_and(|v| v > SCHEDULE_DAILY) { self.backup_schedule = None; }
        self
    }

    pub fn to_json(&self) -> Vec<u8> { serde_json::to_vec_pretty(self).unwrap_or_default() }

    pub fn from_json(b: &[u8]) -> Result<Settings, String> {
        let s: Settings = serde_json::from_slice(b).map_err(|e| e.to_string())?;
        s.validate()?;
        Ok(s)
    }

    /// one line per setting, for the restore preview
    pub fn describe(&self, fr: bool) -> String {
        let none = if fr { "(par défaut)" } else { "(default)" };
        let opt = |v: &Option<String>| v.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| none.to_string());
        let num = |v: Option<u32>| v.map(|n| n.to_string()).unwrap_or_else(|| none.to_string());
        let yes_no = |b: bool| if b { if fr { "oui" } else { "yes" } } else if fr { "non" } else { "no" };
        let theme = match self.theme { Some(1) => if fr { "Clair" } else { "Light" }, Some(2) => if fr { "Sombre" } else { "Dark" }, _ => "Auto" };
        let sched = match self.backup_schedule {
            Some(SCHEDULE_STARTUP) => if fr { "au démarrage" } else { "at startup" },
            Some(SCHEDULE_DAILY) => if fr { "quotidienne" } else { "daily" },
            _ => if fr { "désactivée" } else { "off" },
        };
        let lines: [(&str, &str, String); 9] = [
            ("Vitesse PuTTY", "PuTTY speed", num(self.speed)),
            ("putty.exe", "putty.exe", opt(&self.putty_path)),
            ("Mises à jour au démarrage", "Updates at startup", self.check_at_startup.map(|v| yes_no(v != 0).to_string()).unwrap_or_else(|| none.into())),
            ("Thème de la notification", "Notification theme", theme.into()),
            ("Dépôt des mises à jour", "Update repository", opt(&self.update_repo)),
            ("Démarrer avec Windows", "Start with Windows", yes_no(self.start_with_windows).into()),
            ("Sauvegarde planifiée", "Scheduled backup", sched.into()),
            ("Dossier de destination", "Destination folder", opt(&self.backup_dir)),
            ("Copies gardées", "Copies kept", num(self.backup_keep)),
        ];
        let sep = if fr { " : " } else { ": " };
        lines.iter().map(|(f, e, v)| format!("{}{sep}{v}\n", if fr { f } else { e })).collect()
    }
}

/// Stamp `YYYYMMDD-HHMMSS` of a backup file name of this application and host
/// (`<app>-<host>-<stamp>-v<version>.kbak`, host already reduced by `kbak::file_name`), otherwise None.
pub fn backup_stamp<'a>(name: &'a str, app: &str, host: &str) -> Option<&'a str> {
    let rest = name.strip_prefix(app)?.strip_prefix('-')?.strip_prefix(host)?.strip_prefix('-')?;
    let rest = rest.strip_suffix(".kbak")?;
    let (stamp, ver) = rest.split_once("-v")?;
    let ok = stamp.len() == 15 && stamp.bytes().enumerate().all(|(i, c)| if i == 8 { c == b'-' } else { c.is_ascii_digit() });
    (ok && crate::kbak::parse_version(ver).is_some()).then_some(stamp)
}

/// Files to delete so that only the `keep` most recent backups of this application and host remain;
/// other files of the folder (other hosts, other applications, anything else) are never selected.
pub fn retention(names: &[String], app: &str, host: &str, keep: u32) -> Vec<String> {
    let mut ours: Vec<(&str, &String)> = names.iter().filter_map(|n| backup_stamp(n, app, host).map(|s| (s, n))).collect();
    ours.sort();
    let keep = keep.max(1) as usize;
    if ours.len() <= keep { return Vec::new(); }
    ours[..ours.len() - keep].iter().map(|(_, n)| (*n).clone()).collect()
}

/// Is a scheduled backup due? `last` = Unix time of the last successful one (None = never),
/// `at_start` = kom has just started.
pub fn backup_due(schedule: u32, last: Option<i64>, now: i64, at_start: bool) -> bool {
    match schedule {
        SCHEDULE_STARTUP => at_start,
        SCHEDULE_DAILY => last.is_none_or(|l| now - l >= 86_400 || now < l),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kbak;

    fn full() -> Settings {
        Settings {
            speed: Some(115200), putty_path: Some("C:\\Tools\\PuTTY\\putty.exe".into()), check_at_startup: Some(0),
            theme: Some(2), update_repo: Some("me/kom".into()), start_with_windows: true,
            backup_dir: Some("\\\\nas01\\sauvegardes\\kom".into()), backup_keep: Some(30), backup_schedule: Some(SCHEDULE_DAILY),
        }
    }

    #[test]
    fn settings_roundtrip_through_kbak() {
        let s = full();
        let (salt, nonce) = kbak::random().unwrap();
        let f = kbak::write(APP, "1.7.0", "2026-12-26T10:00:00+01:00", "poste01", 0,
                            &[("data/settings.json", &s.to_json())], "phrase de passe", salt, nonce).unwrap();
        let (_, items) = kbak::read(&f, APP, "1.7.0", "phrase de passe").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].0, "data/settings.json");
        assert_eq!(Settings::from_json(&items[0].1).unwrap(), s);
        // defaults (nothing in the registry) survive too
        let d = Settings::default();
        assert_eq!(Settings::from_json(&d.to_json()).unwrap(), d);
        // wrong passphrase: nothing restored
        assert_eq!(kbak::read(&f, APP, "1.7.0", "autre phrase").unwrap_err(), kbak::Error::PassOrAltered);
    }

    #[test]
    fn invalid_values_refused() {
        for bad in [r#"{"speed":1234,"start_with_windows":false}"#, r#"{"theme":3,"start_with_windows":false}"#,
                    r#"{"check_at_startup":2,"start_with_windows":false}"#, r#"{"update_repo":"a/b/c","start_with_windows":false}"#,
                    r#"{"backup_keep":0,"start_with_windows":false}"#, r#"{"backup_schedule":3,"start_with_windows":false}"#,
                    r#"{"putty_path":"a\nb","start_with_windows":false}"#, r#"{"unknown":1,"start_with_windows":false}"#,
                    r#"{"speed":9600}"#, "not json"] {
            assert!(Settings::from_json(bad.as_bytes()).is_err(), "{bad}");
        }
        assert!(Settings::from_json(br#"{"update_repo":"","start_with_windows":false}"#).is_ok());
        // values edited by hand in the registry: dropped at export, so the file always re-imports
        let s = Settings { speed: Some(1234), theme: Some(9), check_at_startup: Some(5), backup_keep: Some(0), ..full() }.sanitized();
        assert_eq!((s.speed, s.theme, s.check_at_startup, s.backup_keep), (None, None, Some(1), None));
        assert!(Settings::from_json(&s.to_json()).is_ok());
    }

    #[test]
    fn retention_keeps_the_most_recent_of_this_host() {
        let mut names: Vec<String> = (1..=5).map(|d| format!("kom-poste01-2026120{d}-020000-v1.7.0.kbak")).collect();
        names.push("kom-poste02-20261201-020000-v1.7.0.kbak".into());     // other host
        names.push("kabel-poste01-20261201-020000-v2.2.0.kbak".into());   // other application
        names.push("kom-poste01-notes.txt".into());
        names.push("kom-poste01-2026120-020000-v1.7.0.kbak".into());      // not a stamp
        assert_eq!(retention(&names, APP, "poste01", 3),
                   vec!["kom-poste01-20261201-020000-v1.7.0.kbak".to_string(), "kom-poste01-20261202-020000-v1.7.0.kbak".to_string()]);
        assert!(retention(&names, APP, "poste01", 14).is_empty());
        assert_eq!(retention(&names, APP, "poste01", 0).len(), 4);   // keep at least one
        assert_eq!(backup_stamp(&kbak::file_name(APP, "BUREAU-PC01", "20261226-100000", "1.7.0"), APP, "bureau-pc01"),
                   Some("20261226-100000"));
    }

    #[test]
    fn schedule() {
        assert!(!backup_due(SCHEDULE_OFF, None, 1000, true));
        assert!(backup_due(SCHEDULE_STARTUP, Some(999), 1000, true));
        assert!(!backup_due(SCHEDULE_STARTUP, None, 1000, false));
        assert!(backup_due(SCHEDULE_DAILY, None, 1000, false));
        assert!(!backup_due(SCHEDULE_DAILY, Some(1000), 1000 + 86_399, false));
        assert!(backup_due(SCHEDULE_DAILY, Some(1000), 1000 + 86_400, true));
        assert!(backup_due(SCHEDULE_DAILY, Some(5000), 1000, false));   // clock moved back
    }

    #[test]
    fn preview_text() {
        let t = full().describe(true);
        assert!(t.contains("Vitesse PuTTY : 115200") && t.contains("Sauvegarde planifiée : quotidienne"), "{t}");
        let t = Settings::default().describe(false);
        assert!(t.contains("PuTTY speed: (default)") && t.contains("Start with Windows: no"), "{t}");
    }
}
