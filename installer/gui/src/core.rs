//! Pure logic of the installer: layouts, names, answers, events, disks.
//! No GUI types in here so everything is unit-testable.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- layouts

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub label: String,
    pub keymap: String,
    pub xkb_layout: String,
    pub xkb_variant: String,
    /// true when the layout types Latin letters (otherwise "us" is added).
    pub latin: bool,
}

impl Layout {
    /// Value for sway's xkb_layout.
    pub fn sway_layout(&self) -> String {
        if self.latin {
            self.xkb_layout.clone()
        } else {
            format!("{},us", self.xkb_layout)
        }
    }

    /// Value for sway's xkb_variant (positionally matches sway_layout).
    pub fn sway_variant(&self) -> String {
        if self.latin {
            self.xkb_variant.clone()
        } else {
            format!("{},", self.xkb_variant)
        }
    }

    pub fn sway_options(&self) -> &'static str {
        if self.latin {
            ""
        } else {
            "grp:alt_shift_toggle"
        }
    }
}

/// Parse layouts.tsv. The header line and malformed rows are skipped.
pub fn parse_layouts(text: &str) -> Vec<Layout> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if i == 0 && f.first() == Some(&"label") {
            continue;
        }
        if f.len() < 3 || f[0].is_empty() {
            continue;
        }
        out.push(Layout {
            label: f[0].to_string(),
            keymap: f[1].to_string(),
            xkb_layout: f[2].to_string(),
            xkb_variant: f.get(3).unwrap_or(&"").to_string(),
            latin: f.get(4).map(|s| s.trim() != "0").unwrap_or(true),
        });
    }
    out
}

/// Used only when layouts.tsv cannot be found.
pub fn fallback_layouts() -> Vec<Layout> {
    parse_layouts(
        "Icelandic\tis-latin1\tis\t\t1\nEnglish (US)\tus\tus\t\t1\nEnglish (UK)\tuk\tgb\t\t1\n",
    )
}

// ------------------------------------------------------------------ names

/// "Óli Búi" -> "oli"; "Þórður Ægir" -> "thordur".
pub fn derive_username(fullname: &str) -> String {
    let first = fullname.split_whitespace().next().unwrap_or("");
    let mut s = String::new();
    for c in first.chars() {
        match c {
            'þ' | 'Þ' => s.push_str("th"),
            'ð' | 'Ð' => s.push('d'),
            'æ' | 'Æ' => s.push_str("ae"),
            'œ' | 'Œ' => s.push_str("oe"),
            'ø' | 'Ø' => s.push('o'),
            'ß' => s.push_str("ss"),
            'ł' | 'Ł' => s.push('l'),
            'đ' | 'Đ' => s.push('d'),
            _ => {
                let b = base_letter(c);
                if let Some(b) = b {
                    s.push(b);
                } else if c.is_ascii_alphanumeric() {
                    s.push(c.to_ascii_lowercase());
                }
            }
        }
    }
    let s: String = s.to_ascii_lowercase();
    // must start with a letter
    let s = s.trim_start_matches(|c: char| !c.is_ascii_lowercase());
    s.chars().take(32).collect()
}

/// Accented Latin letter -> plain ASCII letter.
fn base_letter(c: char) -> Option<char> {
    let c = c.to_lowercase().next()?;
    let r = match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' | 'ĉ' | 'ċ' => 'c',
        'ď' => 'd',
        'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'ğ' | 'ĝ' | 'ġ' => 'g',
        'í' | 'ì' | 'î' | 'ï' | 'ī' | 'ı' | 'į' => 'i',
        'ñ' | 'ń' | 'ň' => 'n',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ō' | 'ő' => 'o',
        'ř' | 'ŕ' => 'r',
        'ś' | 'š' | 'ş' | 'ŝ' => 's',
        'ť' | 'ţ' => 't',
        'ú' | 'ù' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ž' | 'ż' => 'z',
        _ => return None,
    };
    Some(r)
}

pub fn fullname_valid(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().count() <= 200
        && !name.chars().any(|c| c == ':' || c.is_control())
}

