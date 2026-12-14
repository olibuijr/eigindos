use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily,
    FontId, Galley, Layout, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder,
};

const BG: Color32 = Color32::from_rgb(0x1b, 0x1b, 0x1f);
const CARD: Color32 = Color32::from_rgb(0x26, 0x26, 0x2b);
const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xea);
const SECONDARY: Color32 = Color32::from_rgb(0x9a, 0x9a, 0xa5);
const ACCENT: Color32 = Color32::from_rgb(0x5f, 0xaf, 0xff);
const CAP_FILL: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x42);
const CAP_STROKE: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x55);
const ON_ACCENT: Color32 = Color32::from_rgb(0x0f, 0x16, 0x1f);

const PLUS_W: f32 = 18.0;
const CAP_GAP: f32 = 4.0;
const MAX_CONTENT_W: f32 = 1240.0;

#[derive(Clone, Copy, PartialEq)]
enum Lang {
    En,
    Is,
}

impl Lang {
    fn detect() -> Lang {
        for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(v) = std::env::var(var) {
                if v.to_lowercase().starts_with("is") {
                    return Lang::Is;
                }
            }
        }
        Lang::En
    }
    fn t(self, en: &'static str, is: &'static str) -> &'static str {
        if self == Lang::Is { is } else { en }
    }
}

/// A row: key groups, English description, Icelandic description.
/// Groups are joined with "+", keys inside one group are separated by spaces
/// and drawn next to each other without a plus.
type Row = (&'static [&'static str], &'static str, &'static str);

struct Card {
    title: (&'static str, &'static str),
    rows: &'static [Row],
}

/// The five shortcuts shown by default.
const FIVE: &[Row] = &[
    (&["Super"], "Search apps and files", "Leita að forritum og skrám"),
    (&["Super", "A"], "All apps", "Öll forrit"),
    (&["Alt", "Tab"], "Switch windows", "Skipta á milli glugga"),
    (&["Super", "Q"], "Close window", "Loka glugga"),
    (&["Super", "Space"], "Switch keyboard layout", "Skipta um lyklaborð"),
];

const ESSENTIALS: Card = Card {
    title: ("Essentials", "Nauðsynlegt"),
    rows: &[
        (&["Super"], "Search apps and files", "Leita að forritum og skrám"),
        (&["Super", "A"], "All apps", "Öll forrit"),
        (&["Super", "W"], "Workspaces overview", "Yfirlit vinnusvæða"),
        (&["Alt", "Tab"], "Switch windows", "Skipta á milli glugga"),
        (&["Super", "Q"], "Close window", "Loka glugga"),
        (&["Super", "Esc"], "Lock screen", "Læsa skjánum"),
        (&["Super", "Shift", "Esc"], "Log out", "Skrá út"),
    ],
};

const APPS: Card = Card {
    title: ("Apps", "Forrit"),
    rows: &[
        (&["Super", "T"], "Terminal", "Skjáhermir"),
        (&["Super", "B"], "Web browser", "Vafri"),
        (&["Super", "F"], "Files (home folder)", "Skrár (heimamappa)"),
        (&["Print"], "Screenshot", "Skjáskot"),
    ],
};

const WINDOWS: Card = Card {
    title: ("Windows", "Gluggar"),
    rows: &[
        (&["Super", "M"], "Maximize", "Hámarka"),
        (&["Super", "F11"], "Fullscreen", "Allur skjárinn"),
        (&["Super", "← → ↑ ↓"], "Move focus", "Færa fókus"),
        (&["Super", "Shift", "← → ↑ ↓"], "Move window", "Færa glugga"),
        (&["Super", "G"], "Float or tile a window", "Fljótandi eða flísalagður gluggi"),
        (&["Super", "Y"], "Turn tiling on or off", "Kveikja/slökkva á flísalögn"),
        (&["Super", "R"], "Resize window", "Breyta stærð glugga"),
    ],
};

