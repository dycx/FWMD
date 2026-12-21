//! Document attributes select a catalog entry, never a path or URL.
//! Each face has a stable id even if its font mapping leaves the LRU.
pub const BODY: u8 = 0;
pub const CODE: u8 = 1;
pub const CJK: u8 = 2;
pub const SERIF_CN: u8 = 3;
pub const SYMBOL: u8 = 4;
pub const ARIAL: u8 = 5;
pub const TIMES: u8 = 6;
pub const EMOJI: u8 = 41;

const NAMES: &[&str] = &[
    "Segoe UI",
    "Consolas",
    "Microsoft YaHei",
    "SimSun",
    "Segoe UI Symbol",
    "Arial",
    "Times New Roman",
    "Calibri",
    "Cambria",
    "Georgia",
    "Verdana",
    "Tahoma",
    "Trebuchet MS",
    "Bahnschrift",
    "Comic Sans MS",
    "Candara",
    "Corbel",
    "Constantia",
    "Palatino Linotype",
    "Century Gothic",
    "Arial Black",
    "Franklin Gothic Medium",
    "Bookman Old Style",
    "Garamond",
    "Lucida Sans Unicode",
    "Segoe Print",
    "Segoe Script",
    "Courier New",
    "SimHei",
    "KaiTi",
    "FangSong",
    "DengXian",
    "Microsoft JhengHei",
    "Noto Sans SC",
    "Noto Serif SC",
    "Cascadia Code",
    "Cascadia Mono",
    "DejaVu Sans Mono",
    "Lucida Console",
    "Ubuntu Mono",
    "Maple Mono NF CN",
    "Segoe UI Emoji",
];
pub fn named(s: &str) -> Option<u8> {
    let name = s.trim().trim_matches(['\'', '"']).trim();
    let alias = match name {
        "微软雅黑" => "Microsoft YaHei",
        "宋体" => "SimSun",
        "黑体" => "SimHei",
        "楷体" => "KaiTi",
        "仿宋" => "FangSong",
        "等线" => "DengXian",
        "微軟正黑體" => "Microsoft JhengHei",
        _ if name.eq_ignore_ascii_case("monospace") => return Some(CODE),
        _ if name.eq_ignore_ascii_case("sans-serif") || name.eq_ignore_ascii_case("system-ui") => {
            return Some(BODY);
        }
        _ if name.eq_ignore_ascii_case("serif") => return Some(TIMES),
        _ => name,
    };
    NAMES
        .iter()
        .position(|n| n.eq_ignore_ascii_case(alias))
        .map(|i| i as u8)
}
pub fn id(family: u8, style: u8) -> u8 {
    family * 4 + (style & 1) + ((style & 4) >> 1)
}
pub fn native(id: u8) -> u8 {
    (id & 1) | ((id & 2) << 1)
}
#[cfg(windows)]
fn filename(id: u8) -> Option<&'static str> {
    const FILES: &[[&str; 4]] = &[
        [
            "segoeui.ttf",
            "segoeuib.ttf",
            "segoeuii.ttf",
            "segoeuiz.ttf",
        ],
        [
            "consola.ttf",
            "consolab.ttf",
            "consolai.ttf",
            "consolaz.ttf",
        ],
        ["msyh.ttc", "msyhbd.ttc", "", ""],
        ["simsun.ttc", "", "", ""],
        ["seguisym.ttf", "", "", ""],
        ["arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf"],
        ["times.ttf", "timesbd.ttf", "timesi.ttf", "timesbi.ttf"],
        [
            "calibri.ttf",
            "calibrib.ttf",
            "calibrii.ttf",
            "calibriz.ttf",
        ],
        [
            "cambria.ttc",
            "cambriab.ttf",
            "cambriai.ttf",
            "cambriaz.ttf",
        ],
        [
            "georgia.ttf",
            "georgiab.ttf",
            "georgiai.ttf",
            "georgiaz.ttf",
        ],
        [
            "verdana.ttf",
            "verdanab.ttf",
            "verdanai.ttf",
            "verdanaz.ttf",
        ],
        ["tahoma.ttf", "tahomabd.ttf", "", ""],
        ["trebuc.ttf", "trebucbd.ttf", "trebucit.ttf", "trebucbi.ttf"],
        ["bahnschrift.ttf", "", "", ""],
        ["comic.ttf", "comicbd.ttf", "comici.ttf", "comicz.ttf"],
        [
            "candara.ttf",
            "candarab.ttf",
            "candarai.ttf",
            "candaraz.ttf",
        ],
        ["corbel.ttf", "corbelb.ttf", "corbeli.ttf", "corbelz.ttf"],
        [
            "constan.ttf",
            "constanb.ttf",
            "constani.ttf",
            "constanz.ttf",
        ],
        ["pala.ttf", "palab.ttf", "palai.ttf", "palabi.ttf"],
        ["gothic.ttf", "gothicb.ttf", "gothici.ttf", "gothicbi.ttf"],
        ["ariblk.ttf", "", "", ""],
        ["framd.ttf", "", "framdit.ttf", ""],
        ["bookos.ttf", "bookosb.ttf", "bookosi.ttf", "bookosbi.ttf"],
        ["gara.ttf", "garabd.ttf", "garait.ttf", "garabi.ttf"],
        ["l_10646.ttf", "", "", ""],
        ["segoepr.ttf", "segoeprb.ttf", "", ""],
        ["segoesc.ttf", "segoescb.ttf", "", ""],
        ["cour.ttf", "courbd.ttf", "couri.ttf", "courbi.ttf"],
        ["simhei.ttf", "", "", ""],
        ["simkai.ttf", "", "", ""],
        ["simfang.ttf", "", "", ""],
        ["Deng.ttf", "Dengb.ttf", "", ""],
        ["msjh.ttc", "msjhbd.ttc", "", ""],
        ["NotoSansSC-VF.ttf", "", "", ""],
        ["NotoSerifSC-VF.ttf", "", "", ""],
        ["CascadiaCode.ttf", "", "CascadiaCodeItalic.ttf", ""],
        ["CascadiaMono.ttf", "", "CascadiaMonoItalic.ttf", ""],
        [
            "DejaVuSansMono.ttf",
            "DejaVuSansMono-Bold.ttf",
            "DejaVuSansMono-Oblique.ttf",
            "DejaVuSansMono-BoldOblique.ttf",
        ],
        ["lucon.ttf", "", "", ""],
        [
            "UbuntuMono-R.ttf",
            "UbuntuMono-B.ttf",
            "UbuntuMono-RI.ttf",
            "UbuntuMono-BI.ttf",
        ],
        [
            "MapleMono-NF-CN-Regular.ttf",
            "MapleMono-NF-CN-Bold.ttf",
            "MapleMono-NF-CN-Italic.ttf",
            "MapleMono-NF-CN-BoldItalic.ttf",
        ],
        ["seguiemj.ttf", "", "", ""],
    ];
    const _: () = assert!(FILES.len() == NAMES.len());
    let file = FILES.get((id / 4) as usize)?[(id % 4) as usize];
    (!file.is_empty()).then_some(file)
}
pub fn map(id: u8) -> Option<memmap2::Mmap> {
    #[cfg(windows)]
    let path = crate::platform::font_path(0).parent()?.join(filename(id)?);
    #[cfg(target_os = "macos")]
    let path = {
        let family = id / 4;
        if id % 4 == 0 && (1..=4).contains(&family) {
            return crate::platform::font(family as usize + 1);
        }
        let name = match family {
            BODY => "Arial",
            1..=4 => return None,
            _ => NAMES.get(family as usize)?,
        };
        let variant = ["", " Bold", " Italic", " Bold Italic"][(id % 4) as usize];
        std::path::Path::new("/System/Library/Fonts/Supplemental")
            .join(format!("{name}{variant}.ttf"))
    };
    let file = std::fs::File::open(path).ok()?;
    // Only fixed OS font paths, as in platform::font.
    unsafe { memmap2::Mmap::map(&file).ok() }
}
