//! Texts and the capture time that the user can edit, and where a photo keeps copies of them.
use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;

/// New values by field: `title`, `description`, `keywords`, `artist`, `copyright`, one of `location::NAMES`,
/// `taken` or `offset`, the UTC offset of the capture time.
/// Only keywords and artists can have more than one value. A field without values is removed.
pub type Texts = BTreeMap<String, Vec<String>>;

/// Values by ExifTool group and tag, such as `XMP-dc:Title`.
pub(crate) type Stored = BTreeMap<String, Vec<String>>;

/// One tag and its new values; none removes it.
#[derive(Debug, PartialEq)]
pub(crate) struct Set {
    /// Group and tag.
    pub key: &'static str,
    pub values: Vec<String>,
}

struct Field {
    id: &'static str,
    /// Always written, also to sidecars.
    xmp: &'static str,
    /// Always written, but not to sidecars.
    exif: Option<&'static str>,
    /// Only updated if the photo has it, with its limit in bytes.
    iptc: (&'static str, usize),
    /// Written by Windows. Only updated if the photo has it.
    windows: Option<&'static str>,
    list: bool,
}

const FIELDS: [Field; 9] = [
    Field {
        id: "title",
        xmp: "XMP-dc:Title",
        exif: None,
        iptc: ("IPTC:ObjectName", 64),
        windows: Some("IFD0:XPTitle"),
        list: false,
    },
    Field {
        id: "description",
        xmp: "XMP-dc:Description",
        exif: Some("IFD0:ImageDescription"),
        iptc: ("IPTC:Caption-Abstract", 2000),
        windows: None,
        list: false,
    },
    Field {
        id: "keywords",
        xmp: "XMP-dc:Subject",
        exif: None,
        iptc: ("IPTC:Keywords", 64),
        windows: Some("IFD0:XPKeywords"),
        list: true,
    },
    Field {
        id: "artist",
        xmp: "XMP-dc:Creator",
        exif: Some("IFD0:Artist"),
        iptc: ("IPTC:By-line", 32),
        windows: Some("IFD0:XPAuthor"),
        list: true,
    },
    Field {
        id: "copyright",
        xmp: "XMP-dc:Rights",
        exif: Some("IFD0:Copyright"),
        iptc: ("IPTC:CopyrightNotice", 128),
        windows: None,
        list: false,
    },
    Field {
        id: "city",
        xmp: "XMP-photoshop:City",
        exif: None,
        iptc: ("IPTC:City", 32),
        windows: None,
        list: false,
    },
    Field {
        id: "state",
        xmp: "XMP-photoshop:State",
        exif: None,
        iptc: ("IPTC:Province-State", 32),
        windows: None,
        list: false,
    },
    Field {
        id: "country",
        xmp: "XMP-photoshop:Country",
        exif: None,
        iptc: ("IPTC:Country-PrimaryLocationName", 64),
        windows: None,
        list: false,
    },
    Field {
        id: "countryCode",
        xmp: "XMP-iptcCore:CountryCode",
        exif: None,
        iptc: ("IPTC:Country-PrimaryLocationCode", 3),
        windows: None,
        list: false,
    },
];

/// Country codes of ISO 3166-1, each with two letters and then with three.
const COUNTRIES: &str = "\
    ADAND AEARE AFAFG AGATG AIAIA ALALB AMARM AOAGO AQATA ARARG ASASM ATAUT AUAUS AWABW \
    AXALA AZAZE BABIH BBBRB BDBGD BEBEL BFBFA BGBGR BHBHR BIBDI BJBEN BLBLM BMBMU BNBRN \
    BOBOL BQBES BRBRA BSBHS BTBTN BVBVT BWBWA BYBLR BZBLZ CACAN CCCCK CDCOD CFCAF CGCOG \
    CHCHE CICIV CKCOK CLCHL CMCMR CNCHN COCOL CRCRI CUCUB CVCPV CWCUW CXCXR CYCYP CZCZE \
    DEDEU DJDJI DKDNK DMDMA DODOM DZDZA ECECU EEEST EGEGY EHESH ERERI ESESP ETETH FIFIN \
    FJFJI FKFLK FMFSM FOFRO FRFRA GAGAB GBGBR GDGRD GEGEO GFGUF GGGGY GHGHA GIGIB GLGRL \
    GMGMB GNGIN GPGLP GQGNQ GRGRC GSSGS GTGTM GUGUM GWGNB GYGUY HKHKG HMHMD HNHND HRHRV \
    HTHTI HUHUN IDIDN IEIRL ILISR IMIMN ININD IOIOT IQIRQ IRIRN ISISL ITITA JEJEY JMJAM \
    JOJOR JPJPN KEKEN KGKGZ KHKHM KIKIR KMCOM KNKNA KPPRK KRKOR KWKWT KYCYM KZKAZ LALAO \
    LBLBN LCLCA LILIE LKLKA LRLBR LSLSO LTLTU LULUX LVLVA LYLBY MAMAR MCMCO MDMDA MEMNE \
    MFMAF MGMDG MHMHL MKMKD MLMLI MMMMR MNMNG MOMAC MPMNP MQMTQ MRMRT MSMSR MTMLT MUMUS \
    MVMDV MWMWI MXMEX MYMYS MZMOZ NANAM NCNCL NENER NFNFK NGNGA NINIC NLNLD NONOR NPNPL \
    NRNRU NUNIU NZNZL OMOMN PAPAN PEPER PFPYF PGPNG PHPHL PKPAK PLPOL PMSPM PNPCN PRPRI \
    PSPSE PTPRT PWPLW PYPRY QAQAT REREU ROROU RSSRB RURUS RWRWA SASAU SBSLB SCSYC SDSDN \
    SESWE SGSGP SHSHN SISVN SJSJM SKSVK SLSLE SMSMR SNSEN SOSOM SRSUR SSSSD STSTP SVSLV \
    SXSXM SYSYR SZSWZ TCTCA TDTCD TFATF TGTGO THTHA TJTJK TKTKL TLTLS TMTKM TNTUN TOTON \
    TRTUR TTTTO TVTUV TWTWN TZTZA UAUKR UGUGA UMUMI USUSA UYURY UZUZB VAVAT VCVCT VEVEN \
    VGVGB VIVIR VNVNM VUVUT WFWLF WSWSM XKXKX YEYEM YTMYT ZAZAF ZMZMB ZWZWE";

const CHARSET: &str = "IPTC:CodedCharacterSet";
const TAKEN: &str = "ExifIFD:DateTimeOriginal";
/// Copies of the capture time in XMP.
const TAKEN_XMP: [&str; 2] = ["XMP-exif:DateTimeOriginal", "XMP-photoshop:DateCreated"];
/// When the picture was stored, which for cameras is the capture time. Follows it if it was the same.
const STORED: [&str; 3] = [
    "ExifIFD:CreateDate",
    "XMP-exif:DateTimeDigitized",
    "XMP-xmp:CreateDate",
];
const OFFSET: &str = "ExifIFD:OffsetTimeOriginal";
/// Belongs to `ExifIFD:CreateDate`.
const OFFSET_STORED: &str = "ExifIFD:OffsetTimeDigitized";
const IPTC_DATE: &str = "IPTC:DateCreated";
const IPTC_TIME: &str = "IPTC:TimeCreated";

/// Every tag that `plan` looks at or writes.
pub(crate) fn keys() -> Vec<&'static str> {
    let mut out = vec![CHARSET, TAKEN, OFFSET, OFFSET_STORED, IPTC_DATE, IPTC_TIME];
    out.extend(TAKEN_XMP);
    out.extend(STORED);
    for f in &FIELDS {
        out.extend([f.xmp, f.iptc.0]);
        out.extend(f.exif);
        out.extend(f.windows);
    }
    out
}

