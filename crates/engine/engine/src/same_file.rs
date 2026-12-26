//! Whether two paths may name one file, told by the names alone: the file system is the host's.

/// Whether `a` and `b` may name the same file. Upper and lower case, `.`, `..`, the kind and number
/// of separators and an accent written apart from its letter are no difference, nor is the beginning
/// of a path the other lacks (a host opens a drawing under its bare name). Where the names cannot
/// tell, the file is the same one.
pub(crate) fn same_file(a: &str, b: &str) -> bool {
    let (a, b) = (parts(a), parts(b));
    let loose = a.iter().chain(&b).any(|part| part.chars().any(joins));
    let ends_alike = a.iter().rev().zip(b.iter().rev()).all(|(a, b)| form(a, loose) == form(b, loose));
    a == b || (!a.is_empty() && !b.is_empty() && ends_alike)
}

/// The names of a path, without those that lead nowhere.
fn parts(path: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts
}

/// A character some file systems keep apart from the letter it belongs to: an accent, a mark of
/// kana, a vowel or a final of Hangul.
fn joins(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{3099}' | '\u{309a}' | '\u{1160}'..='\u{11ff}')
}

/// A name as it is compared, in one case. With `loose` (one of the names has accents apart) every
/// letter outside ASCII or with an accent is the same one: which accent it is does not count.
fn form(part: &str, loose: bool) -> String {
    let upper = part.to_uppercase();
    if !loose {
        return upper;
    }
    let mut out = String::with_capacity(upper.len());
    for c in upper.chars() {
        if joins(c) {
            out.pop();
        }
        out.push(if c.is_ascii() { c } else { '?' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::same_file;

    #[test]
    fn other_spellings_of_a_name_are_the_same_file() {
        for (a, b) in [
            ("Site.dxf", "Site.dxf"),
            ("Site.dxf", "site.DXF"),
            ("Site.dxf", "./Site.dxf"),
            ("plans/Site.dxf", "plans//Site.dxf"),
            ("plans/Site.dxf", "plans\\Site.dxf"),
            ("plans/Site.dxf", "/plans/./old/../Site.dxf/"),
            // The host opened it under its bare name.
            ("Site.dxf", "/Users/ada/plans/Site.dxf"),
            // One letter, and the letter with its accent apart.
            ("Caf\u{e9}.dxf", "Cafe\u{301}.dxf"),
            ("\u{304c}.dxf", "\u{304b}\u{3099}.dxf"),
            ("\u{d55c}.dxf", "\u{1112}\u{1161}\u{11ab}.dxf"),
            ("\u{41f}\u{43b}\u{430}\u{43d}.dxf", "\u{41f}\u{41b}\u{410}\u{41d}.dxf"),
        ] {
            assert!(same_file(a, b) && same_file(b, a), "{a} is {b}");
        }
    }

    #[test]
    fn another_name_is_another_file() {
        for (a, b) in [
            ("Site.dxf", "Site 2.dxf"),
            ("Site.dxf", "Site.kcad"),
            ("plans/Site.dxf", "archive/Site.dxf"),
            ("Caf\u{e9}.dxf", "Cafe.dxf"),
            ("Cafe\u{301}.dxf", "Cafe\u{301} 2.dxf"),
            ("\u{5e73}\u{9762}.dxf", "\u{7acb}\u{9762}.dxf"),
            ("", "Site.dxf"),
        ] {
            assert!(!same_file(a, b) && !same_file(b, a), "{a} is not {b}");
        }
    }
}
