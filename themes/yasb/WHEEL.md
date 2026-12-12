# Wallpapers wheel (YASB picture icon)

Custom native wheel replacing the built-in YASB gallery — same leaning-strip design for both clicks:

- **Left-click** (`--local`): local wallpapers from `Pictures\Wallpapers`, no search bar.
- **Right-click** (`--wallhaven`): Wallhaven online wallpapers with search bar on top.

Features: leaning edge-to-edge strip, selected card sharp/larger centered, ±1/±2 opaque with a touch of blue, extremities transparent, slightly blurred desktop backdrop (YASB bar stays sharp), smooth one-step snap (wheel + arrow keys), auto-select on open, click-outside/Esc to close, single instance only.

## Files

- `wallhaven_wheel.exe` — compiled Rust binary (callbacks in `config.yaml` point here)
- `wheel_rs/` — Rust source. Rebuild: `cargo build --release` inside `wheel_rs/`, then copy `target\release\wallhaven_wheel.exe` over `wallhaven_wheel.exe`.

Applying a wallpaper downloads (Wallhaven mode, saved to `Pictures\Wallpapers\Wallhaven`), sets it via `SystemParametersInfo`, then runs `wallust run -q <image>` so Walzr re-themes YASB/GlazeWM.
