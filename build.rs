use std::{env, fs, path::PathBuf};
// Minimal Win32 .res writer. The build host does not need rc.exe.
fn resource(buf: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    buf.extend((data.len() as u32).to_le_bytes());
    buf.extend(32u32.to_le_bytes());
    for v in [0xffff, kind, 0xffff, id, 0, 0, 0, 0, 0, 0, 0, 0] {
        buf.extend(v.to_le_bytes())
    }
    buf.extend(data);
    while buf.len() % 4 != 0 {
        buf.push(0)
    }
}
fn main() {
    println!("cargo:rerun-if-changed=MoRead.manifest");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    println!("cargo:rerun-if-changed=licenses");
    let mut r = vec![];
    resource(&mut r, 0, 0, &[]);
    resource(&mut r, 24, 1, include_bytes!("MoRead.manifest"));
    let notices = concat!(
        include_str!("vendor/mermaid/LICENSE"),
        "\n",
        include_str!("licenses/LaTeX-Rust.txt"),
        "\n",
        include_str!("licenses/LaTeX-MIT.txt"),
        "\n",
        include_str!("licenses/STIX-OFL.txt"),
        "\n",
        include_str!("licenses/Windows-dependencies.txt")
    );
    resource(&mut r, 10, 100, notices.as_bytes());
    println!("cargo:rerun-if-changed=assets/MoRead.ico");
    // RT_GROUP_ICON uses resource ordinals instead of ICO file offsets.
    let ico = include_bytes!("assets/MoRead.ico");
    let mut group = ico[..6].to_vec();
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    for id in 1..=count {
        let start = 6 + (id as usize - 1) * 16;
        let entry = &ico[start..start + 16];
        let len = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..].try_into().unwrap()) as usize;
        resource(&mut r, 3, id, &ico[offset..offset + len]);
        group.extend(&entry[..12]);
        group.extend(id.to_le_bytes());
    }
    resource(&mut r, 14, 1, &group);
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("moread.res");
    fs::write(&path, r).unwrap();
    println!("cargo:rustc-link-arg=/MANIFEST:NO");
    println!("cargo:rustc-link-arg={}", path.display());
}
