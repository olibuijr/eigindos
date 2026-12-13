//! Live kiosk display policy. All output negotiation runs once, before the UI loop.
use serde::Deserialize;
use std::process::Command;

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Debug)]
struct Mode {
    width: u32,
    height: u32,
    refresh: u32, // millihertz
}

impl Mode {
    fn pixels(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }
}

#[derive(Deserialize)]
struct Output {
    name: String,
    active: bool,
    current_mode: Option<Mode>,
    #[serde(default)]
    modes: Vec<Mode>,
    scale: Option<f64>,
}

impl Output {
    // Select only an advertised mode, never a custom timing. Keep the aspect ratio
    // and enough logical room for the whole form, including at HiDPI scales.
    fn safe_mode(&self, current: Mode) -> Option<Mode> {
        let scale = self.scale.unwrap_or(1.0).max(1.0);
        self.modes.iter().copied().filter(|m| {
            m.pixels() < current.pixels()
                && m.pixels() <= 1600 * 1000
                && f64::from(m.width) >= 1024.0 * scale
                && f64::from(m.height) >= 700.0 * scale
                && u64::from(m.width) * u64::from(current.height)
                    == u64::from(m.height) * u64::from(current.width)
                && m.refresh >= 50_000
        }).max_by_key(|m| (m.pixels(), std::cmp::Reverse(m.refresh.abs_diff(60_000))))
    }
}

fn sway(args: &[&str]) -> Option<Vec<u8>> {
    let response = Command::new("timeout")
        .args(["2s", "swaymsg", "-r"])
        .args(args)
        .output()
        .ok()?;
    response.status.success().then_some(response.stdout)
}

/// Return whether to skip the full-screen software image. Avoid changing the
/// user's actual desktop when running the installer outside its live session.
pub fn simple() -> bool {
    let Ok(profile) = std::env::var("EIG_LIVE_GRAPHICS") else {
        return false;
    };
    let safe = profile == "safe";
    let Some(outputs) = sway(&["-t", "get_outputs"])
        .and_then(|data| serde_json::from_slice::<Vec<Output>>(&data).ok())
    else {
        eprintln!("display probe unavailable, keeping current mode");
        return safe;
    };

    let mut simple = safe;
    for output in outputs.iter().filter(|o| o.active) {
        let Some(current) = output.current_mode else { continue };
        simple |= current.pixels() > 1920 * 1200;
        eprintln!("display {}x{} at {} mHz, scale {:?}", current.width, current.height, current.refresh, output.scale);
        if !safe || output.name.is_empty() || !output.name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) {
            continue;
        }
        if let Some(mode) = output.safe_mode(current) {
            let spec = format!("{}x{}@{:.3}Hz", mode.width, mode.height, f64::from(mode.refresh) / 1000.0);
            if sway(&["output", &output.name, "mode", &spec]).is_some() {
                eprintln!("safe display mode {spec}");
            } else {
                eprintln!("could not switch display to {spec}, continuing");
            }
        }
    }
    eprintln!("simple graphics {simple}, F8 toggles the backdrop");
    simple
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32, refresh: u32) -> Mode {
        Mode { width, height, refresh }
    }

    #[test]
    fn safe_mode_uses_native_aspect_and_advertised_refresh() {
        let mut out = Output {
            name: String::new(), active: true, scale: Some(1.0), current_mode: None,
            modes: vec![
                mode(1600, 900, 30_000), mode(1280, 720, 120_000),
                mode(1280, 720, 59_940), mode(1280, 960, 60_000),
            ],
        };
        let hd = mode(1920, 1080, 60_000);
        assert_eq!(out.safe_mode(hd), Some(mode(1280, 720, 59_940)));
        assert_eq!(out.safe_mode(mode(1280, 720, 60_000)), None);
        assert_eq!(out.safe_mode(mode(1920, 1200, 60_000)), None);
        out.scale = Some(2.0);
        assert_eq!(out.safe_mode(hd), None);
    }
}
