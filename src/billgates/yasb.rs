use std::fs;
use std::io;
use std::path::Path;
use wallust::colors::Colors;

use super::theme;

/// Apply generated colors to the `--yasb-*` CSS variables in `~/.config/yasb/styles.css`.
/// yasb watches the stylesheet, so changes apply live without a restart.
pub fn apply_yasb_colors(colors: &Colors) -> Result<(), Box<dyn std::error::Error>> {
    let css_path = dirs::home_dir()
        .map(|home| home.join(r".config\yasb\styles.css"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Home directory not found"))?;

    if !css_path.exists() {
        println!("[E] yasb stylesheet not found: {}", css_path.display());
        return Ok(());
    }

    let backup_path = css_path.with_file_name("styles.bak.css");
    fs::copy(&css_path, &backup_path)?;
    println!("[I] Backup created: {}", backup_path.display());

    let t = theme::derive(colors);
    let updates: Vec<(&str, String)> = vec![
        ("yasb-bg", t.bg),
        ("yasb-surface", t.surface),
        ("yasb-hover", t.hover),
        ("yasb-fg", t.fg),
        ("yasb-muted", t.muted),
        ("yasb-accent", t.accent),
        ("yasb-border", t.border),
        ("yasb-danger", t.danger),
        ("yasb-accent-fg", t.accent_fg),
    ];

    update_css_vars(&css_path, &updates)?;
    println!("[I] yasb colors updated successfully.");
    Ok(())
}

/// Replace `--name: value;` lines, keeping indentation. Unknown variables are left untouched.
fn update_css_vars<P: AsRef<Path>>(path: P, updates: &[(&str, String)]) -> Result<(), Box<dyn std::error::Error>> {
    let css = fs::read_to_string(&path)?;
    let mut out: Vec<String> = Vec::new();

    for line in css.lines() {
        let trimmed = line.trim_start();
        let indent = &line[..line.len() - trimmed.len()];
        let replaced = updates
            .iter()
            .find(|(var, _)| trimmed.starts_with(&format!("--{}:", var)))
            .map(|(var, hex)| format!("{}--{}: {};", indent, var, hex));
        out.push(replaced.unwrap_or_else(|| line.to_string()));
    }

    fs::write(path, out.join("\n") + "\n")?;
    Ok(())
}