/// Tags of a RAW file that would still show the old value if a field were removed from its sidecar.
pub(crate) fn sources(id: &str) -> Vec<&'static str> {
    let field = FIELDS.iter().find(|f| f.id == id);
    field.map_or_else(Vec::new, |f| {
        let mut out = vec![f.xmp, f.iptc.0];
        out.extend(f.exif);
        out.extend(f.windows);
        out
    })
}

/// Splits `YYYY:MM:DD HH:MM:SS` from what may follow: fractions of a second and an offset.
pub(crate) fn split_time(text: &str) -> Option<(&str, &str)> {
    let (time, rest) = text.split_at_checked(19)?;
    jiff::civil::DateTime::strptime("%Y:%m:%d %H:%M:%S", time).ok()?;
    Some((time, rest))
}

/// What to write so that every copy of a field says the same. `have` is what the file holds
/// and `taken` the capture time so far.
pub(crate) fn plan(
    texts: &Texts,
    sidecar: bool,
    have: &Stored,
    taken: Option<&str>,
) -> Result<Vec<Set>> {
    let mut out = Vec::new();
    let (mut new_time, mut new_offset) = (None, None);
    for (id, values) in texts {
        let values: Vec<String> = values
            .iter()
            .map(|v| v.replace("\r\n", "\n").trim().to_owned())
            .filter(|v| !v.is_empty())
            .collect();
        if values
            .iter()
            .any(|v| v.contains(|c: char| c.is_control() && c != '\n' && c != '\t'))
        {
            bail!("{id} contains a control character");
        }
        if id == "taken" || id == "offset" {
            let [value] = &values[..] else {
                bail!("the capture time cannot be removed");
            };
            match id == "taken" {
                true => new_time = Some(value.clone()),
                false => new_offset = Some(value.clone()),
            }
            continue;
        }
        let field = FIELDS
            .iter()
            .find(|f| f.id == id)
            .with_context(|| format!("{id} cannot be edited"))?;
        if !field.list && values.len() > 1 {
            bail!("{id} can only have one value");
        }
        plan_text(field, values, sidecar, have, &mut out);
    }
    if new_time.is_some() || new_offset.is_some() {
        let time = new_time.as_deref().or(taken);
        let time = time.context("the photo has no capture time")?;
        plan_time(time, new_offset.as_deref(), sidecar, have, taken, &mut out)?;
    }
    Ok(out)
}

