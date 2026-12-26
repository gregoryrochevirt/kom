// SPDX-License-Identifier: AGPL-3.0-or-later
//! `.kbak` v1 backup file (format shared by the applications, fixed on 2026-12-26). Bytes, in order:
//! 1. magic `KBAK1\n`;
//! 2. one-line UTF-8 JSON header ended by `\n`: format, app, version, created, host, sha256 (of the plain
//!    tar.zst archive), kdf (scrypt, log_n 15, r 8, p 1, 16-byte salt), cipher (AES-256-GCM, 12-byte nonce);
//! 3. the rest: AES-256-GCM (16-byte tag at the end) of the tar + zstd archive, key = scrypt(passphrase UTF-8,
//!    salt, N=2^15, r=8, p=1, 32 bytes), AAD = the exact header line bytes without the `\n`.
//!
//! Inside the tar: `manifest.json` first (`{"app","version","created","host","files":[{"path","size","sha256"}]}`)
//! then the items under `data/`.
//! Reading: magic, app, version <= installed, decryption (failure = wrong passphrase or altered file), sha256 of
//! the archive = header, sha256 and size of each item = manifest.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::Aes256Gcm;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;

pub const MAGIC: &[u8] = b"KBAK1\n";
pub const LOG_N: u8 = 15;
pub const R: u32 = 8;
pub const P: u32 = 1;
const MAX_HEADER: usize = 4096;
const MAX_PLAIN: u64 = 16 << 20;   // 16 MB once decompressed: far above what kom stores, refuses "zip bombs"
const MAX_FILES: usize = 64;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Kdf { pub name: String, pub log_n: u8, pub r: u32, pub p: u32, pub salt: String }

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Cipher { pub name: String, pub nonce: String }

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Header {
    pub format: u32,
    pub app: String,
    pub version: String,
    pub created: String,
    pub host: String,
    pub sha256: String,
    pub kdf: Kdf,
    pub cipher: Cipher,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FileEntry { pub path: String, pub size: u64, pub sha256: String }

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Manifest { pub app: String, pub version: String, pub created: String, pub host: String, pub files: Vec<FileEntry> }

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// not a .kbak v1 file (magic)
    NotKbak,
    /// header unreadable or with unsupported parameters
    BadHeader(String),
    /// backup of another application
    WrongApp(String),
    /// backup made by a newer version than the installed one
    TooNew(String),
    /// AES-GCM authentication failed: wrong passphrase, altered content or altered header
    PassOrAltered,
    /// archive or item checksum, archive structure
    Integrity(String),
    Io(String),
}

impl Error {
    pub fn text(&self, fr: bool) -> String {
        match (self, fr) {
            (Error::NotKbak, true) => "Ce fichier n'est pas une sauvegarde .kbak v1.".into(),
            (Error::NotKbak, false) => "This file is not a .kbak v1 backup.".into(),
            (Error::BadHeader(s), true) => format!("En-tête de sauvegarde illisible ou non pris en charge : {s}"),
            (Error::BadHeader(s), false) => format!("Backup header unreadable or not supported: {s}"),
            (Error::WrongApp(a), true) => format!("Sauvegarde d'une autre application ({a}), pas de kom."),
            (Error::WrongApp(a), false) => format!("Backup of another application ({a}), not kom."),
            (Error::TooNew(v), true) => format!("Sauvegarde faite par kom {v}, plus récent que la version installée : mettre kom à jour d'abord."),
            (Error::TooNew(v), false) => format!("Backup made by kom {v}, newer than the installed version: update kom first."),
            (Error::PassOrAltered, true) => "Phrase de passe fausse ou fichier altéré (déchiffrement refusé).".into(),
            (Error::PassOrAltered, false) => "Wrong passphrase or altered file (decryption refused).".into(),
            (Error::Integrity(s), true) => format!("Contrôle d'intégrité en échec : {s}"),
            (Error::Integrity(s), false) => format!("Integrity check failed: {s}"),
            (Error::Io(s), _) => s.clone(),
        }
    }
}

pub fn sha256_hex(d: &[u8]) -> String { Sha256::digest(d).iter().map(|b| format!("{b:02x}")).collect() }

/// "1.2.3" (optional leading v) -> (1, 2, 3)
pub fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let v = v.strip_prefix(['v', 'V']).unwrap_or(v);
    let mut it = v.split('.').map(|x| if !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit()) { x.parse::<u64>().ok() } else { None });
    match (it.next(), it.next(), it.next(), it.next()) {
        (Some(Some(a)), Some(Some(b)), Some(Some(c)), None) => Some((a, b, c)),
        _ => None,
    }
}

