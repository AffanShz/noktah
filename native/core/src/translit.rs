//! Deteksi skrip dan transliterasi deterministik offline (Hangul Korea -> Revised Romanization
//! serta Hiragana/Katakana Jepang -> Hepburn Romaji) untuk menjaga ukuran biner tetap ringan.

use crate::lrc::LrcLine;
use crate::settings::Lang;

/// Apakah karakter termasuk blok Hangul Korea (Syllables, Jamo, Compatibility Jamo).
pub fn is_hangul(c: char) -> bool {
    matches!(c, '\u{AC00}'..='\u{D7A3}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}')
}

/// Apakah karakter termasuk Hiragana Jepang.
pub fn is_hiragana(c: char) -> bool {
    ('\u{3040}'..='\u{309F}').contains(&c)
}

/// Apakah karakter termasuk Katakana Jepang (tidak termasuk tanda baca `゠`, `・`, `ー`).
pub fn is_katakana(c: char) -> bool {
    matches!(
        c,
        '\u{30A1}'..='\u{30FA}' | '\u{30FD}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}'
    )
}

/// Apakah karakter termasuk Kana Jepang (Hiragana atau Katakana).
pub fn is_kana(c: char) -> bool {
    is_hiragana(c) || is_katakana(c)
}

/// Apakah karakter termasuk ideograf Hanzi/Kanji (CJK Unified Ideographs).
pub fn is_cjk_ideograph(c: char) -> bool {
    matches!(c, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}')
}

pub fn contains_hangul(s: &str) -> bool {
    s.chars().any(is_hangul)
}

pub fn contains_kana(s: &str) -> bool {
    s.chars().any(is_kana)
}

pub fn contains_cjk_ideograph(s: &str) -> bool {
    s.chars().any(is_cjk_ideograph)
}

/// Benar bila string adalah hasil romaji yang bersih (tidak kosong dan bebas CJK/Kana/Hangul).
pub fn is_clean_romaji(s: &str) -> bool {
    let trimmed = s.trim();
    !trimmed.is_empty()
        && !contains_cjk_ideograph(trimmed)
        && !contains_kana(trimmed)
        && !contains_hangul(trimmed)
}