fn plan_text(field: &Field, values: Vec<String>, sidecar: bool, have: &Stored, out: &mut Vec<Set>) {
    if !sidecar {
        let joined = |separator| match values.is_empty() {
            true => Vec::new(),
            false => vec![values.join(separator)],
        };
        if let Some(key) = field.exif {
            let values = joined("; ");
            out.push(Set { key, values });
        }
        if let Some(key) = field.windows.filter(|k| have.contains_key(*k)) {
            // These tags hold no characters beyond 16 bits, such as emoji.
            let fits = values
                .iter()
                .flat_map(|v| v.chars())
                .all(|c| c <= '\u{ffff}');
            let values = if fits { joined(";") } else { Vec::new() };
            out.push(Set { key, values });
        }
        let (key, limit) = field.iptc;
        if have.contains_key(key) {
            // Without this mark ExifTool stores Latin letters only.
            let utf8 = have.get(CHARSET).is_some_and(|c| c[0] == "\u{1b}%G");
            let latin = |c: char| c.is_ascii() || ('\u{a0}'..='\u{ff}').contains(&c);
            let least = if field.id == "countryCode" { limit } else { 0 };
            let fits =
                |v: &String| (least..=limit).contains(&v.len()) && (utf8 || v.chars().all(latin));
            let copy = match field.id {
                "countryCode" => values.iter().map(|v| three_letters(v)).collect(),
                _ => values.clone(),
            };
            // No copy is better than one that is cut off or outdated.
            let values = match copy.iter().all(fits) {
                true => copy,
                false => Vec::new(),
            };
            out.push(Set { key, values });
        }
    }
    out.push(Set {
        key: field.xmp,
        values,
    });
}

/// The country code that IPTC asks for, or the code itself if there is none.
fn three_letters(code: &str) -> String {
    let wanted = code.to_ascii_uppercase();
    let mut codes = COUNTRIES.split(' ').map(|c| c.split_at(2));
    let found = codes.find(|(two, _)| *two == wanted);
    found.map_or(code, |(_, three)| three).to_owned()
}

