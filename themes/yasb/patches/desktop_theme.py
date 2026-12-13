"""windots patch: Quick Launch modes for the desktop look.

wp  wallpapers from ~/Pictures/Wallpapers: apply one, pick a random one, or open the wheels.
th  color themes: match the current wallpaper, a random theme, or any built-in wallust theme.

Every choice runs walzr (wallust), which re-colors the yasb stylesheet and the GlazeWM borders.
The pydantic provider config forbids unknown keys, so core/widgets/yasb/quick_launch.py registers
these providers and passes PROVIDER_CONFIG next to the validated config.
"""

import ctypes
import hashlib
import logging
import os
import random
import re
import subprocess
import threading
from typing import Any

from PIL import Image

from core.utils.system import app_data_path
from core.widgets.services.quick_launch.base_provider import BaseProvider, ProviderResult
from core.widgets.services.quick_launch.fuzzy import fuzzy_score

_HOME = os.path.expanduser("~")
WALLPAPER_DIR = os.path.join(_HOME, "Pictures", "Wallpapers")
WALLUST_EXE = os.path.join(_HOME, "walzr", "target", "release", "wallust.exe")
WHEEL_EXE = os.path.join(_HOME, ".config", "yasb", "wallhaven_wheel.exe")

_IMAGE_EXTS = {".jpg", ".jpeg", ".png", ".webp", ".bmp"}
_THUMB_BOX = (480, 480)
_SPI_GETDESKWALLPAPER = 0x0073
_WALLUST_TIMEOUT_S = 120
_ANSI_RE = re.compile(r"\x1b\[[0-9;]*m")

ICON_WALLPAPER = (
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14">'
    '<rect x="0.75" y="1.75" width="12.5" height="10.5" rx="2" fill="#8fbffa"/>'
    '<path fill="#2859c5" d="M.75 10.2 4.6 6.6a1 1 0 0 1 1.4 0l2.2 2.1 1.3-1.2a1 1 0 0 1 1.4 0'
    'l2.35 2.2v.6a2 2 0 0 1-2 2H2.75a2 2 0 0 1-2-2z"/>'
    '<circle cx="9.6" cy="4.6" r="1.3" fill="#2859c5"/></svg>'
)
ICON_THEME = (
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14">'
    '<path fill="#8fbffa" d="M7 .75a6.25 6.25 0 0 0 0 12.5c1 0 1.6-.7 1.6-1.5 0-.9-.7-1.3-.7-2.1'
    ' 0-.8.6-1.4 1.4-1.4h1.4c1.5 0 2.55-1.1 2.55-2.6C13.25 3.1 10.5.75 7 .75"/>'
    '<circle cx="4" cy="7.6" r="1.1" fill="#2859c5"/><circle cx="4.6" cy="4.4" r="1.1" fill="#2859c5"/>'
    '<circle cx="7.6" cy="3.2" r="1.1" fill="#2859c5"/><circle cx="10.3" cy="4.7" r="1.1" fill="#2859c5"/></svg>'
)


