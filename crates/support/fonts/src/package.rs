//! The fonts Kition CAD draws with besides its stroke font: its own, and those of the computer its
//! host lends. The engine looks for none itself where a host lends them (engine contract E9b).
//!
//! Its own (Kition platform E9c) are Inter, Droid Sans Fallback for Chinese and Japanese, and Nanum
//! Gothic for Korean, for the characters a text's font lacks. They are files the kit brings, 6.7 MB
//! together: the engine knows which characters each has before it has any of them, picks a face as
//! if it had them all, and asks for the file of the one a text needs ([`wanted`]). Until that came a
//! character takes the room it will have ([`room_to_come`]) and is drawn as a box; no font of the
//! computer stands in for it.
//!
//! A lent font draws only the text whose style names it.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use kition_fontbook::kition_fonts::{DROID_SANS_FALLBACK_FULL, INTER_VARIABLE, NANUM_GOTHIC_REGULAR};
use kition_fontbook::{Family, Fontbook, PackagedFont};

use crate::names::Named;
use crate::ttf::Face;

/// In fallback order: Droid Sans Fallback has no Latin letters, and Nanum Gothic draws what it lacks.
static PACKAGE: [&PackagedFont; 3] = [&INTER_VARIABLE, &DROID_SANS_FALLBACK_FULL, &NANUM_GOTHIC_REGULAR];
/// The cap height of each, in ems: text is set by it.
const CAP_HEIGHTS: [f64; 3] = [1490.0 / 2048.0, 183.0 / 256.0, 743.0 / 1000.0];

/// The faces, and what was found among them.
struct Fonts {
    /// Every font of the process: a face handed out stays valid, so a book is never dropped.
    book: Option<&'static Fontbook>,
    /// Character → the face that draws it where a text's own font does not.
    by_char: BTreeMap<char, Option<Face>>,
}

static FONTS: Mutex<Fonts> = Mutex::new(Fonts { book: None, by_char: BTreeMap::new() });
/// Moves on when a font comes: what was laid out before is laid out again.
static EPOCH: AtomicU64 = AtomicU64::new(0);

const MAX_CACHED_CHARS: usize = 50_000;

/// A book; with the kit's fonts, whose files are still to come, when `from_package`.
fn new_book(from_package: bool) -> &'static Fontbook {
    let book: &'static Fontbook = Box::leak(Box::default());
    if from_package {
        book.package(&PACKAGE);
    }
    book
}

fn fonts() -> MutexGuard<'static, Fonts> {
    FONTS.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Fonts {
    fn book(&mut self) -> &'static Fontbook {
        self.book.get_or_insert_with(|| new_book(cfg!(target_arch = "wasm32")))
    }
}

fn face_of(face: &kition_fontbook::Face) -> Face {
    Face { bytes: std::sync::Arc::new(face.data()), index: face.index() }
}

/// Fonts came: what was looked up is looked up again.
fn came(added: usize) -> usize {
    fonts().by_char.clear();
    crate::ttf::forget_names();
    EPOCH.fetch_add(1, Ordering::SeqCst);
    added
}

/// A number that moves on when a font comes: a drawing laid out under another one is laid out again.
pub fn epoch() -> u64 {
    EPOCH.load(Ordering::SeqCst)
}

/// Adds the faces of font files the host lent, all at once; the faces to add by index, every one
/// when it lists none. Answers how many faces were added.
pub fn lend(files: Vec<(Vec<u8>, Vec<u32>)>) -> usize {
    let book = fonts().book();
    came(book.lend(files))
}

/// The families the host can lend. A host that lends any is the only one to look for fonts: the
/// engine reads none of the computer's from here on.
pub fn set_lendable(families: Vec<(String, Option<String>)>) {
    let lends = !families.is_empty();
    fonts().book().set_lendable(families.into_iter().map(|(name, local_name)| Family { name, local_name }).collect());
    if lends {
        crate::ttf::leave_the_computers_fonts();
        came(0);
    }
}

/// The kit's files that text needs and that have not come, by name.
pub fn wanted() -> Vec<String> {
    fonts().book().wanted().into_iter().map(str::to_owned).collect()
}

/// Adds a file of the kit's; `bytes` is empty when it could not be read, and the engine does
/// without it then. Answers how many faces were added.
pub fn add(file: &str, bytes: Vec<u8>) -> usize {
    let book = fonts().book();
    came(book.unpack(file, bytes))
}

/// Asks for the kit's files that `text` set in `font` is drawn with and that have not come.
pub fn want_for(font: &crate::TextFont, text: impl IntoIterator<Item = char>) {
    for c in text {
        if !font.has(c) {
            let _ = crate::ttf::fallback_for(c);
        }
    }
}

/// The lent face, or the kit's own, that `name` means.
pub(crate) fn named(name: &Named) -> Option<Face> {
    let found = fonts().book().find(&name.family, name.weight, name.italic)?;
    Some(face_of(found.face))
}

/// The first of the kit's own fonts that has `c`; `None` too while its file is still to come.
pub(crate) fn shipped_for(c: char) -> Option<Face> {
    let mut fonts = fonts();
    if let Some(known) = fonts.by_char.get(&c) {
        return known.clone();
    }
    let face = fonts.book().shipped_for(c).map(face_of);
    if fonts.by_char.len() >= MAX_CACHED_CHARS {
        fonts.by_char.clear();
    }
    fonts.by_char.insert(c, face.clone());
    face
}

/// Whether `name` means a font of the kit's whose file is still to come and was asked for.
pub(crate) fn is_name_to_come(name: &Named) -> bool {
    let wanted = fonts().book().wanted();
    PACKAGE.iter().any(|font| wanted.contains(&font.file) && font.is_named(&name.family))
}

/// The room `c` takes, in text heights, in the font of the kit's that draws it, while its file is
/// still to come and was asked for ([`shipped_for`]); `None` for a character no such font draws.
pub(crate) fn room_to_come(c: char) -> Option<f64> {
    let wanted = fonts().book().wanted();
    let (font, cap) = PACKAGE.iter().zip(CAP_HEIGHTS).find(|(font, _)| wanted.contains(&font.file) && font.covers(c))?;
    Some(f64::from(font.room_for(u32::from(c))) / 1000.0 / cap)
}

/// Has this process draw with the kit's fonts, their files still to come: what a page does from the
/// start, and `kition-cad` before it serves. Without it a process has none but those lent and the
/// computer's.
pub fn fonts_from_package() {
    fonts().book = Some(new_book(true));
    came(0);
}

/// [`fonts_from_package`] with no fonts of the computer to look for, as in a page: for the tests.
#[doc(hidden)]
pub fn as_in_a_page() {
    crate::ttf::leave_the_computers_fonts();
    fonts_from_package();
}