/// Username rule of useradd on Arch: lowercase letter or _ first, then [a-z0-9_-].
pub fn username_valid(u: &str) -> bool {
    let mut ch = u.chars();
    match ch.next() {
        Some(c) if c.is_ascii_lowercase() || c == '_' => {}
        _ => return false,
    }
    u.len() <= 32
        && ch.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// Names the system already uses (the same list as RESERVED in eigindos-install).
pub fn username_reserved(u: &str) -> bool {
    const NAMES: &[&str] = &[
        "root", "bin", "daemon", "mail", "ftp", "http", "nobody", "dbus", "tss", "uuidd", "alpm", "git", "avahi",
        "cups", "lp", "polkitd", "rtkit", "qemu", "sddm", "greeter", "cosmic-greeter", "geoclue", "flatpak",
        "colord", "polkit",
    ];
    NAMES.contains(&u) || u.starts_with("systemd-")
}

/// Keep only [a-z0-9-], lowercase, no leading/trailing hyphen, max 63.
pub fn sanitize_hostname(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if (c == '-' || c == ' ' || c == '_' || c == '.') && !out.ends_with('-') {
            out.push('-');
        }
    }
    let t = out.trim_matches('-');
    t.chars()
        .take(63)
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

pub fn hostname_valid(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 63
        && !h.starts_with('-')
        && !h.ends_with('-')
        && h.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Same rule as the TUI: "vm" on virtual machines, else maker + model
/// (maker's first word, model without brackets/punctuation), shortened.
pub fn hardware_name(vendor: &str, product: &str, virt: bool) -> String {
    let (v, m) = (vendor.to_ascii_lowercase(), product.to_ascii_lowercase());
    let both = format!("{v} {m}");
    if virt
        || [
            "qemu",
            "virtualbox",
            "vmware",
            "virtual machine",
            "kvm",
            "bochs",
            "innotek",
        ]
        .iter()
        .any(|k| both.contains(k))
    {
        return "vm".into();
    }
    let junk = |s: &str| {
        let q: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        q.is_empty()
            || [
                "tobefilled",
                "default",
                "system",
                "unknown",
                "none",
                "oem",
                "notapplicable",
                "notspecified",
            ]
            .iter()
            .any(|j| q.starts_with(j))
    };
    if junk(&v) && junk(&m) {
        return String::new();
    }
    let vendor_word: String = sanitize_hostname(&v)
        .split('-')
        .next()
        .unwrap_or("")
        .chars()
        .take(12)
        .collect();
    // drop "(...)" groups, then everything that is not a-z0-9
    let mut depth = 0;
    let model: String = m
        .chars()
        .filter(|c| {
            match c {
                '(' => depth += 1,
                ')' => depth = (depth - 1).max(0),
                _ => return depth == 0 && c.is_ascii_alphanumeric(),
            }
            false
        })
        .take(16)
        .collect();
    let vendor_word = if junk(&v) { String::new() } else { vendor_word };
    let model = if junk(&m) { String::new() } else { model };
    match (vendor_word.is_empty(), model.is_empty()) {
        (true, true) => String::new(),
        (false, true) => vendor_word,
        (true, false) => model,
        _ => format!("{vendor_word}-{model}"),
    }
}

/// username + "-" + hardware, e.g. "oli-thinkpad"; "-pc" when unknown.
pub fn make_hostname(username: &str, hardware: &str) -> String {
    let hw = sanitize_hostname(hardware);
    let hw = if hw.is_empty() { "pc".to_string() } else { hw };
    let u = sanitize_hostname(username);
    let h = if u.is_empty() {
        hw
    } else {
        format!("{u}-{hw}")
    };
    sanitize_hostname(&h)
}

// ---------------------------------------------------------------- answers

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Answers {
    pub version: u32,
    pub language: String,
    pub keyboard: String,
    pub timezone: String,
    pub fullname: String,
    pub username: String,
    pub password_hash: String,
    pub hostname: String,
    pub disk: String,
    pub disk_identity: String,
    pub encrypt: bool,
    /// Log the user in at every boot and after every logout (TVs, kiosks). Optional in the file; false when absent.
    #[serde(default)]
    pub autologin: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eigind_id: Option<serde_json::Value>,
}

/// Icelandic language or keyboard -> Reykjavik; otherwise the capital's zone
/// of the keyboard's country; UTC when unknown.
pub fn timezone_for(language: &str, xkb_layout: &str) -> &'static str {
    if language == "is" {
        return "Atlantic/Reykjavik";
    }
    match xkb_layout {
        "is" => "Atlantic/Reykjavik",
        "de" => "Europe/Berlin",
        "gb" => "Europe/London",
        "us" => "America/New_York",
        "fr" => "Europe/Paris",
        "se" => "Europe/Stockholm",
        "no" => "Europe/Oslo",
        "dk" => "Europe/Copenhagen",
        "fi" => "Europe/Helsinki",
        "be" => "Europe/Brussels",
        "nl" => "Europe/Amsterdam",
        "ch" => "Europe/Zurich",
        "hr" => "Europe/Zagreb",
        "cz" => "Europe/Prague",
        "sk" => "Europe/Bratislava",
        "si" => "Europe/Ljubljana",
        "ee" => "Europe/Tallinn",
        "lv" => "Europe/Riga",
        "lt" => "Europe/Vilnius",
        "gr" => "Europe/Athens",
        "hu" => "Europe/Budapest",
        "ie" => "Europe/Dublin",
        "it" => "Europe/Rome",
        "pl" => "Europe/Warsaw",
        "pt" => "Europe/Lisbon",
        "ro" => "Europe/Bucharest",
        "ru" => "Europe/Moscow",
        "ua" => "Europe/Kyiv",
        "es" => "Europe/Madrid",
        "tr" => "Europe/Istanbul",
        "jp" => "Asia/Tokyo",
        "br" => "America/Sao_Paulo",
        "ca" => "America/Toronto",
        "latam" => "America/Mexico_City",
        _ => "UTC",
    }
}

/// Icelandic names of the keyboard layouts in layouts.tsv (keyed by the English label).
pub fn layout_name_is(label: &str) -> Option<&'static str> {
    Some(match label {
        "Icelandic" => "Íslenskt",
        "English (US)" => "Enska (Bandaríkin)",
        "English (UK)" => "Enska (Bretland)",
        "English (US, Dvorak)" => "Enska (Dvorak)",
        "English (US, Colemak)" => "Enska (Colemak)",
        "Belgian" => "Belgískt",
        "Croatian" => "Króatískt",
        "Czech" => "Tékkneskt",
        "Danish" => "Danskt",
        "Dutch" => "Hollenskt",
        "Estonian" => "Eistneskt",
        "Finnish" => "Finnskt",
        "French" => "Franskt",
        "French (Canada)" => "Franskt (Kanada)",
        "French (Switzerland)" => "Franskt (Sviss)",
        "German" => "Þýskt",
        "German (Switzerland)" => "Þýskt (Sviss)",
        "Greek" => "Grískt",
        "Hungarian" => "Ungverskt",
        "Irish" => "Írskt",
        "Italian" => "Ítalskt",
        "Japanese" => "Japanskt",
        "Latvian" => "Lettneskt",
        "Lithuanian" => "Litháískt",
        "Norwegian" => "Norskt",
        "Polish" => "Pólskt",
        "Portuguese" => "Portúgalskt",
        "Portuguese (Brazil)" => "Portúgalskt (Brasilía)",
        "Romanian" => "Rúmenskt",
        "Russian" => "Rússneskt",
        "Slovak" => "Slóvakískt",
        "Slovenian" => "Slóvenskt",
        "Spanish" => "Spænskt",
        "Spanish (Latin American)" => "Spænskt (Rómanska Ameríka)",
        "Swedish" => "Sænskt",
        "Turkish" => "Tyrkneskt",
        "Ukrainian" => "Úkraínskt",
        _ => return None,
    })
}

