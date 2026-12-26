//! Language codes. Files write the same language in many ways: "en", "eng", "en-US", "ger", "deu".

use isolang::Language;

/// Old bibliographic codes and close variants, next to the code used here.
const VARIANTS: &[(&str, &str)] = &[
    ("alb", "sqi"),
    ("arm", "hye"),
    ("baq", "eus"),
    ("bur", "mya"),
    ("chi", "zho"),
    ("cmn", "zho"),
    ("cze", "ces"),
    ("dut", "nld"),
    ("fre", "fra"),
    ("geo", "kat"),
    ("ger", "deu"),
    ("gre", "ell"),
    ("ice", "isl"),
    ("mac", "mkd"),
    ("mao", "mri"),
    ("may", "msa"),
    ("nob", "nor"),
    ("per", "fas"),
    ("rum", "ron"),
    ("slo", "slk"),
    ("tib", "bod"),
    ("wel", "cym"),
];

/// One three-letter form for every way of writing a language. None when the tag says nothing.
pub fn canonical(tag: &str) -> Option<String> {
    let main = tag.trim().split(['-', '_']).next()?.to_ascii_lowercase();
    let code = match main.len() {
        2 => Language::from_639_1(&main)?.to_639_3(),
        3 => &main,
        _ => return None,
    };
    if ["und", "mul", "mis", "zxx"].contains(&code) {
        return None;
    }
    let variant = VARIANTS.iter().find(|(from, _)| *from == code);
    Some(variant.map_or(code, |(_, to)| to).to_owned())
}

/// The two-letter form, as the subtitle services want it. None for a language without one.
pub fn two_letters(code: &str) -> Option<&'static str> {
    Language::from_639_3(&canonical(code)?)?.to_639_1()
}

/// Reads one word of a file name as a language: a code, or an English name such as "Spanish".
/// Only languages common enough to have a two-letter code count, so that ordinary words do not match.
pub fn from_word(word: &str) -> Option<String> {
    if word.len() <= 3 {
        let code = canonical(word)?;
        let common = Language::from_639_3(&code).is_some_and(|l| l.to_639_1().is_some());
        return (common || ["fil", "yue"].contains(&code.as_str())).then_some(code);
    }
    if !word.is_ascii() {
        return None;
    }
    let name = word[..1].to_ascii_uppercase() + &word[1..].to_ascii_lowercase();
    let language = Language::from_name(&name)?;
    language.to_639_1()?;
    canonical(language.to_639_3())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_of_writing_a_language_is_one() {
        for (tags, code) in [
            (&["en", "eng", "en-US", "EN", "en_GB"][..], "eng"),
            (&["de", "ger", "deu"], "deu"),
            (&["fr", "fre", "fra", "fr-CA"], "fra"),
            (&["zh", "chi", "zho", "zh-Hant", "cmn"], "zho"),
            (&["no", "nor", "nb", "nob"], "nor"),
            (&["es-419", "spa"], "spa"),
            (&["yue"], "yue"),
        ] {
            for tag in tags {
                assert_eq!(canonical(tag).as_deref(), Some(code), "{tag}");
            }
        }
        for tag in ["", "und", "mul", "x", "zz"] {
            assert_eq!(canonical(tag), None, "{tag}");
        }
    }

    #[test]
    fn words_in_a_file_name() {
        assert_eq!(from_word("English").as_deref(), Some("eng"));
        assert_eq!(from_word("spanish").as_deref(), Some("spa"));
        assert_eq!(from_word("ger").as_deref(), Some("deu"));
        for word in ["forced", "sdh", "YTS", "é", "", "WEB", "2", "Extended"] {
            assert_eq!(from_word(word), None, "{word}");
        }
    }
}
