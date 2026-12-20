// SPDX-License-Identifier: AGPL-3.0-or-later
// Embeds the Windows version resource (src/kom.rc.in, version = Cargo package version = VERSION file).
fn main() {
    println!("cargo:rerun-if-changed=src/kom.rc.in");
    println!("cargo:rerun-if-env-changed=KOM_UPDATE_REPO");
    let v = std::env::var("CARGO_PKG_VERSION").unwrap();
    let rc_v = format!("{},0", v.replace('.', ","));
    let rc = std::fs::read_to_string("src/kom.rc.in").unwrap().replace("@VERSION_RC@", &rc_v).replace("@VERSION@", &v);
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("kom.rc");
    std::fs::write(&out, rc).unwrap();
    embed_resource::compile(&out, embed_resource::NONE).manifest_required().unwrap();   // fail if no resource compiler (RC = llvm-rc)
}
