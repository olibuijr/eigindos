// EigindOS graphical installer.

mod graphics;
mod localize;
#[path = "core.rs"]
mod logic;

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::{self, Alignment, Length, Subscription};
use cosmic::{executor, theme, widget, Application, Element};
use logic::{Answers, Disk, Event, Layout};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const BG: [u8; 3] = [0x1a, 0x1b, 0x26];
const GREEN: [u8; 3] = [0x9e, 0xce, 0x6a];
const DIM: [u8; 3] = [0x3b, 0x42, 0x61];
const RED: [u8; 3] = [0xf7, 0x76, 0x8e];
const ACCENT: [u8; 3] = [0x7a, 0xa2, 0xf7];
const TEXT: [u8; 3] = [0xc0, 0xca, 0xf5];
const SECOND: [u8; 3] = [0xa9, 0xb1, 0xd6];
const CARD: [u8; 3] = [0x1f, 0x23, 0x35];
const CARD_SEL: [u8; 3] = [0x24, 0x28, 0x3b];
const COLUMN_W: f32 = 560.0;
const COLUMN_H: f32 = 640.0;
const LOGO_PNG: &[u8] = include_bytes!("../res/logo.png");
/// Blurred, darkened Dettifoss (branding/boot/make), drawn behind every page like the boot menu and splash.
const BACKDROP_PNG: &[u8] = include_bytes!("../../../branding/boot/splash.png");

fn backdrop() -> widget::image::Handle {
    let img = image::load_from_memory_with_format(BACKDROP_PNG, image::ImageFormat::Png)
        .expect("splash.png")
        .to_rgba8();
    let (w, h) = img.dimensions();
    widget::image::Handle::from_rgba(w, h, img.into_raw())
}
const RUN_DIR: &str = "/run/eigindos";
const REBOOT_SECS: u64 = 15;

fn rgb(c: [u8; 3]) -> iced::Color {
    iced::Color::from_rgb8(c[0], c[1], c[2])
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Software rendering by default: the live ISO may have no usable GPU.
    if std::env::var_os("ICED_BACKEND").is_none() {
        std::env::set_var("ICED_BACKEND", "tiny-skia");
    }
    localize::set_language("en");
    let settings = Settings::default().size(iced::Size::new(1024.0, 700.0));
    cosmic::app::run::<App>(settings, ())?;
    Ok(())
}

// ------------------------------------------------------------ environment

fn qa_enabled() -> bool {
    std::env::var("EIG_QA").map(|v| v == "1").unwrap_or(false)
        || std::fs::read_to_string("/proc/cmdline")
            .map(|c| c.split_whitespace().any(|w| w == "eigindos.qa=1"))
            .unwrap_or(false)
}

fn installer_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(d) = std::env::var("EIG_INSTALLER_DIR") {
        v.push(PathBuf::from(d));
    }
    v.push(PathBuf::from("/usr/share/eigindos"));
    if let Ok(exe) = std::env::current_exe() {
        let mut d = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..5 {
            if let Some(p) = d {
                v.push(p.clone());
                v.push(p.join("installer"));
                d = p.parent().map(|x| x.to_path_buf());
            } else {
                break;
            }
        }
    }
    v
}

/// Find a helper shipped with the installer (script or data file).
fn find_installer_file(name: &str) -> Option<PathBuf> {
    installer_dirs()
        .into_iter()
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// Shortest password for a local account (it also unlocks sudo).
const MIN_PASSWORD: usize = 6;

/// Every time zone name the system knows (zones and their links, so Copenhagen is there too), plus UTC.
fn load_zones() -> Vec<String> {
    let zi = std::fs::read_to_string("/usr/share/zoneinfo/tzdata.zi").unwrap_or_default();
    let mut z: Vec<String> = zi
        .lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            match w.next() {
                Some("Z") => w.next(),
                Some("L") => w.nth(1),
                _ => None,
            }
        })
        .filter(|n| n.contains('/') && !n.starts_with("Etc/") && !n.starts_with("SystemV/") && !n.starts_with("US/"))
        .map(str::to_string)
        .collect();
    z.push("UTC".into());
    z.push("Atlantic/Reykjavik".into());
    z.sort();
    z.dedup();
    z
}

/// Lowercase, accents and Icelandic letters folded to ASCII, spaces as in zone names: for searching.
fn fold(s: &str) -> String {
    let mut o = String::new();
    for c in s.trim().to_lowercase().chars() {
        match c {
            'á' | 'à' | 'ä' | 'å' => o.push('a'),
            'é' | 'è' | 'ë' => o.push('e'),
            'í' | 'ì' | 'ï' => o.push('i'),
            'ó' | 'ò' | 'ö' | 'ø' => o.push('o'),
            'ú' | 'ù' | 'ü' => o.push('u'),
            'ý' => o.push('y'),
            'æ' => o.push_str("ae"),
            'þ' => o.push_str("th"),
            'ð' => o.push('d'),
            ' ' => o.push('_'),
            c => o.push(c),
        }
    }
    o
}

/// Icelandic names of cities whose zone name is spelled differently (folded) -> the zone's city.
const CITY_IS: &[(&str, &str)] = &[
    ("kaupmannahofn", "copenhagen"), ("lundunir", "london"), ("stokkholmur", "stockholm"),
    ("thorshofn", "faroe"), ("faereyjar", "faroe"), ("nyja_jorvik", "new_york"), ("moskva", "moscow"),
    ("vin", "vienna"), ("prag", "prague"), ("varsja", "warsaw"), ("lissabon", "lisbon"), ("athena", "athens"),
    ("brussel", "brussels"), ("dyflinni", "dublin"), ("nuuk", "nuuk"), ("graenland", "nuuk"), ("tokyo", "tokyo"),
    ("peking", "shanghai"), ("kanarieyjar", "canary"), ("tenerife", "canary"), ("alicante", "madrid"),
];

/// Does the zone match what was typed (in English or Icelandic)?
fn zone_matches(zone: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let z = zone.to_lowercase();
    z.contains(needle)
        || CITY_IS.iter().any(|(is, en)| needle.len() >= 3 && is.starts_with(needle) && z.contains(en))
}

/// EigindOS installs for UEFI only (eigindos-install refuses otherwise): say so on the first page.
fn uefi() -> bool {
    std::path::Path::new("/sys/firmware/efi").is_dir()
}

fn tool(name: &str) -> PathBuf {
    find_installer_file(name).unwrap_or_else(|| PathBuf::from(name))
}

fn load_layouts() -> Vec<Layout> {
    let l = find_installer_file("layouts.tsv")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| logic::parse_layouts(&t))
        .unwrap_or_default();
    if l.is_empty() {
        logic::fallback_layouts()
    } else {
        l
    }
}