const WORKSPACES: Card = Card {
    title: ("Workspaces", "Vinnusvæði"),
    rows: &[
        (&["Super", "1–9"], "Go to workspace", "Fara á vinnusvæði"),
        (&["Super", "Shift", "1–9"], "Move window to workspace", "Færa glugga á vinnusvæði"),
        (&["Super", "Ctrl", "← →"], "Previous or next workspace", "Fyrra eða næsta vinnusvæði"),
        (&["Super", "0"], "Last workspace", "Síðasta vinnusvæði"),
    ],
};

const MORE: Card = Card {
    title: ("Keyboard and more", "Lyklaborð og fleira"),
    rows: &[
        (&["Super", "Space"], "Switch keyboard layout", "Skipta um lyklaborð"),
        (&["Super", "="], "Zoom in", "Þysja að"),
        (&["Super", "-"], "Zoom out", "Þysja frá"),
        (&["Super", "Alt", "S"], "Screen reader", "Skjálesari"),
    ],
};

const COMPACT_SIZE: [f32; 2] = [760.0, 620.0];
const EXPANDED_SIZE: [f32; 2] = [1260.0, 860.0];
const EXPANDED_MIN: [f32; 2] = [760.0, 860.0];

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

fn marker_path() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => {
            let home = std::env::var_os("HOME").filter(|v| !v.is_empty())?;
            PathBuf::from(home).join(".config")
        }
    };
    Some(base.join("eigindos").join("shortcuts-guide-seen"))
}

fn read_font(path: &str) -> Option<Vec<u8>> {
    std::fs::read(path).ok().filter(|b| !b.is_empty())
}

fn setup_fonts(ctx: &egui::Context) {
    let candidates = [
        (
            "/usr/share/fonts/TTF/OpenSans-Regular.ttf",
            "/usr/share/fonts/TTF/OpenSans-Bold.ttf",
        ),
        (
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-Bold.ttf",
        ),
    ];

    let mut fonts = FontDefinitions::default();
    let base: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut bold_family = base.clone();

    for (reg_path, bold_path) in candidates {
        if let (Some(reg), Some(bld)) = (read_font(reg_path), read_font(bold_path)) {
            fonts
                .font_data
                .insert("ui-regular".to_owned(), Arc::new(FontData::from_owned(reg)));
            fonts
                .font_data
                .insert("ui-bold".to_owned(), Arc::new(FontData::from_owned(bld)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "ui-regular".to_owned());
            bold_family.insert(0, "ui-bold".to_owned());
            break;
        }
    }

    // Arrow glyphs (← → ↑ ↓) are missing from Open Sans and Noto Sans: fall back to Noto Sans Symbols.
    if let Some(sym) = read_font("/usr/share/fonts/noto/NotoSansSymbols-Bold.ttf") {
        fonts.font_data.insert("symbols".to_owned(), Arc::new(FontData::from_owned(sym)));
        fonts.families.entry(FontFamily::Proportional).or_default().push("symbols".to_owned());
        bold_family.push("symbols".to_owned());
    }

    // Always register the "bold" family so FontFamily::Name("bold") never panics.
    fonts
        .families
        .insert(FontFamily::Name("bold".into()), bold_family);
    ctx.set_fonts(fonts);
}

struct App {
    lang: Lang,
    expanded: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = BG;
        visuals.extreme_bg_color = BG;
        visuals.override_text_color = Some(TEXT);
        cc.egui_ctx.set_visuals(visuals);
        App { lang: Lang::detect(), expanded: false }
    }
}

