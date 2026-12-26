//! What a channel's name says beside its name: the country in front ("UK: …", "|FR| …"), the picture behind
//! ("… FHD", "… 4K"), and whether it is a name at all or a row of signs a service puts between its channels.

/// ISO 3166's two-letter codes, sorted. The page turns them into names, in the person's own language.
const COUNTRIES: &str = "AD AE AF AG AI AL AM AO AR AT AU AW AZ BA BB BD BE BF BG BH BI BJ BM BN BO BR BS BT BW BY BZ CA \
    CD CF CG CH CI CL CM CN CO CR CU CV CW CY CZ DE DJ DK DM DO DZ EC EE EG ER ES ET FI FJ FO FR GA GB GD GE GF GH GI \
    GL GM GN GP GQ GR GT GU GW GY HK HN HR HT HU ID IE IL IN IQ IR IS IT JM JO JP KE KG KH KM KN KP KR KW KY KZ LA LB \
    LC LI LK LR LS LT LU LV LY MA MC MD ME MG MK ML MM MN MO MQ MR MT MU MV MW MX MY MZ NA NC NE NG NI NL NO NP NZ OM \
    PA PE PF PG PH PK PL PM PR PS PT PY QA RE RO RS RU RW SA SB SC SD SE SG SI SK SL SM SN SO SR SS ST SV SY SZ TD TG \
    TH TJ TL TM TN TO TR TT TW TZ UA UG US UY UZ VA VC VE VG VI VN VU WS XK YE YT ZA ZM ZW";

/// What services write instead of a country's code.
const ALSO: &[(&str, &str)] = &[
    ("UK", "GB"),
    ("USA", "US"),
    ("ENG", "GB"),
    ("GER", "DE"),
    ("DEU", "DE"),
    ("FRA", "FR"),
    ("ITA", "IT"),
    ("ESP", "ES"),
    ("SPA", "ES"),
    ("POR", "PT"),
    ("BRA", "BR"),
    ("NED", "NL"),
    ("NLD", "NL"),
    ("POL", "PL"),
    ("TUR", "TR"),
    ("SWE", "SE"),
    ("NOR", "NO"),
    ("DEN", "DK"),
    ("CAN", "CA"),
    ("AUS", "AU"),
    ("IND", "IN"),
    ("PAK", "PK"),
];

/// The picture, best first, and every way of writing it.
const PICTURES: &[(&str, &[&str])] = &[
    ("4K", &["4K", "UHD", "2160P"]),
    ("FHD", &["FHD", "FULLHD", "1080P", "1080I"]),
    ("HD", &["HD", "720P"]),
    (
        "SD",
        &["SD", "576P", "576I", "540P", "480P", "480I", "360P"],
    ),
];

/// Words behind a name that are about how it is sent, not what it is.
const SENT: &[&str] = &[
    "HEVC", "H265", "H264", "X265", "50FPS", "60FPS", "RAW", "HDR", "BACKUP", "VIP",
];

/// A country's code, from a code or one of the ways services write it. "UK;IE" and "US/CA" are the first of them.
pub fn country(said: &str) -> Option<String> {
    let first = said
        .split([';', ',', '/'])
        .next()?
        .trim()
        .to_ascii_uppercase();
    let code = ALSO
        .iter()
        .find(|(also, _)| *also == first)
        .map_or(first.as_str(), |(_, code)| code);
    COUNTRIES
        .split_whitespace()
        .any(|c| c == code)
        .then(|| code.to_owned())
}

/// A channel's country, when its list does not say: from the end of its guide id ("news.uk"), the front of its name,
/// or the front of its group.
pub fn country_of(name: &str, group: &Option<String>, guide_id: &Option<String>) -> Option<String> {
    let in_guide = guide_id.as_deref().and_then(|id| {
        let id = id.split('@').next()?;
        let (_, end) = id.rsplit_once('.')?;
        (end.len() == 2).then(|| country(end))?
    });
    in_guide
        .or_else(|| in_front(name).map(|(code, _)| code))
        .or_else(|| in_front(group.as_deref()?).map(|(code, _)| code))
}

/// "UK: News", "UK | News", "|UK| News", "[UK] News", "UK - News": the country, and the rest.
fn in_front(text: &str) -> Option<(String, &str)> {
    let text = text.trim();
    let (code, rest) = match text.as_bytes().first()? {
        b'|' => text[1..].split_once('|')?,
        b'[' => text[1..].split_once(']')?,
        b'(' => text[1..].split_once(')')?,
        _ => {
            let at = text.find([':', '|']).or_else(|| text.find(" - "))?;
            let after = text[at..].trim_start_matches([':', '|', ' ', '-']);
            (&text[..at], after)
        }
    };
    let rest = rest.trim();
    let code = code.trim();
    (2..=3).contains(&code.len()).then_some(())?;
    // "TV: …" is no country, and nor is a name that is only its country.
    Some((country(code)?, rest)).filter(|(_, rest)| !rest.is_empty())
}

