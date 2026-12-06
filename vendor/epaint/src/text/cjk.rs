use unicode_script::{Script, UnicodeScript as _};

#[derive(Clone, Copy, Debug)]
pub(super) enum CjkLanguage {
    SimplifiedChinese,
    TraditionalChinese,
    Japanese,
    Korean,
}

pub(super) fn paragraph_language(text: &str) -> Option<CjkLanguage> {
    if text.is_ascii() {
        return None;
    }
    let (mut han, mut kana, mut forms) = (false, false, 0);
    for c in text.chars().filter(|c| !c.is_ascii()) {
        match c.script() {
            Script::Hangul => return Some(CjkLanguage::Korean),
            Script::Hiragana | Script::Katakana => kana = true,
            Script::Han if !kana => {
                han = true;
                forms |= exclusive_form(c);
            }
            _ => {}
        }
    }
    if kana {
        Some(CjkLanguage::Japanese)
    } else if forms == TRADITIONAL {
        Some(CjkLanguage::TraditionalChinese)
    } else {
        han.then_some(CjkLanguage::SimplifiedChinese)
    }
}

pub(super) fn is_cjk_character(c: char) -> bool {
    if c.is_ascii() {
        return false;
    }
    let scripts = c.script_extension();
    !scripts.is_common()
        && !scripts.is_inherited()
        && [
            Script::Han,
            Script::Hangul,
            Script::Hiragana,
            Script::Katakana,
            Script::Bopomofo,
        ]
        .into_iter()
        .any(|script| scripts.contains_script(script))
}

const TRADITIONAL: u8 = 2;

// Each little-endian entry contains the codepoint and one bit for the exclusive form.
fn exclusive_form(c: char) -> u8 {
    let entries = include_bytes!("../../unihan/variants.bin")
        .as_chunks::<4>()
        .0;
    entries
        .binary_search_by_key(&(c as u32), |entry| u32::from_le_bytes(*entry) >> 1)
        .map_or(0, |i| 1 << (entries[i][0] & 1))
}
