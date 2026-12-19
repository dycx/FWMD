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
    println!("cargo:rerun-if-changed=FWMD.manifest");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    println!("cargo:rerun-if-changed=licenses");
    let mut r = vec![];
    resource(&mut r, 0, 0, &[]);
    resource(&mut r, 24, 1, include_bytes!("FWMD.manifest"));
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
    let mut icon = vec![];
    for v in [40u32, 32, 64, 0x200001, 0, 4096, 0, 0, 0, 0] {
        icon.extend(v.to_le_bytes())
    }
    for y in (0..32i32).rev() {
        for x in 0..32i32 {
            let cut = (5 - x).max(x - 26).max(0).pow(2) + (5 - y).max(y - 26).max(0).pow(2) > 25;
            let paper = (6..26).contains(&x) && (7..25).contains(&y);
            let fold = (x - 16).abs() < 1;
            let line = (10..=21).contains(&y)
                && y % 4 == 3
                && (9..=22).contains(&x)
                && !((14..19).contains(&x));
            let v = if cut {
                0u32
            } else if paper && !fold && !line {
                0xfff4f8ff
            } else if x > 16 {
                0xff157783
            } else {
                0xff1c5389
            };
            icon.extend(v.to_le_bytes())
        }
    }
    icon.extend([0; 128]);
    resource(&mut r, 3, 1, &icon);
    let mut group = vec![0, 0, 1, 0, 1, 0, 32, 32, 0, 0, 1, 0, 32, 0];
    group.extend((icon.len() as u32).to_le_bytes());
    group.extend(1u16.to_le_bytes());
    resource(&mut r, 14, 1, &group);
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("fwmd.res");
    fs::write(&path, r).unwrap();
    println!("cargo:rustc-link-arg=/MANIFEST:NO");
    println!("cargo:rustc-link-arg={}", path.display());
}