fn derive_key(pass: &str, salt: &[u8]) -> Result<[u8; 32], Error> {
    let params = scrypt::Params::new(LOG_N, R, P).map_err(|e| Error::BadHeader(e.to_string()))?;
    let mut key = [0u8; 32];
    scrypt::scrypt(pass.as_bytes(), salt, &params, &mut key).map_err(|e| Error::BadHeader(e.to_string()))?;
    Ok(key)
}

// ---------- tar (ustar, regular files only) ----------

fn octal(field: &mut [u8], v: u64) {
    let s = format!("{:0w$o}", v, w = field.len() - 1);
    field[..s.len()].copy_from_slice(s.as_bytes());
    field[s.len()] = 0;
}

pub fn tar_build(files: &[(&str, &[u8])], mtime: u64) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    for (name, data) in files {
        if name.is_empty() || name.len() > 99 || !name.is_ascii() { return Err(Error::Io(format!("tar: bad name {name}"))); }
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        octal(&mut h[100..108], 0o644);
        octal(&mut h[108..116], 0);
        octal(&mut h[116..124], 0);
        octal(&mut h[124..136], data.len() as u64);
        octal(&mut h[136..148], mtime);
        h[148..156].copy_from_slice(b"        ");
        h[156] = b'0';
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        let sum: u32 = h.iter().map(|&b| b as u32).sum();
        let s = format!("{sum:06o}\0 ");
        h[148..156].copy_from_slice(s.as_bytes());
        out.extend_from_slice(&h);
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }
    out.resize(out.len() + 1024, 0);
    Ok(out)
}

fn parse_octal(f: &[u8]) -> Option<u64> {
    let s = std::str::from_utf8(f).ok()?.trim_matches(|c: char| c == '\0' || c == ' ');
    if s.is_empty() { return Some(0); }
    u64::from_str_radix(s, 8).ok()
}

pub fn tar_parse(t: &[u8]) -> Result<Vec<(String, Vec<u8>)>, Error> {
    let bad = |s: &str| Error::Integrity(format!("tar: {s}"));
    let mut files = Vec::new();
    let mut pos = 0;
    loop {
        let h = t.get(pos..pos + 512).ok_or_else(|| bad("truncated"))?;
        if h.iter().all(|&b| b == 0) { break; }
        let mut c = [0u8; 512];
        c.copy_from_slice(h);
        c[148..156].copy_from_slice(b"        ");
        let sum: u64 = c.iter().map(|&b| b as u64).sum();
        if parse_octal(&h[148..156]) != Some(sum) { return Err(bad("header checksum")); }
        if h[156] != b'0' && h[156] != 0 { return Err(bad("not a regular file")); }
        let n = h[..100].iter().position(|&b| b == 0).unwrap_or(100);
        let name = std::str::from_utf8(&h[..n]).map_err(|_| bad("name"))?.to_string();
        let size = parse_octal(&h[124..136]).ok_or_else(|| bad("size"))? as usize;
        pos += 512;
        let data = t.get(pos..pos.checked_add(size).ok_or_else(|| bad("size"))?).ok_or_else(|| bad("truncated"))?;
        files.push((name, data.to_vec()));
        if files.len() > MAX_FILES { return Err(bad("too many files")); }
        pos += size.div_ceil(512) * 512;
    }
    Ok(files)
}

fn path_ok(p: &str) -> bool {
    p.strip_prefix("data/").is_some_and(|r| !r.is_empty() && r.split('/').all(|s| !s.is_empty() && s != "." && s != ".."))
        && !p.contains('\\')
}

// ---------- write / read ----------

