//! What font a drawing means by the name a text style stores: a font file of Windows, where most
//! drawings were made (`simsun.ttc`, `C:\Windows\Fonts\arialbd.ttf`), a family (`Arial`), or a
//! family with its style (`Arial Bold`). A host lends fonts by their family, not by their file.

/// A family and the style of it that is meant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub family: String,
    /// 400 regular, 700 bold.
    pub weight: u16,
    pub italic: bool,
}

const REGULAR: u16 = 400;
const BOLD: u16 = 700;

/// Font files of Windows and of Office by their name without the extension, with their family,
/// weight and slant. A file whose name is its family's (`tahoma`) needs no entry.
const FILES: &[(&str, &str, u16, bool)] = &[
    ("arialbd", "Arial", BOLD, false),
    ("ariali", "Arial", REGULAR, true),
    ("arialbi", "Arial", BOLD, true),
    ("arialn", "Arial Narrow", REGULAR, false),
    ("arialnb", "Arial Narrow", BOLD, false),
    ("arialni", "Arial Narrow", REGULAR, true),
    ("arialnbi", "Arial Narrow", BOLD, true),
    ("ariblk", "Arial Black", REGULAR, false),
    ("arialuni", "Arial Unicode MS", REGULAR, false),
    ("times", "Times New Roman", REGULAR, false),
    ("timesbd", "Times New Roman", BOLD, false),
    ("timesi", "Times New Roman", REGULAR, true),
    ("timesbi", "Times New Roman", BOLD, true),
    ("cour", "Courier New", REGULAR, false),
    ("courbd", "Courier New", BOLD, false),
    ("couri", "Courier New", REGULAR, true),
    ("courbi", "Courier New", BOLD, true),
    ("calibrib", "Calibri", BOLD, false),
    ("calibrii", "Calibri", REGULAR, true),
    ("calibriz", "Calibri", BOLD, true),
    ("cambriab", "Cambria", BOLD, false),
    ("cambriai", "Cambria", REGULAR, true),
    ("cambriaz", "Cambria", BOLD, true),
    ("consola", "Consolas", REGULAR, false),
    ("consolab", "Consolas", BOLD, false),
    ("consolai", "Consolas", REGULAR, true),
    ("consolaz", "Consolas", BOLD, true),
    ("tahomabd", "Tahoma", BOLD, false),
    ("verdanab", "Verdana", BOLD, false),
    ("verdanai", "Verdana", REGULAR, true),
    ("verdanaz", "Verdana", BOLD, true),
    ("georgiab", "Georgia", BOLD, false),
    ("georgiai", "Georgia", REGULAR, true),
    ("georgiaz", "Georgia", BOLD, true),
    ("trebuc", "Trebuchet MS", REGULAR, false),
    ("trebucbd", "Trebuchet MS", BOLD, false),
    ("trebucit", "Trebuchet MS", REGULAR, true),
    ("trebucbi", "Trebuchet MS", BOLD, true),
    ("segoeui", "Segoe UI", REGULAR, false),
    ("segoeuib", "Segoe UI", BOLD, false),
    ("segoeuii", "Segoe UI", REGULAR, true),
    ("segoeuiz", "Segoe UI", BOLD, true),
    ("gothic", "Century Gothic", REGULAR, false),
    ("gothicb", "Century Gothic", BOLD, false),
    ("simsunb", "SimSun-ExtB", REGULAR, false),
    ("simkai", "KaiTi", REGULAR, false),
    ("simfang", "FangSong", REGULAR, false),
    ("simli", "LiSu", REGULAR, false),
    ("simyou", "YouYuan", REGULAR, false),
    ("msyh", "Microsoft YaHei", REGULAR, false),
    ("msyhbd", "Microsoft YaHei", BOLD, false),
    ("msyhl", "Microsoft YaHei Light", REGULAR, false),
    ("deng", "DengXian", REGULAR, false),
    ("dengb", "DengXian", BOLD, false),
    ("stfangso", "STFangsong", REGULAR, false),
    ("stzhongs", "STZhongsong", REGULAR, false),
    ("msjh", "Microsoft JhengHei", REGULAR, false),
    ("msjhbd", "Microsoft JhengHei", BOLD, false),
    ("kaiu", "DFKai-SB", REGULAR, false),
    ("msgothic", "MS Gothic", REGULAR, false),
    ("msmincho", "MS Mincho", REGULAR, false),
    ("meiryob", "Meiryo", BOLD, false),
    ("yugothm", "Yu Gothic", REGULAR, false),
    ("yugothb", "Yu Gothic", BOLD, false),
    ("malgun", "Malgun Gothic", REGULAR, false),
    ("malgunbd", "Malgun Gothic", BOLD, false),
];