/// A channel's name as shown, and its picture: "UK: Channel Two FHD" is "Channel Two", in full HD.
pub fn shown(name: &str) -> (String, Option<&'static str>) {
    let rest = in_front(name).map_or(name.trim(), |(_, rest)| rest);
    let mut words: Vec<&str> = rest.split_whitespace().collect();
    let mut picture = None;
    while words.len() > 1 {
        let last = words[words.len() - 1].trim_matches(['(', ')', '[', ']', '|', '-']);
        let last = last.to_ascii_uppercase();
        let told = PICTURES
            .iter()
            .find(|(_, ways)| ways.contains(&last.as_str()));
        if let Some((says, _)) = told {
            picture = picture.or(Some(*says));
        } else if !last.is_empty() && !SENT.contains(&last.as_str()) {
            break;
        }
        words.pop();
    }
    (words.join(" "), picture)
}

/// Two names that are one channel's are the same here: "UK | BBC One HD" and "bbc 1". A channel an hour behind ("+1")
/// is another channel.
pub fn plain(name: &str) -> String {
    const NUMBERS: &[&str] = &[
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    let (name, _) = shown(name);
    let mut out = String::with_capacity(name.len());
    for word in name
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '+')
    {
        if word.is_empty() {
            continue;
        }
        match NUMBERS.iter().position(|n| *n == word) {
            Some(n) => out.push_str(&n.to_string()),
            None => out.extend(word.chars().map(bare)),
        }
    }
    out
}

/// A letter without its accent, for the ones services leave off.
fn bare(c: char) -> char {
    match c {
        'à'..='å' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è'..='ë' | 'ę' | 'ě' => 'e',
        'ì'..='ï' | 'ı' => 'i',
        'ñ' | 'ń' => 'n',
        'ò'..='ö' | 'ø' | 'ő' => 'o',
        'ù'..='ü' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ś' | 'š' | 'ş' => 's',
        'ź' | 'ż' | 'ž' => 'z',
        'ł' => 'l',
        'ğ' => 'g',
        c => c,
    }
}

/// A row that is a heading: nothing to read in it, or the same sign over and over on both sides of a word.
pub fn is_heading(name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() {
        return false;
    }
    let sign = |c: char| !c.is_alphanumeric() && !c.is_whitespace();
    let twice = |mut of: Box<dyn Iterator<Item = char> + '_>| {
        let first = of.next();
        first.is_some_and(sign) && first == of.next()
    };
    !name.chars().any(char::is_alphanumeric)
        || (twice(Box::new(name.chars())) && twice(Box::new(name.chars().rev())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_country_however_it_is_written() {
        for (said, code) in [
            ("uk", "GB"),
            ("GB", "GB"),
            ("US/CA", "US"),
            ("fr;be", "FR"),
            ("GER", "DE"),
        ] {
            assert_eq!(country(said).as_deref(), Some(code), "{said}");
        }
        assert_eq!(country("INT"), None);
        assert_eq!(country(""), None);
    }

    #[test]
    fn the_countries_are_two_letters_each_and_sorted() {
        let all: Vec<_> = COUNTRIES.split_whitespace().collect();
        assert!(all.iter().all(|c| c.len() == 2));
        assert!(all.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn a_country_the_list_does_not_name() {
        let of = |name: &str, group: Option<&str>, id: Option<&str>| {
            country_of(name, &group.map(str::to_owned), &id.map(str::to_owned))
        };
        assert_eq!(of("News", None, Some("News.uk@SD")).as_deref(), Some("GB"));
        assert_eq!(of("|FR| Un", None, None).as_deref(), Some("FR"));
        assert_eq!(of("[DE] Eins", None, None).as_deref(), Some("DE"));
        assert_eq!(
            of("Eins", Some("DE - Vollprogramm"), None).as_deref(),
            Some("DE")
        );
        assert_eq!(of("TV: Eins", None, None), None);
        assert_eq!(of("Eins", Some("Germany"), Some("eins.example")), None);
        // A name with a colon of its own.
        assert_eq!(of("Sport: Extra", None, None), None);
    }

    #[test]
    fn a_name_without_what_is_not_its_name() {
        assert_eq!(
            shown("UK: Channel Two FHD"),
            ("Channel Two".into(), Some("FHD"))
        );
        assert_eq!(
            shown("Channel Two [4K] HEVC"),
            ("Channel Two".into(), Some("4K"))
        );
        assert_eq!(shown("Channel Two"), ("Channel Two".into(), None));
        // A channel that is called that.
        assert_eq!(shown("HD"), ("HD".into(), None));
        assert_eq!(
            shown("Channel Two (576p)"),
            ("Channel Two".into(), Some("SD"))
        );
    }

    #[test]
    fn one_channel_under_two_names() {
        assert_eq!(plain("UK | Channel One HD"), plain("channel 1"));
        assert_eq!(plain("Télé Une"), plain("Tele Une"));
        assert_ne!(plain("Channel One +1"), plain("Channel One"));
        assert_ne!(plain("Channel One"), plain("Channel Two"));
    }

    #[test]
    fn rows_of_signs_are_headings() {
        for name in ["##### UK #####", "━━━ SPORT ━━━", "-----", "** FILMS **"] {
            assert!(is_heading(name), "{name}");
        }
        for name in [
            "",
            "Channel (HD)",
            "#1 Hits",
            "E!",
            "24/7",
            // The same letter twice is no sign, nor is a sign once, nor signs on one side only.
            "ZZ Top ZZ",
            "-Sport-",
            "** Films",
        ] {
            assert!(!is_heading(name), "{name}");
        }
    }
}