// ----------------------------------------------------------------- events

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event {
    Progress {
        pm: u32,
        #[serde(default)]
        label: String,
        #[serde(default)]
        phase: String,
    },
    Done,
    Failed {
        #[serde(default)]
        code: i32,
        #[serde(default)]
        disk_touched: bool,
        #[serde(default)]
        log: Vec<String>,
    },
}

/// Parse complete lines; returns the events and the number of bytes
/// consumed (a trailing partial line is left for next time).
pub fn parse_events(buf: &str) -> (Vec<Event>, usize) {
    let mut events = Vec::new();
    let mut used = 0;
    for line in buf.split_inclusive('\n') {
        if !line.ends_with('\n') {
            break;
        }
        used += line.len();
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Ok(e) = serde_json::from_str::<Event>(t) {
            events.push(e);
        }
    }
    (events, used)
}

/// Extract "(89 of 408)" from a progress label.
pub fn parse_count(label: &str) -> Option<(u32, u32)> {
    let open = label.rfind('(')?;
    let inner = label[open + 1..].split(')').next()?;
    let mut it = inner.split_whitespace();
    let a = it.next()?.parse().ok()?;
    if it.next()? != "of" {
        return None;
    }
    let b = it.next()?.parse().ok()?;
    Some((a, b))
}