/// Menormalkan diakritik/makron Latin dari romanizer (mis. `ō` -> `o`, `ū` -> `u`)
/// agar font UI tidak menampilkan kotak glif hilang, serta merapikan spasi ganda.
pub fn normalize_romaji(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;

    for ch in s.trim().chars() {
        let mapped = match ch {
            'ā' | 'á' | 'à' | 'ǎ' => 'a',
            'Ā' | 'Á' | 'À' | 'Ǎ' => 'A',
            'ī' | 'í' | 'ì' | 'ǐ' => 'i',
            'Ī' | 'Í' | 'Ì' | 'Ǐ' => 'I',
            'ū' | 'ú' | 'ù' | 'ǔ' | 'ǖ' | 'ǘ' | 'ǚ' | 'ǜ' | 'ü' => 'u',
            'Ū' | 'Ú' | 'Ù' | 'Ǔ' | 'Ǖ' | 'Ǘ' | 'Ǚ' | 'Ǜ' | 'Ü' => 'U',
            'ē' | 'é' | 'è' | 'ě' => 'e',
            'Ē' | 'É' | 'È' | 'Ě' => 'E',
            'ō' | 'ó' | 'ò' | 'ǒ' => 'o',
            'Ō' | 'Ó' | 'Ò' | 'Ǒ' => 'O',
            c if c.is_whitespace() => {
                if !prev_space && !out.is_empty() {
                    out.push(' ');
                    prev_space = true;
                }
                continue;
            }
            c => c,
        };
        out.push(mapped);
        prev_space = false;
    }

    while out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Benar bila teks mengandung aksara Hangul Korea, Kana Jepang, atau ideograf CJK (Kanji/Hanzi).
pub fn needs_transliteration(s: &str) -> bool {
    s.chars()
        .any(|c| is_hangul(c) || is_kana(c) || is_cjk_ideograph(c))
}

/// Tombol cepat `R` / `T` pada halaman Musik hanya muncul bila ada baris beraksara Hangul/Kana.
pub fn lyrics_need_quick_toggles(lines: &[LrcLine]) -> bool {
    lines.iter().any(|l| needs_transliteration(&l.text))
}

/// Menjaga agar `tlyric` NetEase tidak dipakai bila bahasanya tidak sesuai bahasa target
/// (misalnya `tlyric` berbahasa Mandarin saat pengguna menginginkan terjemahan ID/EN).
pub fn looks_like_target_lang(lines: &[&str], target: Lang) -> bool {
    let mut non_ws = 0usize;
    let mut asian_script = 0usize;
    let mut joined = String::from(" ");

    for &line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let tokens: Vec<String> = trimmed
            .split(|c: char| c.is_whitespace() || (c.is_ascii_punctuation() && c != '\''))
            .filter(|w| !w.is_empty())
            .map(|w| w.to_lowercase())
            .collect();
        for w in tokens {
            joined.push_str(&w);
            joined.push(' ');
        }
        for c in trimmed.chars() {
            if c.is_whitespace() || c.is_ascii_punctuation() {
                continue;
            }
            non_ws += 1;
            if is_cjk_ideograph(c) || is_hangul(c) || is_kana(c) {
                asian_script += 1;
            }
        }
    }

    if non_ws == 0 || asian_script * 5 >= non_ws {
        return false;
    }

    const EN_MARKERS: [&str; 8] = [
        " the ", " you ", " i'm ", " with ", " your ", " don't ", " when ", " that ",
    ];
    const ID_MARKERS: [&str; 12] = [
        " yang ", " dan ", " aku ", " kamu ", " ku ", " tidak ", " untuk ", " ini ", " itu ",
        " di ", " ke ", " kau ",
    ];
    let en_hits = EN_MARKERS.iter().filter(|&&m| joined.contains(m)).count();
    let id_hits = ID_MARKERS.iter().filter(|&&m| joined.contains(m)).count();
    if target == Lang::Id && en_hits >= 2 && id_hits == 0 {
        return false;
    }
    if target == Lang::En && id_hits >= 2 && en_hits == 0 {
        return false;
    }

    true
}

const HANGUL_INITIALS: [&str; 19] = [
    "g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t",
    "p", "h",
];

const HANGUL_MEDIALS: [&str; 21] = [
    "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo",
    "we", "wi", "yu", "eu", "ui", "i",
];

const HANGUL_FINALS: [&str; 28] = [
    "", "k", "k", "k", "n", "n", "n", "t", "l", "k", "m", "p", "l", "l", "p", "l", "m", "p",
    "p", "t", "t", "ng", "t", "t", "k", "t", "p", "t",
];

fn hangul_parts(c: char) -> Option<(usize, usize, usize)> {
    let code = c as u32;
    if !(0xAC00..=0xD7A3).contains(&code) {
        return None;
    }
    let idx = (code - 0xAC00) as usize;
    let lead = idx / (21 * 28);
    let medial = (idx % (21 * 28)) / 28;
    let tail = idx % 28;
    Some((lead, medial, tail))
}

fn liaison_coda(tail: usize) -> Option<(&'static str, &'static str)> {
    match tail {
        1 => Some(("", "g")),
        2 => Some(("", "kk")),
        3 => Some(("k", "s")),   // ㄳ
        4 => Some(("", "n")),
        5 => Some(("n", "j")),   // ㄵ
        6 => Some(("n", "")),    // ㄶ
        7 => Some(("", "d")),
        8 => Some(("", "r")),
        9 => Some(("l", "g")),   // ㄺ
        11 => Some(("l", "b")),  // ㄼ
        12 => Some(("l", "s")),  // ㄽ
        13 => Some(("l", "t")),  // ㄾ
        14 => Some(("l", "p")),  // ㄿ
        15 => Some(("l", "")),   // ㅀ
        16 => Some(("", "m")),
        17 => Some(("", "b")),
        18 => Some(("p", "s")),  // ㅄ
        19 => Some(("", "s")),
        20 => Some(("", "ss")),
        22 => Some(("", "j")),
        23 => Some(("", "ch")),
        24 => Some(("", "k")),
        25 => Some(("", "t")),
        26 => Some(("", "p")),
        27 => Some(("", "")),    // ㅎ sebelum vokal luruh
        _ => None,
    }
}