/// The style words a name may end in, the longest first.
const STYLES: &[(&str, u16, bool)] =
    &[(" bold italic", BOLD, true), (" bold", BOLD, false), (" italic", REGULAR, true), (" regular", REGULAR, false)];

/// `name` without `end`, whatever its case.
fn without_end<'a>(name: &'a str, end: &str) -> Option<&'a str> {
    let at = name.len().checked_sub(end.len())?;
    let (start, rest) = (name.get(..at)?, name.get(at..)?);
    (rest.eq_ignore_ascii_case(end) && !start.trim().is_empty()).then_some(start)
}

/// The fonts `name` may mean, the likeliest first; none for a stroke font's (`txt.shx`, an empty
/// one).
pub fn named(name: &str) -> Vec<Named> {
    let name = name.trim().rsplit(['\\', '/']).next().unwrap_or_default();
    // `@SimSun` is SimSun for text that runs downwards.
    let name = name.strip_prefix('@').unwrap_or(name).trim();
    let file = [".ttf", ".ttc", ".otf", ".otc"].iter().find_map(|end| without_end(name, end));
    let name = file.unwrap_or(name);
    if crate::ttf::is_stroke_name(&name.to_ascii_lowercase()) {
        return Vec::new();
    }
    if let Some((_, family, weight, italic)) = FILES.iter().find(|(file, ..)| file.eq_ignore_ascii_case(name)) {
        return vec![Named { family: (*family).to_owned(), weight: *weight, italic: *italic }];
    }
    let mut found = vec![Named { family: name.to_owned(), weight: REGULAR, italic: false }];
    found.extend(STYLES.iter().find_map(|(end, weight, italic)| {
        let family = without_end(name, end)?.trim().to_owned();
        Some(Named { family, weight: *weight, italic: *italic })
    }));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(name: &str) -> (String, u16, bool) {
        let found = named(name);
        assert_eq!(found.len(), 1, "{name}: {found:?}");
        let font = found.into_iter().next().unwrap();
        (font.family, font.weight, font.italic)
    }

    #[test]
    fn a_font_file_of_windows_names_its_family_and_style() {
        assert_eq!(one("simkai.ttf"), ("KaiTi".into(), 400, false));
        assert_eq!(one("MSYHBD.TTC"), ("Microsoft YaHei".into(), 700, false));
        assert_eq!(one(r"C:\Windows\Fonts\arialbi.ttf"), ("Arial".into(), 700, true));
        assert_eq!(one("simsun.ttc"), ("simsun".into(), 400, false), "a host finds a family in any case");
        assert_eq!(one("@SimSun"), ("SimSun".into(), 400, false));
    }

    #[test]
    fn a_family_may_come_with_its_style() {
        let found = named("Arial Bold Italic");
        assert_eq!(found[0], Named { family: "Arial Bold Italic".into(), weight: 400, italic: false });
        assert_eq!(found[1], Named { family: "Arial".into(), weight: 700, italic: true });
        assert_eq!(named("\u{5b8b}\u{4f53}").len(), 1);
        assert_eq!(named(" Bold").len(), 1, "a style alone is a family's name");
    }

    #[test]
    fn a_stroke_font_names_no_family() {
        for name in ["", "txt.shx", "gbcbig.shx", "txt", "Romans", "Kition CAD Stroke"] {
            assert_eq!(named(name), [], "{name}");
        }
    }
}