fn read_trim(p: &str) -> String {
    std::fs::read_to_string(p)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn hardware_name() -> String {
    let virt = std::process::Command::new("systemd-detect-virt")
        .arg("--vm")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    logic::hardware_name(
        &read_trim("/sys/class/dmi/id/sys_vendor"),
        &read_trim("/sys/class/dmi/id/product_name"),
        virt,
    )
}

/// On battery: a battery exists and no mains supply is online.
fn on_battery() -> bool {
    let Ok(rd) = std::fs::read_dir("/sys/class/power_supply") else {
        return false;
    };
    let (mut battery, mut mains, mut mains_online) = (false, false, false);
    for e in rd.flatten() {
        let p = e.path();
        match read_trim(&format!("{}/type", p.display())).as_str() {
            "Battery" => battery = true,
            "Mains" => {
                mains = true;
                if read_trim(&format!("{}/online", p.display())) == "1" {
                    mains_online = true;
                }
            }
            _ => {}
        }
    }
    battery && mains && !mains_online
}

fn apply_keyboard(l: &Layout) {
    let (layout, variant, options) = (
        l.sway_layout(),
        l.sway_variant(),
        l.sway_options().to_string(),
    );
    std::thread::spawn(move || {
        for (k, v) in [
            ("xkb_layout", layout),
            ("xkb_variant", variant),
            ("xkb_options", options),
        ] {
            let _ = std::process::Command::new("swaymsg")
                .args(["input", "type:keyboard", k, &format!("\"{v}\"")])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    });
}

#[derive(Clone, Debug)]
pub struct Ap {
    ssid: String,
    secured: bool,
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            for n in it.by_ref() {
                if n.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn iwctl(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("iwctl").args(args).output().ok()?;
    Some(strip_ansi(&String::from_utf8_lossy(&out.stdout)))
}

/// True when the live system has a default route (cable or Wi-Fi).
fn online() -> bool {
    std::fs::read_to_string("/proc/net/route")
        .map(|t| t.lines().skip(1).any(|l| l.split_whitespace().nth(1) == Some("00000000")))
        .unwrap_or(false)
}

fn wifi_device() -> Option<String> {
    iwctl(&["station", "list"])?
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.contains("---") && !l.contains("Devices in") && !l.starts_with("Name") && !l.contains("No devices"))
        .find_map(|l| l.split_whitespace().next().map(str::to_string))
}

/// Scans with iwd (the live image ships it) and returns the device and the networks, strongest first.
fn wifi_scan() -> Result<(String, Vec<Ap>), String> {
    let dev = wifi_device().ok_or_else(|| "no-device".to_string())?;
    let _ = iwctl(&["station", &dev, "scan"]);
    std::thread::sleep(Duration::from_secs(2));
    let text = iwctl(&["station", &dev, "get-networks"]).ok_or_else(|| "iwctl".to_string())?;
    let mut aps: Vec<Ap> = Vec::new();
    for line in text.lines() {
        let l = line.trim_start().trim_start_matches('>').trim();
        if l.is_empty() || l.contains("---") || l.contains("Available networks") || l.starts_with("Network name") {
            continue;
        }
        let parts: Vec<&str> = l.split("  ").map(str::trim).filter(|p| !p.is_empty()).collect();
        if parts.len() >= 2 && !aps.iter().any(|a| a.ssid == parts[0]) {
            aps.push(Ap { ssid: parts[0].to_string(), secured: parts[1] != "open" });
        }
    }
    Ok((dev, aps))
}

fn wifi_connect(dev: &str, ssid: &str, pass: &str) -> bool {
    let mut args: Vec<&str> = Vec::new();
    if !pass.is_empty() {
        args.extend(["--passphrase", pass]);
    }
    args.extend(["station", dev, "connect", ssid]);
    let _ = iwctl(&args);
    for _ in 0..20 {
        if online() {
            return true;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    false
}

fn scan_disks() -> Result<Vec<Disk>, String> {
    let out = std::process::Command::new(tool("eigindos-disks"))
        .arg("--json")
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    logic::parse_disks(&String::from_utf8_lossy(&out.stdout))
}

/// Tokyo-Night palette as a libcosmic dark theme.
fn tokyo_night() -> cosmic::Theme {
    use cosmic::cosmic_theme::palette::{Srgb, Srgba};
    use cosmic::cosmic_theme::ThemeBuilder;
    let c = |v: [u8; 3]| {
        Srgb::new(
            v[0] as f32 / 255.0,
            v[1] as f32 / 255.0,
            v[2] as f32 / 255.0,
        )
    };
    let a = |v: [u8; 3]| {
        Srgba::new(
            v[0] as f32 / 255.0,
            v[1] as f32 / 255.0,
            v[2] as f32 / 255.0,
            1.0,
        )
    };
    let t = ThemeBuilder::dark()
        .bg_color(a(BG))
        .primary_container_bg(a(CARD))
        .text_tint(c(TEXT))
        .accent(c(ACCENT))
        .destructive(c(RED))
        .success(c(GREEN))
        .warning(c([0xe0, 0xaf, 0x68]))
        .build();
    // libcosmic draws a 1 px window outline in the divider colour: make it the background.
    let t = serde_json::to_value(&t)
        .ok()
        .and_then(|mut v| {
            let base = v.pointer("/background/base")?.clone();
            *v.pointer_mut("/background/divider")? = base;
            serde_json::from_value::<cosmic::cosmic_theme::Theme>(v).ok()
        })
        .unwrap_or(t);
    cosmic::Theme::custom(std::sync::Arc::new(t))
}

// -------------------------------------------------------------------- logo

struct Logo {
    w: u32,
    h: u32,
    mask: Vec<u8>,
}

impl Logo {
    fn load() -> Logo {
        let img = image::load_from_memory_with_format(LOGO_PNG, image::ImageFormat::Png)
            .expect("logo.png")
            .to_rgba8();
        let (w, h) = img.dimensions();
        let opaque = img.pixels().all(|p| p[3] == 255);
        let mask = img
            .pixels()
            .map(|p| {
                if opaque {
                    p[0].max(p[1]).max(p[2])
                } else {
                    p[3]
                }
            })
            .collect();
        Logo { w, h, mask }
    }

    /// Left part (per-mille) painted green, the rest dim.
    fn render(&self, pm: u32) -> widget::image::Handle {
        let cut = (self.w as u64 * pm.min(1000) as u64 / 1000) as u32;
        let mut px = Vec::with_capacity((self.w * self.h * 4) as usize);
        for y in 0..self.h {
            for x in 0..self.w {
                let c = if x < cut { GREEN } else { DIM };
                px.extend_from_slice(&[c[0], c[1], c[2], self.mask[(y * self.w + x) as usize]]);
            }
        }
        widget::image::Handle::from_rgba(self.w, self.h, px)
    }

    fn height_for(&self, width: f32) -> f32 {
        width * self.h as f32 / self.w as f32
    }
}

// --------------------------------------------------------------------- app

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Welcome,
    Network,
    Disk,
    Account,
    Erase,
    Progress,
    Done,
    Failed,
}

impl Page {
    fn name(self) -> &'static str {
        match self {
            Page::Welcome => "welcome",
            Page::Network => "network",
            Page::Disk => "disk",
            Page::Account => "account",
            Page::Erase => "erase",
            Page::Progress => "progress",
            Page::Done => "done",
            Page::Failed => "failed",
        }
    }
    fn step(self) -> Option<usize> {
        match self {
            Page::Welcome => Some(0),
            Page::Network => Some(1),
            Page::Disk => Some(2),
            Page::Account => Some(3),
            Page::Erase => Some(4),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    Noop,
    SetLang(&'static str),
    PickLayout(usize),
    TryInput(String),
    Next,
    Back,
    Enter,
    Esc,
    Disks(u64, Result<Vec<Disk>, String>),
    Move(i32),
    SelectDisk(Disk),
    FullName(String),
    Username(String),
    Password(String),
    Confirm(String),
    TogglePw,
    FocusField(&'static str),
    HostEdit,
    HostInput(String),
    HostDone,
    Autologin(bool),
    Cloud(bool),
    Verified(Result<serde_json::Value, i32>),
    StartInstall,
    Tick,
    Reboot,
    Retry,
    SkipNetwork,
    WifiList(Result<(String, Vec<Ap>), String>),
    WifiPick(String),
    WifiPass(String),
    WifiConnect,
    WifiDone(bool),
    WifiRescan,
    TzEdit,
    TzQuery(String),
    TzPick(String),
    ToggleDetails,
    ToggleBackdrop,
}

pub struct App {
    core: Core,
    page: Page,
    lang: &'static str,
    layouts: Vec<Layout>,
    kb: usize,
    try_text: String,
    /// Time zone chosen by hand; None follows the language and keyboard guess.
    tz: Option<String>,
    tz_edit: bool,
    tz_query: String,
    zones: Vec<String>,
    disks: Option<Result<Vec<Disk>, String>>,
    disk_sel: Option<usize>,
    scan_id: u64,
    scanning: bool,
    battery_low: bool,
    fullname: String,
    username: String,
    username_edited: bool,
    password: String,
    confirm: String,
    show_pw: bool,
    hw: String,
    hostname: String,
    hostname_edited: bool,
    editing_host: bool,
    autologin: bool,
    cloud: bool,
    checking: bool,
    profile: Option<serde_json::Value>,
    issue: i32,
    // install
    child: Option<std::process::Child>,
    events_pos: u64,
    pm: u32,
    label: String,
    phase: String,
    online: bool,
    wifi: Option<Result<Vec<Ap>, String>>,
    wifi_dev: String,
    wifi_sel: Option<String>,
    wifi_pass: String,
    wifi_busy: bool,
    wifi_failed: bool,
    fail_touched: bool,
    fail_log: Vec<String>,
    show_details: bool,
    done_at: Option<Instant>,
    // look
    logo: Logo,
    logo_full: widget::image::Handle,
    logo_progress: widget::image::Handle,
    backdrop: Option<widget::image::Handle>,
    icons: Icons,
    qa: bool,
}

impl App {
    fn id(name: &'static str) -> widget::Id {
        widget::Id::new(name)
    }

    fn timezone(&self) -> String {
        self.tz.clone().unwrap_or_else(|| {
            logic::timezone_for(self.lang, &self.layouts[self.kb].xkb_layout).to_string()
        })
    }

    fn account_valid(&self) -> bool {
        logic::fullname_valid(&self.fullname)
            && logic::username_valid(&self.username)
            && !logic::username_reserved(&self.username)
            && !self.password.is_empty()
            && (if self.cloud { self.fullname.contains('@') } else { self.password == self.confirm && self.password.chars().count() >= MIN_PASSWORD })
            && logic::hostname_valid(&self.hostname)
    }

    fn can_next(&self) -> bool {
        match self.page {
            Page::Welcome => uefi(),
            Page::Network => !self.wifi_busy,
            Page::Disk => self.selected_disk().is_some(),
            Page::Account => self.account_valid() && !self.checking,
            Page::Erase => true,
            _ => false,
        }
    }

    fn wifi_scan_task(&mut self) -> Task<Message> {
        self.wifi_busy = true;
        self.wifi = None;
        cosmic::task::future(async {
            Message::WifiList(tokio::task::spawn_blocking(wifi_scan).await.unwrap_or(Err("scan".into())))
        })
    }

    fn refresh_hostname(&mut self) {
        if !self.hostname_edited {
            self.hostname = logic::make_hostname(&self.username, &self.hw);
        }
    }

    fn selected_disk(&self) -> Option<&Disk> {
        match (&self.disks, self.disk_sel) {
            (Some(Ok(d)), Some(i)) => d.get(i),
            _ => None,
        }
    }

    fn refresh_disks(&mut self) -> Task<Message> {
        self.scanning = true;
        self.scan_id += 1;
        let id = self.scan_id;
        cosmic::task::future(async move {
            Message::Disks(
                id,
                tokio::task::spawn_blocking(scan_disks)
                    .await
                    .unwrap_or_else(|e| Err(e.to_string())),
            )
        })
    }

    fn goto(&mut self, page: Page) -> Task<Message> {
        self.page = page;
        self.write_qa_state();
        match page {
            Page::Network => {
                self.online = online();
                self.wifi_failed = false;
                self.wifi_scan_task()
            }
            Page::Disk => {
                self.battery_low = on_battery();
                self.disks = None;
                self.disk_sel = None;
                self.refresh_disks()
            }
            Page::Account => widget::text_input::focus(Self::id("fullname")),
            Page::Erase => widget::button::focus(Self::id("erase-back")),
            _ => Task::none(),
        }
    }

    fn write_qa_state(&self) {
        if !self.qa {
            return;
        }
        let json =
            serde_json::json!({"page": self.page.name(), "locale": self.lang, "focus": null});
        let _ = std::fs::create_dir_all(RUN_DIR);
        let tmp = format!("{RUN_DIR}/.installer-state.json.tmp");
        if std::fs::write(&tmp, json.to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, format!("{RUN_DIR}/installer-state.json"));
        }
    }

    fn start_install(&mut self) -> Task<Message> {
        if self.page != Page::Erase || !self.account_valid() || self.cloud != self.profile.is_some() {
            return Task::none();
        }
        let Some(target) = self.selected_disk() else {
            return Task::none();
        };
        let hash =
            match sha_crypt::sha512_simple(&self.password, &sha_crypt::Sha512Params::default()) {
                Ok(h) => h,
                Err(e) => {
                    self.fail_log = vec![format!("password hashing failed: {e:?}")];
                    self.fail_touched = false;
                    return self.goto(Page::Failed);
                }
            };
        let answers = Answers {
            version: 1,
            language: self.lang.to_string(),
            keyboard: self.layouts[self.kb].label.clone(),
            timezone: self.timezone(),
            fullname: self.profile.as_ref().and_then(|p| p["name"].as_str())
                .filter(|name| logic::fullname_valid(name))
                .unwrap_or(self.fullname.trim()).to_string(),
            eigind_id: self.profile.clone(),
            username: self.username.clone(),
            password_hash: hash,
            hostname: self.hostname.clone(),
            disk: target.path.clone(),
            disk_identity: target.identity.clone(),
            encrypt: false,
            autologin: self.autologin,
        };
        self.pm = 0;
        self.label.clear();
        self.phase = "prepare".into();
        self.events_pos = 0;
        self.logo_progress = self.logo.render(0);
        match self.spawn_installer(&answers) {
            Ok(c) => self.child = Some(c),
            Err(e) => {
                self.fail_log = vec![e];
                self.fail_touched = false;
                return self.goto(Page::Failed);
            }
        }
        self.goto(Page::Progress)
    }

    fn spawn_installer(&self, a: &Answers) -> Result<std::process::Child, String> {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::create_dir_all(RUN_DIR).map_err(|e| format!("{RUN_DIR}: {e}"))?;
        let answers_path = format!("{RUN_DIR}/answers.json");
        let events_path = format!("{RUN_DIR}/events.jsonl");
        let _ = std::fs::remove_file(&answers_path);
        let _ = std::fs::remove_file(format!("{RUN_DIR}/skip-network"));
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&answers_path)
            .map_err(|e| format!("{answers_path}: {e}"))?;
        f.write_all(
            serde_json::to_string_pretty(a)
                .map_err(|e| e.to_string())?
                .as_bytes(),
        )
        .map_err(|e| e.to_string())?;
        drop(f);
        std::fs::write(&events_path, b"").map_err(|e| format!("{events_path}: {e}"))?;
        std::process::Command::new(tool("eigindos-install"))
            .args(["--answers", &answers_path, "--events", &events_path])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("eigindos-install: {e}"))
    }

    /// Read new event lines; returns a page to go to when finished.
    fn poll_events(&mut self) -> Option<Page> {
        // Observe exit before reading the log. An exit during the read is
        // handled by the next tick after the final write has completed.
        let exit = self
            .child
            .as_mut()
            .and_then(|child| child.try_wait().ok().flatten());
        let old_pm = self.pm;
        let path = format!("{RUN_DIR}/events.jsonl");
        let mut next = None;
        if let Ok(mut f) = std::fs::File::open(&path) {
            if f.seek(SeekFrom::Start(self.events_pos)).is_ok() {
                let mut buf = String::new();
                if f.read_to_string(&mut buf).is_ok() {
                    let (events, used) = logic::parse_events(&buf);
                    self.events_pos += used as u64;
                    for e in events {
                        match e {
                            Event::Progress { pm, label, phase } => {
                                let pm = pm.min(1000).max(self.pm);
                                self.label = label;
                                self.phase = phase;
                                self.pm = pm;
                            }
                            Event::Done => next = Some(Page::Done),
                            Event::Failed {
                                disk_touched, log, ..
                            } => {
                                self.fail_touched = disk_touched;
                                self.fail_log = log;
                                next = Some(Page::Failed);
                            }
                        }
                    }
                }
            }
        }
        if next.is_none() {
            if let Some(status) = exit {
                if status.success() {
                    next = Some(Page::Done);
                } else {
                    self.fail_touched = self.pm > 0;
                    self.fail_log = vec![format!("eigindos-install exited with {status}")];
                    next = Some(Page::Failed);
                }
            } else if old_pm != self.pm {
                self.logo_progress = self.logo.render(self.pm);
            }
        }
        next
    }

    fn phase_text(&self) -> String {
        if self.lang == "en" && !self.label.is_empty() {
            return self.label.clone();
        }
        match self.phase.as_str() {
            "apps" => match logic::parse_count(&self.label) {
                Some((d, t)) => fl!("phase-apps", done = d, total = t),
                None => fl!("phase-apps-plain"),
            },
            "base" => fl!("phase-base"),
            "setup" => fl!("phase-setup"),
            "finish" => fl!("phase-finish"),
            "network" => fl!("phase-network"),
            _ => fl!("phase-prepare"),
        }
    }
}

impl Application for App {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "is.eigindos.Installer";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, _flags: ()) -> (Self, Task<Message>) {
        core.window.show_headerbar = false;
        core.window.show_close = false;
        core.window.show_maximize = false;
        core.window.show_minimize = false;
        // Fullscreen app: no window frame or border of our own.
        core.window.is_maximized = true;
        core.window.sharp_corners = true;
        core.window.border_padding = Some(0);

        let layouts = load_layouts();
        let kb = layouts
            .iter()
            .position(|l| l.label == "Icelandic")
            .unwrap_or(0);
        let hw = hardware_name();
        let logo = Logo::load();
        let logo_full = logo.render(1000);
        let logo_progress = logo.render(0);
        let main_window = core.main_window_id();
        let app = App {
            core,
            page: Page::Welcome,
            lang: "en",
            layouts,
            kb,
            try_text: String::new(),
            tz: None,
            tz_edit: false,
            tz_query: String::new(),
            zones: load_zones(),
            disks: None,
            disk_sel: None,
            scan_id: 0,
            scanning: false,
            battery_low: false,
            fullname: String::new(),
            username: String::new(),
            username_edited: false,
            password: String::new(),
            confirm: String::new(),
            show_pw: false,
            hostname: logic::make_hostname("", &hw),
            hw,
            hostname_edited: false,
            editing_host: false,
            autologin: false,
            cloud: false,
            checking: false,
            profile: None,
            issue: 0,
            child: None,
            events_pos: 0,
            pm: 0,
            label: String::new(),
            phase: String::new(),
            online: online(),
            wifi: None,
            wifi_dev: String::new(),
            wifi_sel: None,
            wifi_pass: String::new(),
            wifi_busy: false,
            wifi_failed: false,
            fail_touched: false,
            fail_log: Vec::new(),
            show_details: false,
            done_at: None,
            logo,
            logo_full,
            logo_progress,
            backdrop: (!graphics::simple()).then(backdrop),
            icons: Icons::new(),
            qa: qa_enabled(),
        };
        if let Some(l) = app.layouts.get(app.kb) {
            apply_keyboard(l);
        }
        app.write_qa_state();
        let fullscreen = match main_window {
            Some(id) => iced::window::set_mode(id, iced::window::Mode::Fullscreen),
            None => Task::none(),
        };
        (
            app,
            Task::batch([fullscreen, cosmic::command::set_theme(tokyo_night())]),
        )
    }

    fn style(&self) -> Option<iced::theme::Style> {
        Some(iced::theme::Style {
            background_color: rgb(BG),
            text_color: rgb(TEXT),
            icon_color: rgb(TEXT),
        })
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        if self.checking && !matches!(&message, Message::Verified(_)) {
            return Task::none();
        }
        match message {
            Message::Cloud(enabled) => {
                self.cloud = enabled;
                self.autologin = false;
                self.show_pw = false;
                self.fullname.clear();
                self.username.clear();
                self.username_edited = false;
                self.password.clear();
                self.confirm.clear();
                self.profile = None;
                self.issue = 0;
                return widget::text_input::focus(Self::id("fullname"));
            }
            Message::Verified(result) => {
                self.checking = false;
                match result {
                    Ok(profile) => {
                        self.profile = Some(profile);
                        self.confirm.clear();
                        self.issue = 0;
                        return self.goto(Page::Erase);
                    }
                    Err(code) => self.issue = code,
                }
            }
            Message::Noop => {}
            Message::ToggleBackdrop => {
                self.backdrop = self.backdrop.is_none().then(backdrop);
                eprintln!("simple graphics {}", self.backdrop.is_none());
            }
            Message::SetLang(l) => {
                self.lang = l;
                localize::set_language(l);
                self.write_qa_state();
            }
            Message::PickLayout(i) => {
                if let Some(l) = self.layouts.get(i) {
                    self.kb = i;
                    apply_keyboard(l);
                    return widget::text_input::focus(Self::id("try"));
                }
            }
            Message::TryInput(s) => self.try_text = s,
            Message::TzEdit => {
                self.tz_edit = !self.tz_edit;
                self.tz_query.clear();
                if self.tz_edit {
                    return widget::text_input::focus(Self::id("tzq"));
                }
            }
            Message::TzQuery(s) => self.tz_query = s,
            Message::TzPick(z) => {
                self.tz = Some(z);
                self.tz_edit = false;
            }
            Message::Next => {
                if self.can_next() {
                    return match self.page {
                        Page::Welcome => self.goto(Page::Network),
                        Page::Network => self.goto(Page::Disk),
                        Page::Disk => self.goto(Page::Account),
                        Page::Account if self.cloud => {
                            self.checking = true;
                            self.profile = None;
                            let payload = serde_json::json!([self.fullname, self.password, self.confirm]);
                            cosmic::task::future(async move {
                                Message::Verified(tokio::task::spawn_blocking(move || verify_id(payload)).await.unwrap_or(Err(1)))
                            })
                        }
                        Page::Account => self.goto(Page::Erase),
                        Page::Erase => self.start_install(),
                        _ => Task::none(),
                    };
                }
            }
            Message::StartInstall => return self.start_install(),
            Message::Back => match self.page {
                Page::Network if !self.wifi_busy => return self.goto(Page::Welcome),
                Page::Disk => return self.goto(Page::Network),
                Page::Account => return self.goto(Page::Disk),
                Page::Erase => return self.goto(Page::Account),
                _ => {}
            },
            Message::Esc => {
                if self.editing_host {
                    self.editing_host = false;
                } else {
                    return self.update(Message::Back);
                }
            }
            Message::Enter => {
                // Erase needs a deliberate click; everything else follows Next.
                if self.page != Page::Erase && self.can_next() {
                    return self.update(Message::Next);
                }
            }
            Message::Disks(id, r) => {
                if self.page == Page::Disk && id == self.scan_id {
                    self.scanning = false;
                    self.disk_sel = match &r {
                        Ok(d) if self.disks.is_none() && d.len() == 1 => Some(0),
                        Ok(d) => self.selected_disk().and_then(|prev| prev.index_in(d)),
                        Err(_) => None,
                    };
                    self.disks = Some(r);
                }
            }
            Message::SelectDisk(target) => {
                if let (Page::Disk, Some(Ok(disks))) = (self.page, &self.disks) {
                    self.disk_sel = target.index_in(disks);
                }
            }
            Message::Move(d) => {
                if let (Page::Disk, Some(Ok(disks))) = (self.page, &self.disks) {
                    let n = disks.len() as i32;
                    if n > 0 {
                        let cur =
                            self.disk_sel
                                .map(|i| i as i32)
                                .unwrap_or(if d > 0 { -1 } else { n });
                        self.disk_sel = Some((cur + d).clamp(0, n - 1) as usize);
                    }
                }
            }
            Message::FullName(s) => {
                self.fullname = s;
                if !self.username_edited {
                    self.username = logic::derive_username(if self.cloud { self.fullname.split('@').next().unwrap_or("") } else { &self.fullname });
                }
                self.refresh_hostname();
            }
            Message::Username(s) => {
                self.username = s
                    .chars()
                    .map(|c| c.to_ascii_lowercase())
                    .filter(|c| {
                        c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_' || *c == '-'
                    })
                    .take(32)
                    .collect();
                self.username_edited = !self.username.is_empty();
                if self.username.is_empty() {
                    self.username = logic::derive_username(if self.cloud { self.fullname.split('@').next().unwrap_or("") } else { &self.fullname });
                }
                self.refresh_hostname();
            }
            Message::Password(s) => self.password = s,
            Message::Confirm(s) => self.confirm = s,
            Message::TogglePw => self.show_pw = !self.show_pw,
            Message::FocusField(f) => {
                if f == "confirm" && self.account_valid() {
                    return self.update(Message::Next);
                }
                return widget::text_input::focus(Self::id(f));
            }
            Message::Autologin(on) => {
                self.autologin = on;
            }
            Message::HostEdit => {
                self.editing_host = true;
                return widget::text_input::focus(Self::id("hostname"));
            }
            Message::HostInput(s) => {
                self.hostname = s
                    .chars()
                    .map(|c| {
                        if c == ' ' || c == '_' {
                            '-'
                        } else {
                            c.to_ascii_lowercase()
                        }
                    })
                    .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-')
                    .take(63)
                    .collect();
                self.hostname_edited = true;
            }
            Message::HostDone => {
                self.hostname = logic::sanitize_hostname(&self.hostname);
                if self.hostname.is_empty() {
                    self.hostname_edited = false;
                    self.refresh_hostname();
                }
                self.editing_host = false;
            }
            Message::Tick => match self.page {
                Page::Network => self.online = online(),
                Page::Disk => {
                    self.battery_low = on_battery();
                    if !self.scanning {
                        return self.refresh_disks();
                    }
                }
                Page::Progress => {
                    if let Some(p) = self.poll_events() {
                        if p == Page::Done {
                            self.done_at = Some(Instant::now());
                        }
                        self.child = None;
                        return self.goto(p);
                    }
                }
                Page::Done => {
                    if self
                        .done_at
                        .map_or(false, |t| t.elapsed().as_secs() >= REBOOT_SECS)
                    {
                        self.done_at = None;
                        return self.update(Message::Reboot);
                    }
                }
                _ => {}
            },
            Message::Reboot => {
                let _ = std::process::Command::new("systemctl")
                    .arg("reboot")
                    .spawn();
            }
            Message::SkipNetwork => {
                // eigindos-install (wait_network) stops waiting when this file exists
                let _ = std::fs::write(format!("{RUN_DIR}/skip-network"), b"");
            }
            Message::WifiRescan => {
                if !self.wifi_busy {
                    return self.wifi_scan_task();
                }
            }
            Message::WifiList(r) => {
                self.wifi_busy = false;
                self.online = online();
                self.wifi = Some(r.map(|(dev, aps)| {
                    self.wifi_dev = dev;
                    aps
                }));
            }
            Message::WifiPick(s) => {
                if !self.wifi_busy {
                    self.wifi_sel = Some(s);
                    self.wifi_pass.clear();
                    self.wifi_failed = false;
                    return widget::text_input::focus(Self::id("wifipass"));
                }
            }
            Message::WifiPass(s) => self.wifi_pass = s,
            Message::WifiConnect => {
                if let (false, Some(ssid)) = (self.wifi_busy, self.wifi_sel.clone()) {
                    self.wifi_busy = true;
                    self.wifi_failed = false;
                    let (dev, pass) = (self.wifi_dev.clone(), self.wifi_pass.clone());
                    return cosmic::task::future(async move {
                        Message::WifiDone(tokio::task::spawn_blocking(move || wifi_connect(&dev, &ssid, &pass)).await.unwrap_or(false))
                    });
                }
            }
            Message::WifiDone(ok) => {
                self.wifi_busy = false;
                self.online = ok || online();
                self.wifi_failed = !self.online;
                if self.online {
                    self.wifi_pass.clear();
                }
            }
            Message::Retry => {
                self.child = None;
                self.show_details = false;
                self.disks = None;
                return self.goto(Page::Disk);
            }
            Message::ToggleDetails => self.show_details = !self.show_details,
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        fn on_event(
            ev: iced::Event,
            status: iced::event::Status,
            _id: iced::window::Id,
        ) -> Option<Message> {
            use iced::keyboard::{key::Named, Event as K, Key};
            // Toggle once on release, even with key repeat or an input focused.
            if let iced::Event::Keyboard(K::KeyReleased {
                key: Key::Named(Named::F8), ..
            }) = &ev
            {
                return Some(Message::ToggleBackdrop);
            }
            if let iced::Event::Keyboard(K::KeyPressed {
                key: Key::Named(n), ..
            }) = ev
            {
                return match n {
                    Named::Escape => Some(Message::Esc),
                    Named::ArrowDown => Some(Message::Move(1)),
                    Named::ArrowUp => Some(Message::Move(-1)),
                    Named::Enter if status == iced::event::Status::Ignored => Some(Message::Enter),
                    _ => None,
                };
            }
            None
        }
        let mut subs = vec![iced::event::listen_with(on_event)];
        let period = match self.page {
            Page::Progress => Some(250),
            Page::Done => Some(500),
            Page::Disk | Page::Network => Some(2000),
            _ => None,
        };
        if let Some(ms) = period {
            subs.push(iced::time::every(Duration::from_millis(ms)).map(|_| Message::Tick));
        }
        Subscription::batch(subs)
    }

    fn view(&self) -> Element<'_, Message> {
        let content: Element<'_, Message> = match self.page {
            Page::Progress | Page::Done | Page::Failed => self.view_hero(),
            _ => self.view_column(),
        };
        let page = widget::container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill);
        // Keep the page at the same tree index on F8, preserving text input focus.
        // The blurred wallpaper does not need per-pixel interpolation.
        let backdrop: Element<'_, Message> = match &self.backdrop {
            Some(image) => widget::image(image.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .filter_method(iced::widget::image::FilterMethod::Nearest)
                .content_fit(iced::ContentFit::Cover)
                .into(),
            None => widget::space::horizontal().height(Length::Fill).into(),
        };
        iced::widget::stack![backdrop, page].into()
    }
}

// ------------------------------------------------------------------- views

fn solid(color: [u8; 3], border: Option<[u8; 3]>, radius: f32) -> theme::Container<'static> {
    theme::Container::custom(move |_| widget::container::Style {
        background: Some(iced::Background::Color(rgb(color))),
        border: iced::Border {
            radius: radius.into(),
            width: if border.is_some() { 2.0 } else { 0.0 },
            color: rgb(border.unwrap_or(color)),
        },
        ..Default::default()
    })
}