/// Draws one row: description on the left (wrapped), key caps right-aligned.
/// `big` selects the large, calm sizing used for the five essentials.
fn key_row(ui: &mut Ui, lang: Lang, keys: &[&str], desc: &str, big: bool) {
    let (cap_font, desc_font, plus_w, plus_font, pad_w, min_w, pad_h, gap_y) = if big {
        (21.0, 21.0, 30.0, 18.0, 28.0, 46.0, 18.0, 14.0)
    } else {
        (13.5, 14.5, PLUS_W, 13.0, 16.0, 28.0, 8.0, 4.0)
    };
    let avail = ui.available_width();

    // Lay out all key caps first so we know their total width.
    let groups: Vec<Vec<Arc<Galley>>> = keys
        .iter()
        .map(|g| {
            g.split_whitespace()
                .map(|k| {
                    let label = if lang == Lang::Is && k == "Space" { "Bil" } else { k };
                    ui.painter().layout_no_wrap(label.to_string(), bold(cap_font), TEXT)
                })
                .collect()
        })
        .collect();

    let cap_w = |g: &Arc<Galley>| (g.size().x + pad_w).max(min_w);
    let mut kw = 0.0_f32;
    let mut cap_h = 0.0_f32;
    for (gi, group) in groups.iter().enumerate() {
        if gi > 0 {
            kw += plus_w;
        }
        for (ci, cap) in group.iter().enumerate() {
            if ci > 0 {
                kw += CAP_GAP;
            }
            kw += cap_w(cap);
            cap_h = cap_h.max(cap.size().y + pad_h);
        }
    }

    let dw = (avail - kw - 16.0).max(80.0);
    let desc_galley = ui
        .painter()
        .layout(desc.to_string(), FontId::proportional(desc_font), TEXT, dw);
    let row_h = desc_galley.size().y.max(cap_h) + gap_y;

    let (rect, _) = ui.allocate_exact_size(vec2(avail, row_h), Sense::hover());
    let painter = ui.painter();
    let cy = rect.center().y;

    painter.galley(
        pos2(rect.left(), cy - desc_galley.size().y / 2.0),
        desc_galley,
        TEXT,
    );

    let mut x = rect.right() - kw;
    for (gi, group) in groups.iter().enumerate() {
        if gi > 0 {
            painter.text(
                pos2(x + plus_w / 2.0, cy),
                Align2::CENTER_CENTER,
                "+",
                FontId::proportional(plus_font),
                SECONDARY,
            );
            x += plus_w;
        }
        for (ci, cap) in group.iter().enumerate() {
            if ci > 0 {
                x += CAP_GAP;
            }
            let w = cap_w(cap);
            let r = Rect::from_center_size(pos2(x + w / 2.0, cy), vec2(w, cap_h));
            painter.rect(
                r,
                CornerRadius::same(if big { 9 } else { 6 }),
                CAP_FILL,
                Stroke::new(1.0, CAP_STROKE),
                StrokeKind::Inside,
            );
            painter.galley(r.center() - cap.size() / 2.0, cap.clone(), TEXT);
            x += w;
        }
    }
}

fn card(ui: &mut Ui, lang: Lang, c: &Card) {
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(lang.t(c.title.0, c.title.1)).font(bold(17.0)).color(TEXT));
            ui.add_space(6.0);
            for (keys, en, is) in c.rows {
                key_row(ui, lang, keys, lang.t(en, is), false);
            }
        });
}

