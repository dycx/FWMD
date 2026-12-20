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
// Windows Explorer reads VERSIONINFO independently of the manifest.
// String lengths count UTF-16 units. Binary lengths count bytes.
fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}
fn version_node(key: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut buf = vec![0, 0];
    let len = if text { value.len() / 2 } else { value.len() };
    buf.extend(u16::try_from(len).unwrap().to_le_bytes());
    buf.extend(u16::from(text).to_le_bytes());
    buf.extend(wide(key));
    for part in std::iter::once(value).chain(children.iter().map(Vec::as_slice)) {
        while buf.len() % 4 != 0 {
            buf.push(0);
        }
        buf.extend(part);
    }
    let size = u16::try_from(buf.len()).unwrap();
    buf[..2].copy_from_slice(&size.to_le_bytes());
    buf
}
fn version_info() -> Vec<u8> {
    let version = env!("CARGO_PKG_VERSION");
    let hi = (env!("CARGO_PKG_VERSION_MAJOR").parse::<u32>().unwrap() << 16)
        | env!("CARGO_PKG_VERSION_MINOR").parse::<u32>().unwrap();
    let lo = env!("CARGO_PKG_VERSION_PATCH").parse::<u32>().unwrap() << 16;
    let fixed: Vec<_> = [
        0xfeef04bd, 0x10000, hi, lo, hi, lo, 0x3f, 0, 0x40004, 1, 0, 0, 0,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    let strings: Vec<_> = [
        ("ProductName", "墨阅 · MoRead"),
        ("FileDescription", "MoRead Offline Markdown Reader"),
        ("FileVersion", version),
        ("ProductVersion", version),
        ("InternalName", "MoRead"),
        ("OriginalFilename", "MoRead.exe"),
    ]
    .into_iter()
    .map(|(k, v)| version_node(k, true, &wide(v), &[]))
    .collect();
    let table = version_node("040904B0", true, &[], &strings);
    let lang = version_node("Translation", false, &[9, 4, 0xb0, 4], &[]);
    version_node(
        "VS_VERSION_INFO",
        false,
        &fixed,
        &[
            version_node("StringFileInfo", true, &[], &[table]),
            version_node("VarFileInfo", true, &[], &[lang]),
        ],
    )
}

fn main() {
    println!("cargo:rerun-if-changed=MoRead.manifest");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    println!("cargo:rerun-if-changed=licenses");
    let mut r = vec![];
    resource(&mut r, 0, 0, &[]);
    assert!(
        include_str!("MoRead.manifest")
            .contains(&format!("version=\"{}.0\"", env!("CARGO_PKG_VERSION")))
    );
    resource(&mut r, 24, 1, include_bytes!("MoRead.manifest"));
    resource(&mut r, 16, 1, &version_info());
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