fn colored(c: [u8; 3]) -> theme::Text {
    theme::Text::Color(rgb(c))
}

fn svg_handle(body: &str, color: &str) -> widget::icon::Handle {
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='{color}' stroke-width='2.2' stroke-linecap='round' stroke-linejoin='round'>{body}</svg>"
    );
    widget::icon::from_svg_bytes(svg.into_bytes())
}

pub struct Icons {
    check_accent: widget::icon::Handle,
    check_dark: widget::icon::Handle,
    eye: widget::icon::Handle,
    eye_off: widget::icon::Handle,
}

impl Icons {
    fn new() -> Icons {
        let check = "<path d='M4 12.5l5 5L20 6.5'/>";
        let eye = "<path d='M1 12s4-7 11-7 11 7 11 7-4 7-11 7S1 12 1 12z'/><circle cx='12' cy='12' r='3'/>";
        Icons {
            check_accent: svg_handle(check, "#7aa2f7"),
            check_dark: svg_handle(check, "#1a1b26"),
            eye: svg_handle(eye, "#a9b1d6"),
            eye_off: svg_handle(&format!("{eye}<path d='M3 3l18 18'/>"), "#a9b1d6"),
        }
    }
}

impl App {
    fn logo_image(&self, handle: &widget::image::Handle, width: f32) -> Element<'_, Message> {
        widget::image(handle.clone())
            .width(Length::Fixed(width))
            .height(Length::Fixed(self.logo.height_for(width)))
            .filter_method(iced::widget::image::FilterMethod::Nearest)
            .into()
    }

    fn secondary<'a>(&self, s: String, size: f32) -> Element<'a, Message> {
        widget::text(s)
            .size(size)
            .class(colored(SECOND))
            .center()
            .into()
    }

    /// Fixed, vertically centred column: logo + dots, title, content, buttons.
    fn view_column(&self) -> Element<'_, Message> {
        let sp = |h: f32| widget::space::vertical().height(Length::Fixed(h));
        let step = self.page.step().unwrap_or(0);
        let (body, footer) = match self.page {
            Page::Welcome => self.view_welcome(),
            Page::Network => self.view_network(),
            Page::Disk => self.view_disk(),
            Page::Account => self.view_account(),
            _ => self.view_erase(),
        };
        let body_box = widget::container(body)
            .width(Length::Fill)
            .height(Length::Fill);
        widget::column::with_capacity(8)
            .width(Length::Fixed(COLUMN_W))
            .height(Length::Fixed(COLUMN_H))
            .align_x(Alignment::Center)
            .push(self.logo_image(&self.logo_full, 285.0))
            .push(sp(16.0))
            .push(self.dots(step))
            .push(sp(24.0))
            .push(body_box)
            .push(sp(32.0))
            .push(footer)
            .into()
    }

    /// Progress, Done and Failed: the logo sits exactly in the screen centre
    /// (equal fill above and below), text hangs underneath.
    fn view_hero(&self) -> Element<'_, Message> {
        let scale = self.core.scale_factor().max(0.5) as f32;
        let (lw, lh) = (self.logo.w as f32 / scale, self.logo.h as f32 / scale);
        let handle = if self.page == Page::Done {
            &self.logo_full
        } else {
            &self.logo_progress
        };
        let logo = widget::image(handle.clone())
            .width(Length::Fixed(lw))
            .height(Length::Fixed(lh))
            .filter_method(iced::widget::image::FilterMethod::Nearest);

        let below = match self.page {
            Page::Progress => self.hero_progress(),
            Page::Done => self.hero_done(),
            _ => self.hero_failed(),
        };
        widget::column::with_capacity(3)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .push(widget::container(widget::space::vertical()).height(Length::FillPortion(1)))
            .push(logo)
            .push(
                widget::container(below)
                    .padding([32, 0, 0, 0])
                    .width(Length::Fixed(COLUMN_W))
                    .height(Length::FillPortion(1))
                    .center_x(Length::Fixed(COLUMN_W)),
            )
            .into()
    }

    fn hero_progress(&self) -> Element<'_, Message> {
        widget::column::with_capacity(4)
            .spacing(8)
            .align_x(Alignment::Center)
            .width(Length::Fill)
            .push(widget::text(self.phase_text()).size(16).center())
            .push(self.secondary(format!("{}%", self.pm / 10), 13.0))
            .push(widget::space::vertical().height(Length::Fixed(12.0)))
            .push(self.secondary(fl!("keep-plugged"), 14.0))
            .push_maybe((self.phase == "network").then(|| {
                widget::container(
                    widget::button::standard(fl!("continue-offline")).on_press(Message::SkipNetwork),
                )
                .padding([12, 0, 0, 0])
            }))
            .into()
    }

    fn hero_done(&self) -> Element<'_, Message> {
        let left = self
            .done_at
            .map(|t| REBOOT_SECS.saturating_sub(t.elapsed().as_secs()))
            .unwrap_or(0);
        let mut col = widget::column::with_capacity(5)
            .spacing(10)
            .align_x(Alignment::Center)
            .width(Length::Fill)
            .push(widget::text::title2(fl!("done-title")).center())
            .push(self.secondary(fl!("done-body"), 14.0))
            .push(widget::space::vertical().height(Length::Fixed(12.0)))
            .push(widget::button::suggested(fl!("restart-now")).on_press(Message::Reboot));
        if self.done_at.is_some() {
            col = col.push(self.secondary(fl!("restart-countdown", seconds = left), 13.0));
        }
        col.into()
    }

    fn hero_failed(&self) -> Element<'_, Message> {
        let msg = if self.fail_touched {
            fl!("failed-touched")
        } else {
            fl!("failed-untouched")
        };
        let mut col = widget::column::with_capacity(6)
            .spacing(10)
            .align_x(Alignment::Center)
            .width(Length::Fill)
            .push(widget::text::title2(fl!("failed-title")).center())
            .push(self.secondary(msg, 14.0))
            .push(
                widget::button::link(if self.show_details {
                    fl!("hide-details")
                } else {
                    fl!("show-details")
                })
                .on_press(Message::ToggleDetails),
            );
        if self.show_details {
            let mut lines = widget::column::with_capacity(self.fail_log.len().max(1)).spacing(2);
            for l in &self.fail_log {
                lines = lines.push(widget::text::monotext(l.clone()).size(12));
            }
            col = col.push(widget::scrollable(lines).height(Length::Fixed(120.0)));
        }
        col = col
            .push(widget::space::vertical().height(Length::Fixed(8.0)))
            .push(
                widget::row::with_capacity(2)
                    .spacing(12)
                    .push(widget::button::standard(fl!("restart")).on_press(Message::Reboot))
                    .push(widget::button::suggested(fl!("try-again")).on_press(Message::Retry)),
            );
        col.into()
    }

    fn dots(&self, current: usize) -> Element<'_, Message> {
        let mut row = widget::row::with_capacity(4)
            .spacing(10)
            .align_y(Alignment::Center);
        for i in 0..5 {
            let color = if i == current { GREEN } else { DIM };
            row = row.push(
                widget::container(widget::space::horizontal())
                    .width(Length::Fixed(8.0))
                    .height(Length::Fixed(8.0))
                    .class(solid(color, None, 4.0)),
            );
        }
        row.into()
    }

    fn footer<'a>(
        &self,
        secondary: Option<Element<'a, Message>>,
        primary: Option<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        widget::row::with_capacity(3)
            .width(Length::Fill)
            .align_y(Alignment::Center)
            .push_maybe(secondary)
            .push(widget::space::horizontal())
            .push_maybe(primary)
            .into()
    }

    fn next_button(&self) -> Element<'_, Message> {
        let mut b = widget::button::suggested(fl!("next"));
        if self.can_next() {
            b = b.on_press(Message::Next);
        }
        b.into()
    }

    fn back_button(&self) -> Element<'_, Message> {
        widget::button::standard(fl!("back"))
            .on_press(Message::Back)
            .into()
    }

    fn title<'a>(&self, s: String) -> Element<'a, Message> {
        widget::text::title2(s).center().width(Length::Fill).into()
    }

    fn label<'a>(&self, s: String) -> Element<'a, Message> {
        widget::text(s).size(12).class(colored(SECOND)).into()
    }

    fn view_welcome(&self) -> (Element<'_, Message>, Element<'_, Message>) {
        let lang_btn = |code: &'static str, name: &'static str| -> Element<'_, Message> {
            let b = if self.lang == code {
                widget::button::suggested(name)
            } else {
                widget::button::standard(name)
            };
            b.on_press(Message::SetLang(code))
                .width(Length::Fill)
                .into()
        };
        let langs = widget::row::with_capacity(2)
            .spacing(8)
            .push(lang_btn("en", "English"))
            .push(lang_btn("is", "Íslenska"));

        let mut list = widget::column::with_capacity(self.layouts.len())
            .spacing(4)
            .width(Length::Fill);
        for (i, l) in self.layouts.iter().enumerate() {
            let sel = i == self.kb;
            let name = if self.lang == "is" {
                logic::layout_name_is(&l.label)
                    .unwrap_or(&l.label)
                    .to_string()
            } else {
                l.label.clone()
            };
            let mut row = widget::row::with_capacity(2)
                .align_y(Alignment::Center)
                .push(
                    widget::text(name)
                        .class(colored(if sel { BG } else { TEXT }))
                        .width(Length::Fill),
                );
            if sel {
                row = row.push(widget::icon(self.icons.check_dark.clone()).size(16));
            }
            let card = widget::container(row)
                .padding([9, 12])
                .width(Length::Fill)
                .class(solid(if sel { ACCENT } else { CARD }, None, 8.0));
            list = list.push(widget::mouse_area(card).on_press(Message::PickLayout(i)));
        }

        // the time zone follows the language and keyboard; "Change" swaps the keyboard list for a searchable zone list
        let current = self.timezone();
        let needle = fold(&self.tz_query);
        let mut zones = widget::column::with_capacity(64).spacing(4).width(Length::Fill);
        if self.tz_edit {
            for z in self.zones.iter().filter(|z| zone_matches(z, &needle)).take(80) {
                let sel = *z == current;
                let card = widget::container(
                    widget::text(z.replace('_', " ")).class(colored(if sel { BG } else { TEXT })).width(Length::Fill),
                )
                .padding([9, 12])
                .width(Length::Fill)
                .class(solid(if sel { ACCENT } else { CARD }, None, 8.0));
                zones = zones.push(widget::mouse_area(card).on_press(Message::TzPick(z.clone())));
            }
        }
        let probe: Element<'_, Message> = if self.tz_edit {
            widget::text_input(fl!("tz-search"), &self.tz_query)
                .id(Self::id("tzq"))
                .on_input(Message::TzQuery)
                .into()
        } else {
            widget::text_input(fl!("try-keyboard"), &self.try_text)
                .id(Self::id("try"))
                .on_input(Message::TryInput)
                .on_submit(|_| Message::Enter)
                .into()
        };

        let body = widget::column::with_capacity(10)
            .spacing(8)
            .push(self.title(fl!("welcome-title")))
            .push_maybe((!uefi()).then(|| self.banner(fl!("needs-uefi"))))
            .push(widget::space::vertical().height(Length::Fixed(6.0)))
            .push(self.label(fl!("language")))
            .push(langs)
            .push(widget::space::vertical().height(Length::Fixed(6.0)))
            .push(self.label(if self.tz_edit { fl!("time-zone-label") } else { fl!("keyboard") }))
            .push(widget::scrollable(if self.tz_edit { zones } else { list }).height(Length::Fixed(if uefi() { 206.0 } else { 110.0 })))
            .push(probe)
            .push(
                widget::row::with_capacity(2)
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .push(
                        widget::text(fl!("time-zone", zone = self.timezone().replace('_', " ")))
                            .size(14)
                            .class(colored(SECOND)),
                    )
                    .push(
                        widget::button::link(if self.tz_edit { fl!("done-editing") } else { fl!("change") })
                            .on_press(Message::TzEdit),
                    ),
            );
        let toggle = widget::button::link(if self.backdrop.is_some() {
            fl!("simple-graphics")
        } else {
            fl!("show-wallpaper")
        }).on_press(Message::ToggleBackdrop);
        (body.into(), self.footer(Some(toggle.into()), Some(self.next_button())))
    }

    fn view_network(&self) -> (Element<'_, Message>, Element<'_, Message>) {
        let mut body = widget::column::with_capacity(8).spacing(10);
        body = body.push(self.title(fl!("network-title")));
        body = body.push(widget::text(if self.online { fl!("network-connected") } else { fl!("network-none") })
            .class(colored(if self.online { GREEN } else { SECOND }))
            .width(Length::Fill)
            .center());
        match &self.wifi {
            None => body = body.push(self.secondary(fl!("wifi-scanning"), 14.0)),
            Some(Err(_)) => body = body.push(self.secondary(fl!("wifi-none"), 14.0)),
            Some(Ok(aps)) => {
                let mut list = widget::column::with_capacity(aps.len()).spacing(6);
                for a in aps {
                    let sel = self.wifi_sel.as_deref() == Some(a.ssid.as_str());
                    let name = if a.secured { format!("{} 🔒", a.ssid) } else { a.ssid.clone() };
                    let mut row = widget::row::with_capacity(2).align_y(Alignment::Center).push(widget::text(name).width(Length::Fill));
                    if sel {
                        row = row.push(widget::icon(self.icons.check_accent.clone()).size(20));
                    }
                    let card = widget::container(row).padding(12).width(Length::Fill).class(solid(
                        if sel { CARD_SEL } else { CARD },
                        if sel { Some(ACCENT) } else { None },
                        12.0,
                    ));
                    list = list.push(widget::mouse_area(card).on_press(Message::WifiPick(a.ssid.clone())));
                }
                body = body.push(widget::scrollable(list).height(Length::Fill));
            }
        }
        if let Some(Ok(aps)) = &self.wifi {
            if let Some(ap) = aps.iter().find(|a| Some(a.ssid.as_str()) == self.wifi_sel.as_deref()) {
                if ap.secured {
                    body = body.push(
                        widget::text_input(fl!("wifi-password"), &self.wifi_pass)
                            .id(Self::id("wifipass"))
                            .password()
                            .on_input(Message::WifiPass)
                            .on_submit(|_| Message::WifiConnect),
                    );
                }
                let mut b = widget::button::suggested(if self.wifi_busy { fl!("wifi-connecting") } else { fl!("wifi-connect") });
                if !self.wifi_busy && (!ap.secured || !self.wifi_pass.is_empty()) {
                    b = b.on_press(Message::WifiConnect);
                }
                body = body.push(b);
            }
        }
        if self.wifi_failed {
            body = body.push(self.banner(fl!("wifi-failed")));
        }
        body = body.push(
            widget::row::with_capacity(2)
                .spacing(8)
                .align_y(Alignment::Center)
                .push(self.secondary(fl!("network-skip-hint"), 12.0))
                .push(widget::button::link(fl!("wifi-rescan")).on_press(Message::WifiRescan)),
        );
        (body.into(), self.footer(Some(self.back_button()), Some(self.next_button())))
    }

    fn view_disk(&self) -> (Element<'_, Message>, Element<'_, Message>) {
        let mut body = widget::column::with_capacity(8).spacing(10);
        body = body.push(self.title(fl!("disk-title")));

        if self.battery_low {
            body = body.push(self.banner(fl!("battery-warning")));
        }
        match &self.disks {
            None => body = body.push(widget::text::body(fl!("scanning"))),
            Some(Err(e)) => {
                body = body
                    .push(widget::text::body(fl!("disk-error")))
                    .push(widget::text::caption(e.clone()))
            }
            Some(Ok(disks)) => {
                if disks.is_empty() {
                    body = body.push(widget::text::body(fl!("no-disks")));
                }
                let mut list = widget::column::with_capacity(disks.len()).spacing(10);
                for (i, d) in disks.iter().enumerate() {
                    let sel = self.disk_sel == Some(i);
                    let sub = match d.contents.as_str() {
                        "Empty" => fl!("disk-empty", size = d.size.clone()),
                        "Data" => fl!("disk-data", size = d.size.clone()),
                        "" => fl!("disk-plain", size = d.size.clone()),
                        c => fl!(
                            "disk-contains",
                            size = d.size.clone(),
                            contents = c.to_string()
                        ),
                    };
                    let text = widget::column::with_capacity(2)
                        .spacing(2)
                        .push(widget::text(d.display_model()).font(cosmic::font::bold()))
                        .push(
                            widget::text(format!("{sub} · {}", d.location()))
                                .size(13)
                                .class(colored(SECOND)),
                        )
                        .width(Length::Fill);
                    let mut row = widget::row::with_capacity(2)
                        .align_y(Alignment::Center)
                        .push(text);
                    if sel {
                        row = row.push(widget::icon(self.icons.check_accent.clone()).size(20));
                    }
                    let card = widget::container(row)
                        .padding(16)
                        .width(Length::Fill)
                        .class(solid(
                            if sel { CARD_SEL } else { CARD },
                            if sel { Some(ACCENT) } else { None },
                            12.0,
                        ));
                    list = list
                        .push(widget::mouse_area(card).on_press(Message::SelectDisk(d.clone())));
                }
                body = body.push(widget::scrollable(list).height(Length::Fill));
                if disks.iter().any(|d| d.vmd) {
                    body = body.push(self.secondary(fl!("vmd-notice"), 12.0));
                }
            }
        }
        (
            body.into(),
            self.footer(Some(self.back_button()), Some(self.next_button())),
        )
    }

    fn banner<'a>(&self, text: String) -> Element<'a, Message> {
        widget::container(widget::text::body(text))
            .padding(12)
            .width(Length::Fill)
            .class(theme::Container::custom(|_| widget::container::Style {
                background: Some(iced::Background::Color(iced::Color::from_rgb8(
                    0x3b, 0x33, 0x2a,
                ))),
                border: iced::Border {
                    radius: 8.0.into(),
                    width: 1.0,
                    color: iced::Color::from_rgb8(0xe0, 0xaf, 0x68),
                },
                ..Default::default()
            }))
            .into()
    }

    fn view_account(&self) -> (Element<'_, Message>, Element<'_, Message>) {
        fn field<'a>(
            label: Element<'a, Message>,
            input: Element<'a, Message>,
        ) -> Element<'a, Message> {
            widget::column::with_capacity(2)
                .spacing(4)
                .push(label)
                .push(input)
                .into()
        }
        let mismatch = !self.confirm.is_empty() && self.confirm != self.password;

        let name = widget::text_input("", &self.fullname)
            .id(Self::id("fullname"))
            .on_input(Message::FullName)
            .on_submit(|_| Message::FocusField("username"));
        let user = widget::text_input("", &self.username)
            .id(Self::id("username"))
            .on_input(Message::Username)
            .on_submit(|_| Message::FocusField("password"));
        // Own password inputs: no leading lock icon (it left a blank gap).
        let eye = widget::button::custom(
            widget::icon(if self.show_pw {
                self.icons.eye_off.clone()
            } else {
                self.icons.eye.clone()
            })
            .size(16),
        )
        .class(theme::Button::Icon)
        .padding(2)
        .on_press(Message::TogglePw);
        let mut pass = widget::text_input("", &self.password)
            .id(Self::id("password"))
            .on_input(Message::Password)
            .on_submit(|_| Message::FocusField("confirm"))
            .trailing_icon(eye.into());
        let mut conf = widget::text_input("", &self.confirm)
            .id(Self::id("confirm"))
            .on_input(Message::Confirm)
            .on_submit(|_| Message::FocusField("confirm"));
        if !self.show_pw {
            pass = pass.password();
            conf = conf.password();
        }

        let host: Option<Element<'_, Message>> = if self.editing_host {
            Some(
                widget::row::with_capacity(2)
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(
                        widget::text_input("", &self.hostname)
                            .id(Self::id("hostname"))
                            .on_input(Message::HostInput)
                            .on_submit(|_| Message::HostDone),
                    )
                    .push(widget::button::standard(fl!("done-editing")).on_press(Message::HostDone))
                    .into(),
            )
        } else if !self.username.is_empty() {
            Some(
                widget::row::with_capacity(2)
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .push(
                        widget::text(fl!("computer-name", name = self.hostname.clone()))
                            .size(14)
                            .class(colored(SECOND)),
                    )
                    .push(widget::button::link(fl!("change")).on_press(Message::HostEdit))
                    .into(),
            )
        } else {
            None
        };

        let mut body = widget::column::with_capacity(8)
            .spacing(14)
            .push(self.title(fl!("account-title")))
            .push(widget::row::with_capacity(3).align_y(Alignment::Center)
                .push(widget::text(fl!("cloud-signin")).size(15))
                .push(widget::space::horizontal())
                .push(widget::toggler(self.cloud).on_toggle(Message::Cloud)))
            .push(field(self.label(if self.cloud { fl!("cloud-email") } else { fl!("full-name") }), name.into()))
            .push(field(self.label(fl!("username")), user.into()))
            .push(field(self.label(fl!("password")), pass.into()));
        if !self.cloud {
            body = body.push(field(self.label(fl!("confirm-password")), conf.into()));
        } else if self.issue == 3 || !self.confirm.is_empty() {
            body = body.push(field(self.label(fl!("cloud-code")), conf.into()));
        }
        if !self.fullname.is_empty() && !logic::fullname_valid(&self.fullname) {
            body = body.push(
                widget::text::caption(fl!("invalid-full-name")).class(theme::Text::Color(rgb(RED))),
            );
        }
        if logic::username_reserved(&self.username) {
            body = body.push(
                widget::text::caption(fl!("username-reserved")).class(theme::Text::Color(rgb(RED))),
            );
        }
        if !self.cloud && !self.password.is_empty() && self.password.chars().count() < MIN_PASSWORD {
            body = body.push(
                widget::text::caption(fl!("password-short", min = MIN_PASSWORD)).class(theme::Text::Color(rgb(RED))),
            );
        }
        if mismatch && !self.cloud {
            body = body.push(
                widget::text::caption(fl!("passwords-mismatch"))
                    .class(theme::Text::Color(rgb(RED))),
            );
        }
        body = body.push_maybe(host);
        let autologin = widget::row::with_capacity(3)
            .spacing(12)
            .align_y(Alignment::Center)
            .push(
                widget::column::with_capacity(2)
                    .spacing(2)
                    .push(widget::text(fl!("autologin")).size(14))
                    .push(widget::text::caption(fl!("autologin-hint")).class(colored(SECOND))),
            )
            .push(widget::space::horizontal())
            .push(widget::toggler(self.autologin).on_toggle(Message::Autologin));
        if self.cloud {
            let hint = match (self.checking, self.issue) {
                (true, _) => fl!("cloud-check"),
                (_, 0 | 3) => fl!("cloud-hint"),
                (_, 2) => fl!("cloud-offline"),
                _ => fl!("cloud-error"),
            };
            body = body.push(widget::text::caption(hint));
        } else {
            body = body.push(autologin);
        }
        (
            body.into(),
            self.footer(Some(self.back_button()), Some(self.next_button())),
        )
    }

    fn view_erase(&self) -> (Element<'_, Message>, Element<'_, Message>) {
        let sentence = match self.selected_disk() {
            Some(d) => {
                let (disk, size) = (d.short_model(), d.size.clone());
                match d.contents.as_str() {
                    "" | "Empty" | "Data" => fl!("erase-sentence-plain", disk = disk, size = size),
                    c => fl!(
                        "erase-sentence",
                        disk = disk,
                        size = size,
                        contents = c.to_string()
                    ),
                }
            }
            None => String::new(),
        };
        let body = widget::column::with_capacity(3)
            .spacing(20)
            .push(self.title(fl!("erase-title")))
            .push(widget::text::title4(sentence).center().width(Length::Fill))
            .push_maybe(
                self.selected_disk()
                    .map(|d| widget::text(d.location()).center().width(Length::Fill)),
            );
        let back = widget::button::standard(fl!("back"))
            .id(Self::id("erase-back"))
            .on_press(Message::Back);
        let erase =
            widget::button::destructive(fl!("erase-and-install")).on_press(Message::StartInstall);
        (
            body.into(),
            self.footer(Some(back.into()), Some(erase.into())),
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn window_outline_matches_background() {
        let t = super::tokyo_night();
        let c = t.cosmic();
        assert_eq!(c.bg_divider(), c.bg_color());
    }
}

/// The live helper returns public account fields only. Keep secrets out of argv and logs.
fn verify_id(payload: serde_json::Value) -> Result<serde_json::Value, i32> {
    use std::process::{Command, Stdio};
    let mut child = Command::new("/usr/bin/python").arg("-I")
        .arg(tool("eigind-id.py")).arg("verify")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().map_err(|_| 1)?;
    let pipe = child.stdin.take().ok_or(1)?;
    serde_json::to_writer(pipe, &payload).map_err(|_| 1)?;
    let out = child.wait_with_output().map_err(|_| 1)?;
    if !out.status.success() { return Err(out.status.code().unwrap_or(1)); }
    serde_json::from_slice(&out.stdout).map_err(|_| 1)
}