fn content(ui: &mut Ui, ctx: &egui::Context, lang: Lang, expanded: &mut bool) {
    ui.spacing_mut().item_spacing = vec2(14.0, 12.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label(RichText::new(lang.t("Welcome to ", "Velkomin í ")).font(bold(28.0)).color(TEXT));
        ui.label(RichText::new("EigindOS").font(bold(28.0)).color(ACCENT));
    });
    ui.label(
        RichText::new(lang.t(
            "A few keyboard shortcuts to get you started. The Super key is the one with the logo, between Ctrl and Alt.",
            "Nokkrir flýtilyklar til að koma þér af stað. Super-hnappurinn er sá með merkinu, á milli Ctrl og Alt.",
        ))
        .size(15.0)
        .color(SECONDARY),
    );
    ui.add_space(4.0);

    if !*expanded {
        egui::Frame::new()
            .fill(CARD)
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(24, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (keys, en, is) in FIVE {
                    key_row(ui, lang, keys, lang.t(en, is), true);
                }
            });
    } else if ui.available_width() >= 1100.0 {
        ui.columns(3, |cols| {
            card(&mut cols[0], lang, &ESSENTIALS);
            card(&mut cols[0], lang, &APPS);
            card(&mut cols[1], lang, &WINDOWS);
            card(&mut cols[1], lang, &WORKSPACES);
            card(&mut cols[2], lang, &MORE);
        });
    } else if ui.available_width() >= 812.0 {
        ui.columns(2, |cols| {
            card(&mut cols[0], lang, &ESSENTIALS);
            card(&mut cols[0], lang, &APPS);
            card(&mut cols[0], lang, &MORE);
            card(&mut cols[1], lang, &WINDOWS);
            card(&mut cols[1], lang, &WORKSPACES);
        });
    } else {
        for c in [&ESSENTIALS, &APPS, &WINDOWS, &WORKSPACES, &MORE] {
            card(ui, lang, c);
        }
    }

    ui.add_space(2.0);
    ui.vertical_centered(|ui| {
        let label = if *expanded {
            lang.t("Fewer", "Færri")
        } else {
            lang.t("Show all shortcuts", "Sýna alla flýtilykla")
        };
        let btn = egui::Button::new(RichText::new(label).size(15.0).color(SECONDARY)).frame(false);
        let resp = ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            ui.painter().line_segment(
                [resp.rect.left_bottom(), resp.rect.right_bottom()],
                Stroke::new(1.0, SECONDARY),
            );
        }
        if resp.clicked() {
            *expanded = !*expanded;
            let (size, min) = if *expanded {
                (EXPANDED_SIZE, EXPANDED_MIN)
            } else {
                (COMPACT_SIZE, COMPACT_SIZE)
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(min[0], min[1])));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(size[0], size[1])));
        }
    });

    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(lang.t(
                "Open this guide again any time: Applications → Keyboard Shortcuts.",
                "Opnaðu þessa leiðsögn aftur hvenær sem er: Forrit → Flýtilyklar.",
            ))
            .size(14.0)
            .color(SECONDARY),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = egui::Button::new(RichText::new(lang.t("Got it", "Ég skil")).font(bold(15.0)).color(ON_ACCENT))
                .fill(ACCENT)
                .corner_radius(CornerRadius::same(8))
                .min_size(vec2(110.0, 36.0));
            if ui.add(button).clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    });
    ui.add_space(8.0);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        let frame = egui::Frame::new()
            .fill(BG)
            .inner_margin(Margin::symmetric(24, 20));
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // Center a column of at most MAX_CONTENT_W.
                    let avail = ui.available_width();
                    let w = avail.min(MAX_CONTENT_W);
                    let origin = ui.cursor().min;
                    let rect = Rect::from_min_size(
                        pos2(origin.x + (avail - w) / 2.0, origin.y),
                        vec2(w, 1.0e6),
                    );
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(rect)
                            .layout(Layout::top_down(Align::Min)),
                        |ui| content(ui, ctx, self.lang, &mut self.expanded),
                    );
                });
        });
    }
}

fn main() -> eframe::Result {
    let first_login = std::env::args().skip(1).any(|a| a == "--first-login");

    if first_login {
        if let Some(marker) = marker_path() {
            if marker.exists() {
                return Ok(());
            }
            // Create the marker right away so a crash never shows the guide forever.
            if let Some(parent) = marker.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&marker, b"seen\n");
        }
    }

    // One window at a time: hold an exclusive lock for the life of the process.
    let lock_dir = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let _lock = match std::fs::OpenOptions::new().create(true).write(true).open(lock_dir.join("eigindos-shortcuts.lock")) {
        Ok(f) => match f.try_lock() {
            Ok(()) => Some(f),
            Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
            Err(_) => None,
        },
        Err(_) => None,
    };

    let title = Lang::detect().t("Keyboard Shortcuts", "Flýtilyklar");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(COMPACT_SIZE)
            .with_min_inner_size(COMPACT_SIZE)
            .with_title(title)
            .with_app_id("eigindos-shortcuts"),
        ..Default::default()
    };

    eframe::run_native(
        title,
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
