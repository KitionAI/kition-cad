//! The fonts of a drawing's text (Kition platform E9b, E9c): which fonts of the computer its text
//! styles name, for the host to lend, and which of the kit's own the page has to read. A drawing
//! keeps no size of its text, so no command waits for a font: text drawn while a font is on its way
//! is laid out again once it came ([`kition_cad_fonts::package::epoch`]).

use std::collections::BTreeSet;

use kition_cad_doc::{Drawing, EntityKind};
use kition_cad_fonts::{TextFont, mtext_fonts, names, package, ttf};
use kition_kit::fonts::{FontFamilyEntry, FontFile, FontUse};

use crate::CadDocument;

/// The MTEXT contents of an entity: they may switch to a font their style does not name.
fn contents(kind: &EntityKind) -> Vec<&str> {
    match kind {
        EntityKind::MText(text) => vec![&text.contents],
        EntityKind::MLeader(leader) => leader.text.iter().map(|text| text.contents.as_str()).collect(),
        EntityKind::Table(table) => table.cells.iter().flatten().map(|cell| cell.text.as_str()).collect(),
        EntityKind::Dimension(dimension) => vec![&dimension.text],
        _ => Vec::new(),
    }
}

/// The names of the fonts a drawing's text is set in, as the drawing stores them: its text styles',
/// those its MTEXT switches to, and the person's own for text whose font is missing.
fn names_in(d: &Drawing) -> BTreeSet<String> {
    let mut found: BTreeSet<String> = d.text_styles.iter().map(|style| style.font.clone()).collect();
    found.extend(crate::check::every_entity(d).flat_map(|entity| contents(&entity.kind)).flat_map(mtext_fonts));
    found.insert(ttf::font_alt());
    found.extend(ttf::fallback_fonts().split(", ").map(str::to_owned));
    found
}

pub(crate) fn add_fonts(files: Vec<FontFile>) -> usize {
    package::lend(files.into_iter().map(|file| (file.bytes, file.indices)).collect())
}

pub(crate) fn set_font_families(families: &[FontFamilyEntry]) {
    package::set_lendable(families.iter().map(|family| (family.font_family.clone(), family.local_names.clone())).collect());
}

impl CadDocument {
    /// The fonts to ask the host for, by family.
    pub(crate) fn fonts_named(&self) -> Vec<FontUse> {
        let Ok(d) = self.session.doc() else { return Vec::new() };
        let fonts = names_in(d).into_iter().flat_map(|name| names::named(&name));
        let uses: BTreeSet<FontUse> =
            fonts.map(|font| FontUse { font_family: font.family, weight: Some(font.weight), italic: Some(font.italic) }).collect();
        uses.into_iter().collect()
    }

    /// The files of the package the drawing's text needs and the engine has not got. All its words
    /// are looked through once it is open, before it is first drawn; from then on what it draws says
    /// what it needs.
    pub(crate) fn package_fonts_needed(&self) -> Vec<String> {
        if !self.fonts_looked.replace(true)
            && let Ok(d) = self.session.doc()
        {
            let words = crate::document_text::document_text(d, usize::MAX).text;
            let characters: BTreeSet<char> = words.chars().filter(|c| !c.is_control()).collect();
            let fonts = d.text_styles.iter().map(|style| TextFont::resolve(&style.font));
            fonts.for_each(|font| package::want_for(&font, characters.iter().copied()));
        }
        package::wanted()
    }
}