/// `offset` replaces the UTC offset, for example `+02:00`.
fn plan_time(
    new: &str,
    offset: Option<&str>,
    sidecar: bool,
    have: &Stored,
    old: Option<&str>,
    out: &mut Vec<Set>,
) -> Result<()> {
    if !matches!(split_time(new), Some((_, ""))) {
        bail!("bad capture time {new:?}");
    }
    if let Some(o) = offset {
        let shape = o.len() == 6 && o.as_bytes()[3] == b':' && o.starts_with(['+', '-']);
        if !shape || crate::exif::zone(o).is_err() {
            bail!("bad UTC offset {o:?}");
        }
    }
    let mut set = |key, value| {
        out.push(Set {
            key,
            values: vec![value],
        });
    };
    // Fractions stay as they are, and so does the offset unless there is a new one.
    let rest = |key: &str| {
        let old = have.get(key).and_then(|v| split_time(v.first()?));
        let old = old.map_or("", |(_, rest)| rest);
        let (fraction, zone) = old.split_at(old.find(['+', '-', 'Z']).unwrap_or(old.len()));
        // A sidecar has no other place for the offset.
        let wanted = !zone.is_empty() || sidecar && TAKEN_XMP.contains(&key);
        let zone = offset.filter(|_| wanted).unwrap_or(zone);
        format!("{fraction}{zone}")
    };
    if !sidecar {
        set(TAKEN, new.to_owned());
        if let Some(o) = offset {
            set(OFFSET, o.to_owned());
        }
    }
    for key in TAKEN_XMP {
        if sidecar || have.contains_key(key) {
            set(key, format!("{new}{}", rest(key)));
        }
    }
    for key in STORED {
        let same = have
            .get(key)
            .and_then(|v| split_time(v.first()?))
            .is_some_and(|(time, _)| Some(time) == old);
        if same && !(sidecar && !key.starts_with("XMP")) {
            set(key, format!("{new}{}", rest(key)));
            if let Some(o) = offset.filter(|_| key == STORED[0] && have.contains_key(OFFSET_STORED))
            {
                set(OFFSET_STORED, o.to_owned());
            }
        }
    }
    if !sidecar {
        let (date, time) = new.split_at(10);
        if have.contains_key(IPTC_DATE) {
            set(IPTC_DATE, date.to_owned());
        }
        if let Some(old) = have.get(IPTC_TIME).and_then(|v| v.first()) {
            let old = old.get(8..).unwrap_or("");
            let offset = offset.filter(|_| !old.is_empty()).unwrap_or(old);
            set(IPTC_TIME, format!("{}{offset}", time.trim()));
        }
    }
    Ok(())
}