fn compat_jamo_romaji(c: char) -> Option<&'static str> {
    match c {
        'ㄱ' => Some("g"),
        'ㄲ' => Some("kk"),
        'ㄴ' => Some("n"),
        'ㄷ' => Some("d"),
        'ㄸ' => Some("tt"),
        'ㄹ' => Some("r"),
        'ㅁ' => Some("m"),
        'ㅂ' => Some("b"),
        'ㅃ' => Some("pp"),
        'ㅅ' => Some("s"),
        'ㅆ' => Some("ss"),
        'ㅇ' => Some(""),
        'ㅈ' => Some("j"),
        'ㅉ' => Some("jj"),
        'ㅊ' => Some("ch"),
        'ㅋ' => Some("k"),
        'ㅌ' => Some("t"),
        'ㅍ' => Some("p"),
        'ㅎ' => Some("h"),
        'ㅏ' => Some("a"),
        'ㅐ' => Some("ae"),
        'ㅑ' => Some("ya"),
        'ㅒ' => Some("yae"),
        'ㅓ' => Some("eo"),
        'ㅔ' => Some("e"),
        'ㅕ' => Some("yeo"),
        'ㅖ' => Some("ye"),
        'ㅗ' => Some("o"),
        'ㅘ' => Some("wa"),
        'ㅙ' => Some("wae"),
        'ㅚ' => Some("oe"),
        'ㅛ' => Some("yo"),
        'ㅜ' => Some("u"),
        'ㅝ' => Some("wo"),
        'ㅞ' => Some("we"),
        'ㅟ' => Some("wi"),
        'ㅠ' => Some("yu"),
        'ㅡ' => Some("eu"),
        'ㅢ' => Some("ui"),
        'ㅣ' => Some("i"),
        _ => None,
    }
}

fn to_hiragana(c: char) -> char {
    let code = c as u32;
    if (0x30A1..=0x30F6).contains(&code) {
        char::from_u32(code - 0x60).unwrap_or(c)
    } else {
        c
    }
}

fn kana_digraph_romaji(a: char, b: char) -> Option<&'static str> {
    match (a, b) {
        ('き', 'ゃ') => Some("kya"),
        ('き', 'ゅ') => Some("kyu"),
        ('き', 'ょ') => Some("kyo"),
        ('ぎ', 'ゃ') => Some("gya"),
        ('ぎ', 'ゅ') => Some("gyu"),
        ('ぎ', 'ょ') => Some("gyo"),
        ('し', 'ゃ') => Some("sha"),
        ('し', 'ゅ') => Some("shu"),
        ('し', 'ょ') => Some("sho"),
        ('し', 'ぇ') => Some("she"),
        ('じ', 'ゃ') => Some("ja"),
        ('じ', 'ゅ') => Some("ju"),
        ('じ', 'ょ') => Some("jo"),
        ('じ', 'ぇ') => Some("je"),
        ('ち', 'ゃ') => Some("cha"),
        ('ち', 'ゅ') => Some("chu"),
        ('ち', 'ょ') => Some("cho"),
        ('ち', 'ぇ') => Some("che"),
        ('に', 'ゃ') => Some("nya"),
        ('に', 'ゅ') => Some("nyu"),
        ('に', 'ょ') => Some("nyo"),
        ('ひ', 'ゃ') => Some("hya"),
        ('ひ', 'ゅ') => Some("hyu"),
        ('ひ', 'ょ') => Some("hyo"),
        ('び', 'ゃ') => Some("bya"),
        ('び', 'ゅ') => Some("byu"),
        ('び', 'ょ') => Some("byo"),
        ('ぴ', 'ゃ') => Some("pya"),
        ('ぴ', 'ゅ') => Some("pyu"),
        ('ぴ', 'ょ') => Some("pyo"),
        ('み', 'ゃ') => Some("mya"),
        ('み', 'ゅ') => Some("myu"),
        ('み', 'ょ') => Some("myo"),
        ('り', 'ゃ') => Some("rya"),
        ('り', 'ゅ') => Some("ryu"),
        ('り', 'ょ') => Some("ryo"),
        ('ふ', 'ぁ') => Some("fa"),
        ('ふ', 'ぃ') => Some("fi"),
        ('ふ', 'ぇ') => Some("fe"),
        ('ふ', 'ぉ') => Some("fo"),
        ('て', 'ぃ') => Some("ti"),
        ('で', 'ぃ') => Some("di"),
        ('で', 'ゅ') => Some("dyu"),
        ('と', 'ぅ') => Some("tu"),
        ('ど', 'ぅ') => Some("du"),
        ('う', 'ぃ') => Some("wi"),
        ('う', 'ぇ') => Some("we"),
        ('う', 'ぉ') => Some("wo"),
        ('ゔ', 'ぁ') => Some("va"),
        ('ゔ', 'ぃ') => Some("vi"),
        ('ゔ', 'ぇ') => Some("ve"),
        ('ゔ', 'ぉ') => Some("vo"),
        _ => None,
    }
}