/// Builds a .kbak file. `files` = items stored under `data/` (paths given with the `data/` prefix).
/// `salt` (16 bytes) and `nonce` (12 bytes) come from the system random generator (see `random`).
#[allow(clippy::too_many_arguments)]
pub fn write(app: &str, version: &str, created: &str, host: &str, mtime: u64, files: &[(&str, &[u8])], pass: &str,
             salt: [u8; 16], nonce: [u8; 12]) -> Result<Vec<u8>, Error> {
    for (p, _) in files { if !path_ok(p) { return Err(Error::Io(format!("bad item path {p}"))); } }
    let manifest = Manifest {
        app: app.into(), version: version.into(), created: created.into(), host: host.into(),
        files: files.iter().map(|(p, d)| FileEntry { path: p.to_string(), size: d.len() as u64, sha256: sha256_hex(d) }).collect(),
    };
    let mj = serde_json::to_vec(&manifest).map_err(|e| Error::Io(e.to_string()))?;
    let mut all: Vec<(&str, &[u8])> = vec![("manifest.json", &mj)];
    all.extend_from_slice(files);
    let tar = tar_build(&all, mtime)?;
    let zst = ruzstd::encoding::compress_to_vec(&tar[..], ruzstd::encoding::CompressionLevel::Fastest);
    let header = Header {
        format: 1, app: app.into(), version: version.into(), created: created.into(), host: host.into(),
        sha256: sha256_hex(&zst),
        kdf: Kdf { name: "scrypt".into(), log_n: LOG_N, r: R, p: P, salt: B64.encode(salt) },
        cipher: Cipher { name: "AES-256-GCM".into(), nonce: B64.encode(nonce) },
    };
    let line = serde_json::to_string(&header).map_err(|e| Error::Io(e.to_string()))?;
    let key = derive_key(pass, &salt)?;
    let c = Aes256Gcm::new_from_slice(&key).map_err(|e| Error::Io(e.to_string()))?;
    let ct = c.encrypt(&nonce.into(), Payload { msg: &zst, aad: line.as_bytes() }).map_err(|_| Error::Io("encryption failed".into()))?;
    let mut out = Vec::with_capacity(MAGIC.len() + line.len() + 1 + ct.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(line.as_bytes());
    out.push(b'\n');
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Reads the clear header (no passphrase needed) and checks it: magic, format, parameters, application,
/// version <= installed. Returns the header and the exact header line (AAD) and the offset of the ciphertext.
pub fn read_header<'a>(b: &'a [u8], app: &str, installed: &str) -> Result<(Header, &'a [u8], usize), Error> {
    let rest = b.strip_prefix(MAGIC).ok_or(Error::NotKbak)?;
    let n = rest.iter().take(MAX_HEADER).position(|&c| c == b'\n').ok_or_else(|| Error::BadHeader("no header line".into()))?;
    let line = &rest[..n];
    let h: Header = serde_json::from_slice(line).map_err(|e| Error::BadHeader(e.to_string()))?;
    if h.format != 1 { return Err(Error::BadHeader(format!("format {}", h.format))); }
    if h.kdf.name != "scrypt" || h.kdf.log_n != LOG_N || h.kdf.r != R || h.kdf.p != P {
        return Err(Error::BadHeader("kdf".into()));
    }
    if h.cipher.name != "AES-256-GCM" { return Err(Error::BadHeader("cipher".into())); }
    if h.app != app { return Err(Error::WrongApp(h.app.clone())); }
    let (fv, iv) = (parse_version(&h.version).ok_or_else(|| Error::BadHeader(format!("version {}", h.version)))?,
                    parse_version(installed).ok_or_else(|| Error::BadHeader(format!("installed version {installed}")))?);
    if fv > iv { return Err(Error::TooNew(h.version.clone())); }
    Ok((h, line, MAGIC.len() + n + 1))
}

/// Full read: header checks, decryption, archive checksum, manifest checks. Returns the header and the items
/// under `data/` (path, content), in the archive order.
/// items of an archive: (path, content)
pub type Items = Vec<(String, Vec<u8>)>;

pub fn read(b: &[u8], app: &str, installed: &str, pass: &str) -> Result<(Header, Items), Error> {
    let (h, line, off) = read_header(b, app, installed)?;
    let salt = B64.decode(&h.kdf.salt).ok().filter(|s| s.len() == 16).ok_or_else(|| Error::BadHeader("salt".into()))?;
    let nonce: [u8; 12] = B64.decode(&h.cipher.nonce).ok().and_then(|n| n.try_into().ok()).ok_or_else(|| Error::BadHeader("nonce".into()))?;
    let key = derive_key(pass, &salt)?;
    let c = Aes256Gcm::new_from_slice(&key).map_err(|e| Error::Io(e.to_string()))?;
    let zst = c.decrypt(&nonce.into(), Payload { msg: &b[off..], aad: line }).map_err(|_| Error::PassOrAltered)?;
    if sha256_hex(&zst) != h.sha256.to_ascii_lowercase() { return Err(Error::Integrity("archive sha256".into())); }
    let mut dec = ruzstd::decoding::StreamingDecoder::new(&zst[..]).map_err(|e| Error::Integrity(format!("zstd: {e}")))?;
    let mut tar = Vec::new();
    (&mut dec).take(MAX_PLAIN + 1).read_to_end(&mut tar).map_err(|e| Error::Integrity(format!("zstd: {e}")))?;
    if tar.len() as u64 > MAX_PLAIN { return Err(Error::Integrity("archive too large".into())); }
    let mut items = tar_parse(&tar)?;
    if items.is_empty() || items[0].0 != "manifest.json" { return Err(Error::Integrity("manifest.json is not first".into())); }
    let m: Manifest = serde_json::from_slice(&items.remove(0).1).map_err(|e| Error::Integrity(format!("manifest: {e}")))?;
    if m.app != h.app || m.version != h.version || m.created != h.created || m.host != h.host {
        return Err(Error::Integrity("manifest differs from the header".into()));
    }
    if m.files.len() != items.len() { return Err(Error::Integrity("manifest file count".into())); }
    for (e, (p, d)) in m.files.iter().zip(&items) {
        if &e.path != p || !path_ok(p) { return Err(Error::Integrity(format!("item {p}"))); }
        if e.size != d.len() as u64 || e.sha256.to_ascii_lowercase() != sha256_hex(d) {
            return Err(Error::Integrity(format!("sha256 of {p}")));
        }
    }
    Ok((h, items))
}

/// `<app>-<host>-<YYYYMMDD-HHMMSS>-v<version>.kbak`; the host is reduced to [a-z0-9-]
pub fn file_name(app: &str, host: &str, stamp: &str, version: &str) -> String {
    format!("{app}-{}-{stamp}-v{version}.kbak", host_slug(host))
}

/// host name as written in the file names: lower case, [a-z0-9-] ("host" if empty)
pub fn host_slug(host: &str) -> String {
    let h: String = host.to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect();
    if h.is_empty() { "host".into() } else { h }
}

/// civil date from Unix seconds + UTC offset (minutes): ("2026-12-26T10:00:00+01:00", "20261226-100000")
pub fn timestamps(unix: i64, offset_min: i32) -> (String, String) {
    let t = unix + offset_min as i64 * 60;
    let (days, secs) = (t.div_euclid(86400), t.rem_euclid(86400));
    // days -> civil (H. Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    let (hh, mm, ss) = (secs / 3600, secs / 60 % 60, secs % 60);
    let sign = if offset_min < 0 { '-' } else { '+' };
    let o = offset_min.unsigned_abs();
    (format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}{sign}{:02}:{:02}", o / 60, o % 60),
     format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}"))
}