// ------------------------------------------------------------------ disks

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Disk {
    pub path: String,
    pub identity: String,
    pub serial: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub size: String,
    #[serde(default)]
    pub contents: String,
    #[serde(default)]
    pub removable: bool,
    #[serde(default)]
    pub vmd: bool,
}

pub fn parse_disks(json: &str) -> Result<Vec<Disk>, String> {
    let disks: Vec<Disk> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if disks.iter().any(|d| d.identity.trim().is_empty()) {
        return Err("Missing disk identity".into());
    }
    Ok(disks)
}

impl Disk {
    pub fn location(&self) -> String {
        if self.serial.is_empty() {
            self.path.clone()
        } else {
            format!("{} · S/N {}", self.path, self.serial)
        }
    }

    // Never carry a selection over to another device at the same path or list index.
    pub fn index_in(&self, disks: &[Disk]) -> Option<usize> {
        disks.iter().position(|d| d == self)
    }

    pub fn display_model(&self) -> String {
        let m = self.model.trim();
        if m.is_empty() {
            self.path.clone()
        } else {
            m.to_string()
        }
    }

    /// "Samsung SSD 980 500GB" + "500 GB" -> "Samsung SSD 980": drops a
    /// trailing capacity from the model so it is not shown twice.
    pub fn short_model(&self) -> String {
        let m = self.display_model();
        let mut words: Vec<&str> = m.split_whitespace().collect();
        if let Some(last) = words.last() {
            let l = last.to_ascii_lowercase();
            let digits = l.trim_end_matches(|c: char| c.is_ascii_alphabetic());
            let unit = &l[digits.len()..];
            if !digits.is_empty()
                && digits.chars().all(|c| c.is_ascii_digit())
                && ["gb", "tb", "g", "t"].contains(&unit)
                && words.len() > 1
            {
                words.pop();
            }
        }
        words.join(" ")
    }
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts() {
        let t = "label\tkeymap\txkb_layout\txkb_variant\tlatin\nIcelandic\tis-latin1\tis\t\t1\nRussian\tru\tru\t\t0\nDvorak\tus\tus\tdvorak\t1\nbad\n";
        let l = parse_layouts(t);
        assert_eq!(l.len(), 3);
        assert_eq!(l[0].label, "Icelandic");
        assert_eq!(l[0].xkb_variant, "");
        assert!(l[0].latin);
        assert_eq!(l[1].sway_layout(), "ru,us");
        assert_eq!(l[1].sway_variant(), ",");
        assert_eq!(l[1].sway_options(), "grp:alt_shift_toggle");
        assert_eq!(l[2].sway_variant(), "dvorak");
        assert!(!fallback_layouts().is_empty());
    }

    #[test]
    fn usernames() {
        assert_eq!(derive_username("Óli Búi"), "oli");
        assert_eq!(derive_username("Þórður Ægir"), "thordur");
        assert_eq!(derive_username("Guðrún"), "gudrun");
        assert_eq!(derive_username("Æsa"), "aesa");
        assert_eq!(derive_username("  José María"), "jose");
        assert_eq!(derive_username("O'Brien Pat"), "obrien");
        assert_eq!(derive_username("123"), "");
        assert_eq!(derive_username(""), "");
        assert!(username_valid("oli"));
        assert!(username_valid("_x-1"));
        assert!(!username_valid("Oli"));
        assert!(!username_valid("1oli"));
        assert!(!username_valid(""));
    }

    #[test]
    fn hostnames() {
        assert_eq!(
            hardware_name("LENOVO", "ThinkPad X1 Carbon (Gen 11)", false),
            "lenovo-thinkpadx1carbon"
        );
        assert_eq!(
            hardware_name("QEMU", "Standard PC (Q35 + ICH9, 2009)", false),
            "vm"
        );
        assert_eq!(hardware_name("Dell Inc.", "XPS 13", true), "vm");
        assert_eq!(
            hardware_name("To Be Filled By O.E.M.", "To Be Filled By O.E.M.", false),
            ""
        );
        assert_eq!(
            make_hostname("oli", "lenovo-thinkpad"),
            "oli-lenovo-thinkpad"
        );
        assert_eq!(make_hostname("oli", "vm"), "oli-vm");
        assert_eq!(make_hostname("oli", ""), "oli-pc");
        assert_eq!(make_hostname("", "dell-latitude7420"), "dell-latitude7420");
        assert_eq!(make_hostname("", ""), "pc");
        assert_eq!(sanitize_hostname("--My PC_1--"), "my-pc-1");
        assert!(hostname_valid("oli-thinkpad"));
        assert!(!hostname_valid("-oli"));
        assert!(!hostname_valid("Oli"));
        assert!(!hostname_valid(""));
    }