def _spawn(args: list[str], label: str) -> bool:
    """Start a background command without a console window; log a non-zero exit with its output."""
    try:
        proc = subprocess.Popen(
            args,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            stdin=subprocess.DEVNULL,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
    except OSError as e:
        logging.error("windots: %s could not start %s: %s", label, args[0], e)
        return False

    def _wait() -> None:
        try:
            out, _ = proc.communicate(timeout=_WALLUST_TIMEOUT_S)
        except subprocess.TimeoutExpired:
            proc.kill()
            logging.error("windots: %s timed out after %ss", label, _WALLUST_TIMEOUT_S)
            return
        if proc.returncode != 0:
            tail = out.decode("utf-8", "replace").strip()[-500:]
            logging.error("windots: %s exited with %s: %s", label, proc.returncode, tail)

    threading.Thread(target=_wait, name="windots-desktop-theme", daemon=True).start()
    return True


def current_wallpaper() -> str | None:
    buf = ctypes.create_unicode_buffer(1024)
    if not ctypes.windll.user32.SystemParametersInfoW(_SPI_GETDESKWALLPAPER, len(buf), buf, 0):
        return None
    # walzr sets the wallpaper from a canonicalized path, which carries the \\?\ prefix.
    return buf.value.removeprefix("\\\\?\\") or None


def _same_path(a: str | None, b: str | None) -> bool:
    return bool(a and b) and os.path.normcase(os.path.abspath(a)) == os.path.normcase(os.path.abspath(b))


def _apply_wallpaper(path: str) -> bool:
    # walzr sets the Windows wallpaper itself, then re-colors yasb and GlazeWM.
    return _spawn([WALLUST_EXE, "run", "-q", path], f"wallpaper {os.path.basename(path)}")


def _ranked(items: list[tuple[str, Any]], query: str) -> list[Any]:
    """Keep items whose key fuzzy-matches the query, best match first; all items for an empty query."""
    if not query:
        return [item for _, item in items]
    scored = [(score, i, item) for i, (key, item) in enumerate(items) if (score := fuzzy_score(query, key))]
    scored.sort(key=lambda s: (-s[0], s[1]))
    return [item for _, _, item in scored]


class WallpapersProvider(BaseProvider):
    """Apply a wallpaper (and its colors) from the local wallpaper folder."""

    name = "wallpapers"
    display_name = "Wallpapers"
    icon = ICON_WALLPAPER
    input_placeholder = "Search wallpapers..."

    def __init__(self, config: dict[str, Any] | None = None):
        super().__init__(config)
        self._thumb_dir = app_data_path("quick_launch_wallpapers")
        os.makedirs(self._thumb_dir, exist_ok=True)
        self._lock = threading.Lock()
        self._previews: dict[str, tuple[str, bytes, tuple[int, int]]] = {}
        # Large PNGs take a moment to decode; build thumbnails before the first "wp" query.
        threading.Thread(target=self._warm_thumbnails, name="windots-wallpaper-thumbs", daemon=True).start()

    def _scan(self) -> list[str]:
        found: list[str] = []
        for root, _dirs, files in os.walk(WALLPAPER_DIR):
            found.extend(os.path.join(root, f) for f in files if os.path.splitext(f)[1].lower() in _IMAGE_EXTS)
        found.sort(key=lambda p: os.path.relpath(p, WALLPAPER_DIR).lower())
        return found

    def _warm_thumbnails(self) -> None:
        for path in self._scan():
            self._preview_for(path)

    def _preview_for(self, path: str) -> tuple[str, bytes, tuple[int, int]] | None:
        """Thumbnail path, thumbnail bytes and full image size, cached on disk by path + mtime + size."""
        try:
            st = os.stat(path)
        except OSError:
            return None
        key = hashlib.md5(f"{path}|{st.st_mtime_ns}|{st.st_size}".encode()).hexdigest()
        with self._lock:
            cached = self._previews.get(key)
            if cached:
                return cached
            thumb = os.path.join(self._thumb_dir, key + ".jpg")
            try:
                with Image.open(path) as im:
                    size = im.size
                    if not os.path.isfile(thumb):
                        im.draft("RGB", _THUMB_BOX)
                        small = im.convert("RGB")
                        small.thumbnail(_THUMB_BOX)
                        tmp = thumb + ".tmp"
                        small.save(tmp, "JPEG", quality=85)
                        os.replace(tmp, thumb)
                with open(thumb, "rb") as f:
                    data = f.read()
            except (OSError, Image.DecompressionBombError) as e:
                logging.warning("windots: no thumbnail for %s: %s", path, e)
                return None
            self._previews[key] = (thumb, data, size)
            return self._previews[key]

    def _action(self, title: str, description: str, action: dict[str, Any]) -> ProviderResult:
        return ProviderResult(
            title=title, description=description, icon_char=ICON_WALLPAPER, provider=self.name, action_data=action
        )

    def get_results(self, text: str, **kwargs: Any) -> list[ProviderResult]:
        query = self.get_query_text(text).strip()
        cancel = kwargs.get("cancel_event")
        limit = kwargs.get("max_results") or 50
        current = current_wallpaper()

        actions = [
            ("random wallpaper", self._action("Random wallpaper", "Apply a random wallpaper and its colors", {"action": "random"})),
            ("wallpaper wheel", self._action("Wallpaper wheel", "Browse local wallpapers", {"action": "wheel", "mode": "--local"})),
            ("wallhaven", self._action("Wallhaven", "Search and download online wallpapers", {"action": "wheel", "mode": "--wallhaven"})),
        ]
        results: list[ProviderResult] = _ranked(actions, query)

        images = [(os.path.relpath(p, WALLPAPER_DIR), p) for p in self._scan()]
        for path in _ranked(images, query):
            if len(results) >= limit or (cancel is not None and cancel.is_set()):
                break
            rel = os.path.relpath(path, WALLPAPER_DIR)
            folder = os.path.dirname(rel)
            is_current = _same_path(path, current)
            details = [d for d in (folder, "current" if is_current else "") if d]
            preview = self._preview_for(path)
            visual: dict[str, Any] = {"icon_char": ICON_WALLPAPER}
            if preview:
                thumb, data, (w, h) = preview
                visual = {
                    "icon_path": thumb,
                    "preview": {
                        "kind": "image",
                        "image_data": data,
                        "title": os.path.basename(path),
                        "subtitle": "Current wallpaper" if is_current else "Enter applies it and its colors",
                        "metadata": [("Size", f"{w} x {h}"), ("Folder", folder or "Wallpapers")],
                    },
                }
            results.append(
                ProviderResult(
                    title=os.path.splitext(os.path.basename(path))[0],
                    description=" · ".join(details) or "Wallpapers",
                    provider=self.name,
                    action_data={"action": "apply", "path": path},
                    **visual,
                )
            )
        return results[:limit]

    def execute(self, result: ProviderResult) -> bool | None:
        data = result.action_data or {}
        action = data.get("action")
        if action == "apply":
            return _apply_wallpaper(data["path"])
        if action == "random":
            current = current_wallpaper()
            choices = [p for p in self._scan() if not _same_path(p, current)]
            if not choices:
                logging.error("windots: no other wallpapers in %s", WALLPAPER_DIR)
                return False
            return _apply_wallpaper(random.choice(choices))
        if action == "wheel":
            return _spawn([WHEEL_EXE, data["mode"]], "wallpaper wheel")
        return None


class ColorThemesProvider(BaseProvider):
    """Re-color yasb and GlazeWM from the wallpaper or from a built-in wallust theme."""

    name = "color_themes"
    display_name = "Color Themes"
    icon = ICON_THEME
    input_placeholder = "Search color themes..."

    def __init__(self, config: dict[str, Any] | None = None):
        super().__init__(config)
        self._themes: list[str] | None = None
        self._themes_lock = threading.Lock()

    def _builtin_themes(self) -> list[str]:
        """Theme names from `wallust theme list`, loaded once."""
        with self._themes_lock:
            if self._themes is not None:
                return self._themes
            try:
                out = subprocess.run(
                    [WALLUST_EXE, "theme", "list"],
                    capture_output=True,
                    timeout=15,
                    check=True,
                    creationflags=subprocess.CREATE_NO_WINDOW,
                ).stdout.decode("utf-8", "replace")
            except (OSError, subprocess.SubprocessError) as e:
                # Not cached, so the next query retries.
                logging.error("windots: could not list wallust themes: %s", e)
                return []
            names = []
            for line in _ANSI_RE.sub("", out).splitlines():
                line = line.strip()
                if line.startswith("- "):
                    names.append(line[2:].strip())
            self._themes = sorted(set(names), key=str.lower)
            return self._themes

    def _result(self, title: str, description: str, action: dict[str, Any]) -> ProviderResult:
        return ProviderResult(
            title=title, description=description, icon_char=ICON_THEME, provider=self.name, action_data=action
        )

    def get_results(self, text: str, **kwargs: Any) -> list[ProviderResult]:
        query = self.get_query_text(text).strip()
        limit = kwargs.get("max_results") or 50

        items: list[tuple[str, ProviderResult]] = []
        wallpaper = current_wallpaper()
        if wallpaper and os.path.isfile(wallpaper):
            name = os.path.basename(wallpaper)
            items.append(("match wallpaper", self._result("Match wallpaper", f"Colors from {name}", {"action": "wallpaper", "path": wallpaper})))
        items.append(("random theme", self._result("Random theme", "Any built-in color theme", {"action": "theme", "theme": "random"})))
        items.extend(
            (theme, self._result(theme.replace("-", " "), "Built-in color theme", {"action": "theme", "theme": theme}))
            for theme in self._builtin_themes()
        )
        return _ranked(items, query)[:limit]

    def execute(self, result: ProviderResult) -> bool | None:
        data = result.action_data or {}
        if data.get("action") == "wallpaper":
            return _apply_wallpaper(data["path"])
        if data.get("action") == "theme":
            return _spawn([WALLUST_EXE, "theme", "-q", data["theme"]], f"theme {data['theme']}")
        return None


PROVIDERS: dict[str, type[BaseProvider]] = {
    WallpapersProvider.name: WallpapersProvider,
    ColorThemesProvider.name: ColorThemesProvider,
}

# Prefixes and order on the Alt+/ home page, after the built-in modes (priorities 0-7 in config.yaml).
PROVIDER_CONFIG: dict[str, dict[str, Any]] = {
    WallpapersProvider.name: {"enabled": True, "prefix": "wp", "priority": 8, "show_preview": True},
    ColorThemesProvider.name: {"enabled": True, "prefix": "th", "priority": 9, "show_preview": False},
}