fn kana_mono_romaji(h: char) -> Option<&'static str> {
    Some(match h {
        'あ' => "a",
        'い' => "i",
        'う' => "u",
        'え' => "e",
        'お' => "o",
        'ぁ' => "a",
        'ぃ' => "i",
        'ぅ' => "u",
        'ぇ' => "e",
        'ぉ' => "o",
        'か' => "ka",
        'き' => "ki",
        'く' => "ku",
        'け' => "ke",
        'こ' => "ko",
        'が' => "ga",
        'ぎ' => "gi",
        'ぐ' => "gu",
        'げ' => "ge",
        'ご' => "go",
        'さ' => "sa",
        'し' => "shi",
        'す' => "su",
        'せ' => "se",
        'そ' => "so",
        'ざ' => "za",
        'じ' => "ji",
        'ず' => "zu",
        'ぜ' => "ze",
        'ぞ' => "zo",
        'た' => "ta",
        'ち' => "chi",
        'つ' => "tsu",
        'て' => "te",
        'と' => "to",
        'だ' => "da",
        'ぢ' => "ji",
        'づ' => "zu",
        'で' => "de",
        'ど' => "do",
        'な' => "na",
        'に' => "ni",
        'ぬ' => "nu",
        'ね' => "ne",
        'の' => "no",
        'は' => "ha",
        'ひ' => "hi",
        'ふ' => "fu",
        'へ' => "he",
        'ほ' => "ho",
        'ば' => "ba",
        'び' => "bi",
        'ぶ' => "bu",
        'べ' => "be",
        'ぼ' => "bo",
        'ぱ' => "pa",
        'ぴ' => "pi",
        'ぷ' => "pu",
        'ぺ' => "pe",
        'ぽ' => "po",
        'ま' => "ma",
        'み' => "mi",
        'む' => "mu",
        'め' => "me",
        'も' => "mo",
        'や' => "ya",
        'ゆ' => "yu",
        'よ' => "yo",
        'ゃ' => "ya",
        'ゅ' => "yu",
        'ょ' => "yo",
        'ら' => "ra",
        'り' => "ri",
        'る' => "ru",
        'れ' => "re",
        'ろ' => "ro",
        'わ' => "wa",
        'ゐ' => "wi",
        'ゑ' => "we",
        'を' => "o",
        'ゔ' => "vu",
        'ゎ' => "wa",
        _ => return None,
    })
}

fn read_kana_token(chars: &[char], idx: usize) -> (Option<&'static str>, usize) {
    let h0 = to_hiragana(chars[idx]);
    if idx + 1 < chars.len() {
        let h1 = to_hiragana(chars[idx + 1]);
        if let Some(di) = kana_digraph_romaji(h0, h1) {
            return (Some(di), 2);
        }
    }
    (kana_mono_romaji(h0), 1)
}

