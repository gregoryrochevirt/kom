// SPDX-License-Identifier: AGPL-3.0-or-later
//! Platform-independent part of kom (tested with `cargo test --lib` on any OS): the `.kbak` v1 backup format
//! common to the applications (magic `KBAK1\n`, one-line JSON header, AES-256-GCM over tar + zstd, scrypt key,
//! header bytes as AAD) and the kom settings carried inside it.

pub mod kbak;
pub mod settings;