impl Set {
    pub fn tag(&self) -> &'static str {
        self.key.rsplit(':').next().unwrap_or(self.key)
    }

    /// Whether this replaces or removes the tag `key` of a snapshot. Removing a text
    /// removes its translations too, such as `Title-de`.
    pub fn covers(&self, key: &str) -> bool {
        let tag = key.rsplit(':').next().unwrap_or(key);
        let rest = tag.strip_prefix(self.tag());
        rest.is_some_and(|r| r.is_empty() || self.values.is_empty() && r.starts_with('-'))
    }

    /// Arguments for ExifTool, one line each. They need its option `-E`, which allows line breaks.
    pub fn args(&self) -> Vec<String> {
        if self.values.is_empty() {
            return vec![format!("-{}=", self.key)];
        }
        let escaped = |v: &String| v.replace('&', "&amp;").replace('\n', "&#10;");
        let arg = |v| format!("-{}={}", self.key, escaped(v));
        self.values.iter().map(arg).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(tags: &[(&str, &str)]) -> Stored {
        let tags = tags.iter();
        tags.map(|(k, v)| (k.to_string(), vec![v.to_string()]))
            .collect()
    }

    fn planned(id: &str, values: &[&str], sidecar: bool, have: &Stored) -> Vec<String> {
        let values = values.iter().map(|v| v.to_string()).collect();
        let texts = Texts::from([(id.to_owned(), values)]);
        let sets = plan(&texts, sidecar, have, Some("2026:05:01 12:00:05")).unwrap();
        sets.iter().flat_map(Set::args).collect()
    }

    #[test]
    fn updates_only_the_copies_that_exist() {
        let artists = ["A & B", "C"];
        assert_eq!(
            planned("artist", &artists, false, &Stored::new()),
            [
                "-IFD0:Artist=A &amp; B; C",
                "-XMP-dc:Creator=A &amp; B",
                "-XMP-dc:Creator=C"
            ]
        );
        let have = stored(&[("IPTC:By-line", "X"), ("IFD0:XPAuthor", "X")]);
        assert_eq!(planned("artist", &artists, false, &have).len(), 6);
        assert_eq!(planned("artist", &artists, true, &have).len(), 2);
    }

    #[test]
    fn drops_a_copy_that_cannot_hold_the_text() {
        let mut have = stored(&[("IPTC:ObjectName", "X")]);
        assert_eq!(
            planned("title", &["Köln"], false, &have)[0],
            "-IPTC:ObjectName=Köln"
        );
        assert_eq!(
            planned("title", &["Łódź"], false, &have)[0],
            "-IPTC:ObjectName="
        );
        have.extend(stored(&[(CHARSET, "\u{1b}%G")]));
        assert_eq!(
            planned("title", &["Łódź"], false, &have)[0],
            "-IPTC:ObjectName=Łódź"
        );
        let long = "x".repeat(65);
        assert_eq!(
            planned("title", &[&long], false, &have)[0],
            "-IPTC:ObjectName="
        );
    }

    #[test]
    fn writes_country_codes_with_three_letters_to_iptc() {
        let have = stored(&[("IPTC:Country-PrimaryLocationCode", "FRA")]);
        let iptc = |code| planned("countryCode", &[code], false, &have)[0].clone();
        assert_eq!(iptc("DE"), "-IPTC:Country-PrimaryLocationCode=DEU");
        assert_eq!(iptc("AUT"), "-IPTC:Country-PrimaryLocationCode=AUT");
        assert_eq!(iptc("QQ"), "-IPTC:Country-PrimaryLocationCode=");
        assert_eq!(COUNTRIES.split(' ').filter(|c| c.len() == 5).count(), 250);
        let xmp = &planned("countryCode", &["DE"], false, &have)[1];
        assert_eq!(xmp, "-XMP-iptcCore:CountryCode=DE");
    }

    #[test]
    fn moves_every_copy_of_the_capture_time() {
        let have = stored(&[
            ("ExifIFD:CreateDate", "2026:05:01 12:00:05"),
            ("XMP-xmp:CreateDate", "2026:05:01 12:00:05.37+02:00"),
            ("XMP-exif:DateTimeDigitized", "2027:01:01 00:00:00"),
            ("IPTC:TimeCreated", "12:00:05+02:00"),
        ]);
        assert_eq!(
            planned("taken", &["2026:05:01 13:00:05"], false, &have),
            [
                "-ExifIFD:DateTimeOriginal=2026:05:01 13:00:05",
                "-ExifIFD:CreateDate=2026:05:01 13:00:05",
                "-XMP-xmp:CreateDate=2026:05:01 13:00:05.37+02:00",
                "-IPTC:TimeCreated=13:00:05+02:00"
            ]
        );
    }

    #[test]
    fn a_new_offset_reaches_every_copy() {
        let have = stored(&[
            ("ExifIFD:CreateDate", "2026:05:01 12:00:05"),
            ("ExifIFD:OffsetTimeDigitized", "+02:00"),
            ("XMP-photoshop:DateCreated", "2026:05:01 12:00:05"),
            ("XMP-xmp:CreateDate", "2026:05:01 12:00:05.37+02:00"),
            ("IPTC:TimeCreated", "12:00:05+02:00"),
        ]);
        assert_eq!(
            planned("offset", &["+09:00"], false, &have),
            [
                "-ExifIFD:DateTimeOriginal=2026:05:01 12:00:05",
                "-ExifIFD:OffsetTimeOriginal=+09:00",
                "-XMP-photoshop:DateCreated=2026:05:01 12:00:05",
                "-ExifIFD:CreateDate=2026:05:01 12:00:05",
                "-ExifIFD:OffsetTimeDigitized=+09:00",
                "-XMP-xmp:CreateDate=2026:05:01 12:00:05.37+09:00",
                "-IPTC:TimeCreated=12:00:05+09:00"
            ]
        );
        assert_eq!(
            planned("offset", &["-03:30"], true, &Stored::new())[0],
            "-XMP-exif:DateTimeOriginal=2026:05:01 12:00:05-03:30"
        );
    }

    #[test]
    fn refuses_what_cannot_be_written() {
        for (id, values) in [
            ("taken", vec![]),
            ("taken", vec!["2026:02:30 12:00:00"]),
            ("taken", vec!["2026:02:03 12:00:00+01:00"]),
            ("offset", vec!["+02:00"]), // without a capture time
            ("offset", vec!["Europe/Berlin"]),
            ("title", vec!["a", "b"]),
            ("title", vec!["a\0b"]),
            ("Model", vec!["a"]),
        ] {
            let values = values.into_iter().map(str::to_owned).collect();
            let texts = Texts::from([(id.to_owned(), values)]);
            assert!(
                plan(&texts, false, &Stored::new(), None).is_err(),
                "{texts:?}"
            );
        }
    }
}