fn sokuon_prefix(romaji: &str) -> &'static str {
    if romaji.starts_with("ch") {
        return "t";
    }
    match romaji.as_bytes().first().copied() {
        Some(b'k') => "k",
        Some(b'g') => "g",
        Some(b's') => "s",
        Some(b'z') => "z",
        Some(b'j') => "j",
        Some(b't') => "t",
        Some(b'd') => "d",
        Some(b'p') => "p",
        Some(b'b') => "b",
        Some(b'f') => "f",
        Some(b'v') => "v",
        Some(b'h') => "h",
        Some(b'm') => "m",
        Some(b'n') => "n",
        Some(b'r') => "r",
        _ => "",
    }
}

/// Men-transliterasi satu baris lirik menjadi bentuk Latin bila mengandung Hangul atau Kana.
/// Mengembalikan `None` otomatis untuk baris yang seluruhnya sudah beraksara Latin.
pub fn transliterate_line(line: &str) -> Option<String> {
    if !needs_transliteration(line) {
        return None;
    }
    if contains_cjk_ideograph(line) {
        return None;
    }

    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len() * 2);
    let mut i = 0usize;
    let mut carry_onset: Option<&'static str> = None;

    while i < chars.len() {
        let ch = chars[i];

        if let Some((lead, medial, tail)) = hangul_parts(ch) {
            let onset = carry_onset.take().unwrap_or(HANGUL_INITIALS[lead]);
            out.push_str(onset);
            out.push_str(HANGUL_MEDIALS[medial]);

            let next_is_silent_onset = chars
                .get(i + 1)
                .and_then(|&nc| hangul_parts(nc))
                .map(|(nlead, _, _)| nlead == 11)
                .unwrap_or(false);

            if tail != 0 && next_is_silent_onset {
                if let Some((stay, carried)) = liaison_coda(tail) {
                    out.push_str(stay);
                    carry_onset = Some(carried);
                    i += 1;
                    continue;
                }
            }
            out.push_str(HANGUL_FINALS[tail]);
            i += 1;
            continue;
        }

        carry_onset = None;
        let h = to_hiragana(ch);

        if h == 'っ' {
            if i + 1 < chars.len() {
                let (next_romaji, _) = read_kana_token(&chars, i + 1);
                if let Some(nr) = next_romaji {
                    out.push_str(sokuon_prefix(nr));
                }
            }
            i += 1;
            continue;
        }

        if h == 'ん' {
            out.push('n');
            if let Some(&nc) = chars.get(i + 1) {
                let nh = to_hiragana(nc);
                if matches!(nh, 'あ' | 'い' | 'う' | 'え' | 'お' | 'や' | 'ゆ' | 'よ') {
                    out.push('\'');
                }
            }
            i += 1;
            continue;
        }

        if ch == 'ー' {
            if let Some(last_ch) = out.chars().last() {
                if matches!(last_ch, 'a' | 'i' | 'u' | 'e' | 'o') {
                    out.push(last_ch);
                }
            }
            i += 1;
            continue;
        }

        if ch == '・' || ch == '　' {
            if !out.ends_with(' ') {
                out.push(' ');
            }
            i += 1;
            continue;
        }

        if let Some(jamo) = compat_jamo_romaji(ch) {
            out.push_str(jamo);
            i += 1;
            continue;
        }

        if is_kana(ch) {
            let (tok, consumed) = read_kana_token(&chars, i);
            if let Some(r) = tok {
                out.push_str(r);
                i += consumed;
                continue;
            }
            match ch {
                'ヵ' | 'ゕ' => {
                    out.push_str("ka");
                    i += 1;
                    continue;
                }
                'ヶ' | 'ゖ' => {
                    out.push_str("ke");
                    i += 1;
                    continue;
                }
                '゛' | '゜' | 'ゝ' | 'ゞ' | 'ヽ' | 'ヾ' => {
                    i += 1;
                    continue;
                }
                _ => {}
            }
        }

        out.push(ch);
        i += 1;
    }

    let cleaned = out.trim().to_string();
    if cleaned.is_empty() || cleaned == line.trim() || !is_clean_romaji(&cleaned) {
        None
    } else {
        Some(cleaned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lewati_otomatis_teks_latin_dan_indonesia() {
        assert_eq!(transliterate_line("Never gonna give you up"), None);
        assert_eq!(transliterate_line("Di sore hari yang cerah"), None);
        assert!(!needs_transliteration("Indonesian & English 123"));
    }

    #[test]
    fn transliterasi_hangul_revised_romanization_deterministik() {
        assert_eq!(transliterate_line("사랑해").as_deref(), Some("saranghae"));
        assert_eq!(
            transliterate_line("안녕하세요").as_deref(),
            Some("annyeonghaseyo")
        );
        assert_eq!(
            transliterate_line("사다리를 오를 때").as_deref(),
            Some("sadarireul oreul ttae")
        );
        assert_eq!(transliterate_line("음악이 있어").as_deref(), Some("eumagi isseo"));
    }

    #[test]
    fn transliterasi_hiragana_dan_katakana_hepburn_dengan_sokuon_dan_yoon() {
        assert_eq!(
            transliterate_line("きらきら しゃしん").as_deref(),
            Some("kirakira shashin")
        );
        assert_eq!(
            transliterate_line("まっちゃ きって").as_deref(),
            Some("matcha kitte")
        );
        assert_eq!(
            transliterate_line("アイドル コンピューター").as_deref(),
            Some("aidoru konpyuutaa")
        );
        assert_eq!(
            transliterate_line("しんや コーヒー").as_deref(),
            Some("shin'ya koohii")
        );
        assert_eq!(transliterate_line("夜に駆ける"), None);
        assert!(contains_cjk_ideograph("夜に駆ける"));
        assert!(needs_transliteration("夜に駆ける"));
        assert!(needs_transliteration("今晚月色真美"));
        assert!(!contains_kana("周杰伦・晴天"));
    }

    #[test]
    fn validasi_clean_romaji_dan_normalisasi_makron() {
        assert!(is_clean_romaji("Guuzen to natsu no mahou"));
        assert!(!is_clean_romaji(""));
        assert!(!is_clean_romaji("   "));
        assert!(!is_clean_romaji("頭onaderare君ga笑imasu"));
        assert!(!is_clean_romaji("きらきら"));
        assert!(!is_clean_romaji("사랑해"));

        assert_eq!(
            normalize_romaji("  Gūzen   to natsu no mahō  "),
            "Guzen to natsu no maho"
        );
        assert_eq!(normalize_romaji("Ōsaka ǖ"), "Osaka u");
    }

    #[test]
    fn deteksi_quick_toggle_hanya_aktif_bila_hangul_atau_kana() {
        let english = vec![LrcLine::new(1.0, "Hello world"), LrcLine::new(3.0, "Stay with me")];
        assert!(!lyrics_need_quick_toggles(&english));

        let korean = vec![LrcLine::new(1.0, "intro"), LrcLine::new(2.0, "사랑해")];
        assert!(lyrics_need_quick_toggles(&korean));

        let japanese = vec![LrcLine::new(1.0, "夜に駆ける")];
        assert!(lyrics_need_quick_toggles(&japanese));
    }

    #[test]
    fn guard_bahasa_target_menolak_mandarin_dan_memilah_inggris_vs_indonesia() {
        assert!(!looks_like_target_lang(
            &["今晚月色真美", "我想和你在一起"],
            Lang::Id
        ));
        assert!(!looks_like_target_lang(
            &["今晚月色真美", "我想和你在一起"],
            Lang::En
        ));
        assert!(!looks_like_target_lang(
            &["I don't know when you left the room"],
            Lang::Id
        ));
        assert!(looks_like_target_lang(
            &["I don't know when you left the room"],
            Lang::En
        ));
        assert!(looks_like_target_lang(
            &["Aku dan kamu tidak akan pergi dari sini"],
            Lang::Id
        ));
    }
}