    #[test]
    fn zones() {
        assert_eq!(timezone_for("is", "us"), "Atlantic/Reykjavik");
        assert_eq!(timezone_for("en", "is"), "Atlantic/Reykjavik");
        assert_eq!(timezone_for("en", "gb"), "Europe/London");
        assert_eq!(timezone_for("en", "zz"), "UTC");
        assert_eq!(layout_name_is("Icelandic"), Some("Íslenskt"));
    }

    #[test]
    fn answers_json() {
        let a = Answers {
            version: 1,
            language: "is".into(),
            keyboard: "Icelandic".into(),
            timezone: timezone_for("en", "is").into(),
            fullname: "Óli Búi".into(),
            username: "oli".into(),
            password_hash: "$6$x$y".into(),
            hostname: "oli-thinkpad".into(),
            disk: "/dev/nvme0n1".into(),
            disk_identity: "id-1".into(),
            encrypt: false,
            autologin: true,
            eigind_id: None,
        };
        let s = serde_json::to_string(&a).unwrap();
        assert!(s.contains("\"password_hash\":\"$6$x$y\""));
        assert!(!s.contains("\"password\":"));
        let b: Answers = serde_json::from_str(&s).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn events() {
        let buf = "{\"type\":\"progress\",\"pm\":612,\"label\":\"Copying apps (89 of 408)\",\"phase\":\"apps\"}\n\
                   {\"type\":\"done\"}\n{\"type\":\"failed\",\"code\":1,\"disk_touched\":true,\"log\":[\"a\",\"b\"]}\n{\"type\":\"prog";
        let (ev, used) = parse_events(buf);
        assert_eq!(ev.len(), 3);
        assert_eq!(
            ev[0],
            Event::Progress {
                pm: 612,
                label: "Copying apps (89 of 408)".into(),
                phase: "apps".into()
            }
        );
        assert_eq!(ev[1], Event::Done);
        assert_eq!(
            ev[2],
            Event::Failed {
                code: 1,
                disk_touched: true,
                log: vec!["a".into(), "b".into()]
            }
        );
        assert_eq!(&buf[used..], "{\"type\":\"prog");
        assert_eq!(parse_count("Copying apps (89 of 408)"), Some((89, 408)));
        assert_eq!(parse_count("Preparing"), None);
    }

    #[test]
    fn full_names() {
        assert!(fullname_valid("Óli Búi"));
        assert!(fullname_valid(&"á".repeat(200)));
        for invalid in ["", "  ", "first:last", "tab\t", "a\nb", &"a".repeat(201)] {
            assert!(!fullname_valid(invalid));
        }
    }

    #[test]
    fn refreshed_selection() {
        let disk = parse_disks(r#"[{"path":"/dev/sdb","identity":"old","serial":"123"}]"#)
            .unwrap()
            .remove(0);
        assert_eq!(disk.location(), "/dev/sdb · S/N 123");
        let mut replacement = disk.clone();
        replacement.identity = "new".into();
        assert_eq!(disk.index_in(&[replacement.clone()]), None);
        assert_eq!(disk.index_in(&[replacement, disk.clone()]), Some(1));
        assert!(parse_disks(r#"[{"path":"/dev/sdb","identity":"","serial":""}]"#).is_err());
        assert!(parse_disks(r#"[{"path":"/dev/sdb"}]"#).is_err());
    }

    #[test]
    fn disks() {
        let j = r#"[{"path":"/dev/nvme0n1","identity":"id-1","serial":"","model":"Samsung SSD 980 500GB","size_bytes":500107862016,"size":"500 GB","contents":"Windows 11","removable":false,"vmd":false}]"#;
        let d = parse_disks(j).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].size_bytes, 500107862016);
        assert_eq!(d[0].short_model(), "Samsung SSD 980");
        assert!(parse_disks("nope").is_err());
        assert!(parse_disks("[]").unwrap().is_empty());
    }
}
