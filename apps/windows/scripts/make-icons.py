#!/usr/bin/env python3
"""Draw the Windows app icon set (the white J on blue of the browser extension) into JobTracker.App/Assets.

Needs Pillow. Run from anywhere: python3 apps/windows/scripts/make-icons.py
"""
from pathlib import Path

from PIL import Image, ImageDraw

BLUE = (37, 99, 235, 255)
WHITE = (255, 255, 255, 255)
ASSETS = Path(__file__).resolve().parent.parent / "JobTracker.App" / "Assets"


def mark(size: int, plate: bool = True, margin: float = 0.0) -> Image.Image:
    """The J, on a rounded blue plate (or alone on transparent), supersampled."""
    s = size * 8
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    inset = margin * s
    side = s - 2 * inset
    if plate:
        d.rounded_rectangle([inset, inset, s - inset, s - inset], radius=side * 0.2, fill=BLUE)
    # The J of extension/icon.png: a stem on the right, a foot to the left. Proportions of the 128 px original.
    colour = WHITE if plate else BLUE
    x0, y0 = inset + side * 0.22, inset + side * 0.22
    x1, y1 = inset + side * 0.60, inset + side * 0.78
    stem = side * 0.19
    foot = side * 0.14
    d.rectangle([x1 - stem, y0, x1, y1], fill=colour)
    d.rectangle([x0, y1 - foot, x1, y1], fill=colour)
    return img.resize((size, size), Image.LANCZOS)


def canvas(width: int, height: int, mark_size: int) -> Image.Image:
    """A transparent canvas with the plated mark centred (wide tile, splash screen)."""
    img = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    m = mark(mark_size)
    img.alpha_composite(m, ((width - mark_size) // 2, (height - mark_size) // 2))
    return img


def main() -> None:
    ASSETS.mkdir(parents=True, exist_ok=True)
    files = {
        "Square150x150Logo.scale-200.png": mark(300, margin=0.16),
        "Square44x44Logo.scale-200.png": mark(88, margin=0.08),
        "StoreLogo.png": mark(50, margin=0.08),
        "LockScreenLogo.scale-200.png": mark(48, margin=0.08),
        "Wide310x150Logo.scale-200.png": canvas(620, 300, 200),
        "SplashScreen.scale-200.png": canvas(1240, 600, 256),
    }
    # Taskbar, Start and Alt+Tab use these exact sizes, unplated (no system backplate behind them).
    for size in (16, 24, 32, 48, 256):
        files[f"Square44x44Logo.targetsize-{size}_altform-unplated.png"] = mark(size)
        files[f"Square44x44Logo.targetsize-{size}_altform-lightunplated.png"] = mark(size)
    for name, image in files.items():
        image.save(ASSETS / name)
    mark(256).save(ASSETS / "AppIcon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (256, 256)])
    print(f"wrote {len(files) + 1} files to {ASSETS}")


if __name__ == "__main__":
    main()