/// salt + nonce from the system random generator
pub fn random() -> Result<([u8; 16], [u8; 12]), Error> {
    let (mut s, mut n) = ([0u8; 16], [0u8; 12]);
    getrandom::fill(&mut s).and_then(|_| getrandom::fill(&mut n)).map_err(|e| Error::Io(format!("random: {e}")))?;
    Ok((s, n))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(pass: &str) -> Vec<u8> {
        let (s, n) = random().unwrap();
        write("kom", "1.7.0", "2026-12-26T10:00:00+01:00", "poste01", 1_798_275_600,
              &[("data/settings.json", br#"{"speed":115200}"#)], pass, s, n).unwrap()
    }

    #[test]
    fn roundtrip_and_layout() {
        let f = sample("phrase de passe");
        assert!(f.starts_with(MAGIC));
        let (h, items) = read(&f, "kom", "1.7.0", "phrase de passe").unwrap();
        assert_eq!((h.app.as_str(), h.version.as_str(), h.host.as_str()), ("kom", "1.7.0", "poste01"));
        assert_eq!(items, vec![("data/settings.json".to_string(), br#"{"speed":115200}"#.to_vec())]);
        // header = one JSON line with the fields of the format, in order
        let line = &f[MAGIC.len()..MAGIC.len() + f[MAGIC.len()..].iter().position(|&c| c == b'\n').unwrap()];
        let s = std::str::from_utf8(line).unwrap();
        assert!(s.starts_with(r#"{"format":1,"app":"kom","version":"1.7.0","created":"2026-12-26T10:00:00+01:00","host":"poste01","sha256":""#), "{s}");
        assert!(s.contains(r#""kdf":{"name":"scrypt","log_n":15,"r":8,"p":1,"salt":""#) && s.contains(r#""cipher":{"name":"AES-256-GCM","nonce":""#));
    }

    #[test]
    fn older_version_accepted_newer_refused() {
        let f = sample("x");
        assert!(read(&f, "kom", "2.0.0", "x").is_ok());
        assert_eq!(read(&f, "kom", "1.6.9", "x").unwrap_err(), Error::TooNew("1.7.0".into()));
        assert_eq!(read(&f, "kabel", "9.9.9", "x").unwrap_err(), Error::WrongApp("kom".into()));
    }

    /// KOM_KBAK_SAMPLE=<file>: writes a sample (passphrase "phrase de passe") for a check with another tool
    #[test]
    fn sample_for_external_check() {
        if let Ok(p) = std::env::var("KOM_KBAK_SAMPLE") { std::fs::write(p, sample("phrase de passe")).unwrap(); }
    }

    #[test]
    fn wrong_passphrase_refused() {
        assert_eq!(read(&sample("bonne"), "kom", "1.7.0", "mauvaise").unwrap_err(), Error::PassOrAltered);
    }

    #[test]
    fn altered_content_refused() {
        let f = sample("x");
        for i in [f.len() - 1, f.len() - 20, f.len() / 2 + 40] {   // tag, ciphertext
            let mut g = f.clone();
            g[i] ^= 0x01;
            assert_eq!(read(&g, "kom", "1.7.0", "x").unwrap_err(), Error::PassOrAltered, "byte {i}");
        }
        let mut g = f.clone();
        g.truncate(f.len() - 5);
        assert_eq!(read(&g, "kom", "1.7.0", "x").unwrap_err(), Error::PassOrAltered);
        assert_eq!(read(b"PK\x03\x04garbage", "kom", "1.7.0", "x").unwrap_err(), Error::NotKbak);
    }

    #[test]
    fn forged_header_refused() {
        let f = sample("x");
        let s = String::from_utf8_lossy(&f).into_owned();
        // same length forgeries: the header is the AAD, any change breaks the authentication
        for (a, b) in [("\"host\":\"poste01\"", "\"host\":\"poste02\""), ("\"version\":\"1.7.0\"", "\"version\":\"1.6.0\""),
                       ("2026-12-26T10", "2025-12-26T10")] {
            let i = s.find(a).unwrap();
            let mut g = f.clone();
            g[i..i + b.len()].copy_from_slice(b.as_bytes());
            assert_eq!(read(&g, "kom", "1.7.0", "x").unwrap_err(), Error::PassOrAltered, "{b}");
        }
        // forged sha256 (valid hex): authentication fails too
        let i = s.find("\"sha256\":\"").unwrap() + 10;
        let mut g = f.clone();
        g[i] = if g[i] == b'0' { b'1' } else { b'0' };
        assert_eq!(read(&g, "kom", "1.7.0", "x").unwrap_err(), Error::PassOrAltered);
        // weakened kdf parameters are refused before any decryption
        let i = s.find("\"log_n\":15").unwrap();
        let mut g = f.clone();
        g[i..i + 10].copy_from_slice(b"\"log_n\":10");
        assert!(matches!(read(&g, "kom", "1.7.0", "x").unwrap_err(), Error::BadHeader(_)));
    }

    #[test]
    fn tar_is_standard_ustar() {
        let t = tar_build(&[("manifest.json", b"{}"), ("data/a.json", b"[1]")], 0).unwrap();
        assert_eq!(t.len() % 512, 0);
        assert_eq!(&t[257..263], b"ustar\0");
        assert_eq!(tar_parse(&t).unwrap(), vec![("manifest.json".into(), b"{}".to_vec()), ("data/a.json".into(), b"[1]".to_vec())]);
        // checked with the system tar when present
        if let Ok(o) = std::process::Command::new("tar").arg("-tf").arg("-").stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped()).spawn().and_then(|mut c| {
                use std::io::Write;
                c.stdin.take().unwrap().write_all(&t)?;
                c.wait_with_output()
            }) {
            assert_eq!(String::from_utf8_lossy(&o.stdout), "manifest.json\ndata/a.json\n");
        }
    }

    #[test]
    fn names_and_dates() {
        assert_eq!(file_name("kom", "BUREAU PC_01", "20261226-100000", "1.7.0"), "kom-bureau-pc-01-20261226-100000-v1.7.0.kbak");
        // 2026-12-26 09:00:00 UTC, Paris (+01:00)
        assert_eq!(timestamps(1_798_275_600, 60), ("2026-12-26T10:00:00+01:00".into(), "20261226-100000".into()));
        assert_eq!(timestamps(0, -150), ("1969-12-31T21:30:00-02:30".into(), "19691231-213000".into()));
        assert_eq!(parse_version("v1.10.0"), Some((1, 10, 0)));
        assert!(parse_version("1.7").is_none() && parse_version("1.7.0-rc1").is_none());
    }
}
