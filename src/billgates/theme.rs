//! Derives a readable UI theme from a generated palette.
//! Every color is checked against the bar background with the WCAG contrast ratio,
//! so the bar stays legible whatever the wallpaper.
use wallust::colors::{Colors, Myrgb};

type Rgb = (f32, f32, f32);

pub struct Theme {
    pub bg: String,
    pub surface: String,
    pub hover: String,
    pub fg: String,
    pub muted: String,
    pub accent: String,
    pub border: String,
    pub inactive_border: String,
    pub danger: String,
    /// Text drawn on top of the accent (active workspace pill, "on" toggles).
    pub accent_fg: String,
}

fn rgb(c: &Myrgb) -> Rgb {
    (c.0.red, c.0.green, c.0.blue)
}

fn hex(c: Rgb) -> String {
    let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", f(c.0), f(c.1), f(c.2))
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

fn luminance(c: Rgb) -> f32 {
    let lin = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * lin(c.0) + 0.7152 * lin(c.1) + 0.0722 * lin(c.2)
}

fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn saturation(c: Rgb) -> f32 {
    c.0.max(c.1).max(c.2) - c.0.min(c.1).min(c.2)
}

/// Pull `c` toward `toward` until it reaches `min` contrast against `bg`.
fn ensure_contrast(c: Rgb, bg: Rgb, toward: Rgb, min: f32) -> Rgb {
    let mut out = c;
    let mut t = 0.0;
    while contrast(out, bg) < min && t < 1.0 {
        t += 0.05;
        out = mix(c, toward, t);
    }
    out
}

/// Darken `c` toward black until its luminance is at most `max`, keeping its hue tint.
fn ensure_dark(c: Rgb, max: f32) -> Rgb {
    let mut out = c;
    let mut t = 0.0;
    while luminance(out) > max && t < 1.0 {
        t += 0.05;
        out = mix(c, (0.0, 0.0, 0.0), t);
    }
    out
}

/// Pure white or pure black, whichever has the higher contrast against `bg`.
fn best_text(bg: Rgb) -> Rgb {
    let (white, black) = ((1.0, 1.0, 1.0), (0.0, 0.0, 0.0));
    if contrast(white, bg) >= contrast(black, bg) { white } else { black }
}

pub fn derive(colors: &Colors) -> Theme {
    // Islands are near-black with a faint tint of the wallpaper, never grey.
    let bg = ensure_dark(rgb(&colors.background), 0.0035);
    // Text is always pure white or pure black, whichever contrasts more with the islands.
    let fg = best_text(bg);

    let candidates: Vec<Rgb> = [
        colors.color1, colors.color2, colors.color3, colors.color4, colors.color5, colors.color6,
        colors.color9, colors.color10, colors.color11, colors.color12, colors.color13, colors.color14,
    ]
    .iter()
    .map(rgb)
    .collect();

    // Accent: the most vivid palette color, made readable on the bar.
    let accent = candidates
        .iter()
        .copied()
        .max_by(|a, b| saturation(*a).total_cmp(&saturation(*b)))
        .unwrap_or(fg);
    let accent = ensure_contrast(accent, bg, fg, 4.5);

    // Danger: the reddest palette color; fall back to a soft red if the palette has none.
    let redness = |c: Rgb| c.0 - c.1.max(c.2);
    let danger = candidates
        .iter()
        .copied()
        .filter(|c| redness(*c) > 0.2)
        .max_by(|a, b| redness(*a).total_cmp(&redness(*b)))
        .unwrap_or((0.88, 0.42, 0.46));
    let danger = ensure_contrast(danger, bg, fg, 4.5);

    Theme {
        bg: hex(bg),
        surface: hex(mix(bg, fg, 0.06)),
        hover: hex(mix(bg, fg, 0.12)),
        fg: hex(fg),
        muted: hex(ensure_contrast(mix(bg, fg, 0.5), bg, fg, 3.5)),
        accent: hex(accent),
        border: hex(mix(bg, fg, 0.10)),
        inactive_border: hex(mix(bg, fg, 0.22)),
        danger: hex(danger),
        accent_fg: hex(best_text(accent)),
    }
}
