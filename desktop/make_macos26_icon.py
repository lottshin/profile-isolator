"""
macOS 26 (Tahoe) Liquid Glass layered app icon (.icon) and monochrome macOS
menu bar tray template icon for Profile Isolator.

Matches the stacked-profile-cards geometry and cobalt blue gradient
(#60ACFF -> #3462E0) from ``make_ios_icon.py``.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

from PIL import Image, ImageDraw

CANVAS_SIZE = 1024
SUPERSAMPLE = 4
TRAY_SIZE = 44
TRAY_SUPERSAMPLE = 4

# Matches make_ios_icon.py: #60ACFF (96, 172, 255) -> #3462E0 (52, 98, 224)
TOP_RGB = (96, 172, 255)
BOT_RGB = (52, 98, 224)


def _fmt_extended_srgb(rgb: tuple[int, int, int], alpha: float = 1.0) -> str:
    r, g, b = (c / 255.0 for c in rgb)
    return f"extended-srgb:{r:.5f},{g:.5f},{b:.5f},{alpha:.5f}"


def _alpha_to_rgba(alpha: Image.Image, rgb: tuple[int, int, int]) -> Image.Image:
    """Build an RGBA image with uniform RGB to avoid dark-fringe edge halos."""
    w, h = alpha.size
    r = Image.new("L", (w, h), rgb[0])
    g = Image.new("L", (w, h), rgb[1])
    b = Image.new("L", (w, h), rgb[2])
    return Image.merge("RGBA", (r, g, b, alpha))


def _render_card_alpha(
    size: int,
    wf: float,
    hf: float,
    rf: float,
    dx: float,
    dy: float,
    fill_a: int,
    outline_a: int,
    cutout_lines: bool = False,
) -> Image.Image:
    b = size * SUPERSAMPLE
    alpha = Image.new("L", (b, b), 0)
    d = ImageDraw.Draw(alpha)

    w = round(b * wf)
    h = round(b * hf)
    x0 = round(b * (0.5 + dx)) - w // 2
    y0 = round(b * (0.5 + dy)) - h // 2
    rr = round(b * rf)
    stroke = max(2, round(b / 170))

    d.rounded_rectangle([x0, y0, x0 + w, y0 + h], radius=rr, fill=fill_a)
    if outline_a > fill_a:
        d.rounded_rectangle(
            [x0, y0, x0 + w, y0 + h],
            radius=rr,
            outline=outline_a,
            width=stroke,
        )

    if cutout_lines:
        # Three symmetric transparent cutout list bars (shorter third line for rhythm).
        # Kept within 20%..80% width so cards-back/mid edges never cross a cutout slot.
        line_left = x0 + round(w * 0.20)
        line_right = x0 + round(w * 0.80)
        line_h = max(4, round(b * 0.022))
        gap = round(h * 0.175)
        total_h = line_h + gap * 2
        start_y = y0 + (h - total_h) // 2
        for i in range(3):
            yy = start_y + i * gap
            xr = line_right if i < 2 else x0 + round(w * 0.60)
            d.rounded_rectangle(
                [line_left, yy, xr, yy + line_h],
                radius=line_h // 2,
                fill=0,
            )

    return alpha.resize((size, size), Image.Resampling.LANCZOS)


def render_app_icon_layers(size: int = CANVAS_SIZE) -> dict[str, Image.Image]:
    """Return the three 1024x1024 transparent-background white RGBA layers."""
    # Optically centered cascade derived from make_ios_icon.py;
    # overall union spans 57% width x 49% height (well inside 65% safe area),
    # with uniform top/left cascade steps and all back/mid edges outside the
    # front-card cutout region so cutouts stay visually uniform.
    specs = [
        # (filename, wf, hf, rf, dx, dy, fill_a, outline_a, cutout_lines)
        ("cards-back.png", 0.49, 0.39, 0.095, -0.040, -0.045, 42, 90, False),
        ("cards-mid.png", 0.505, 0.395, 0.100, -0.0075, 0.0025, 82, 138, False),
        ("cards-front.png", 0.52, 0.40, 0.105, 0.025, 0.050, 252, 255, True),
    ]
    layers: dict[str, Image.Image] = {}
    for name, wf, hf, rf, dx, dy, fill_a, outline_a, cutout in specs:
        a = _render_card_alpha(size, wf, hf, rf, dx, dy, fill_a, outline_a, cutout)
        layers[name] = _alpha_to_rgba(a, (255, 255, 255))
    return layers


def build_icon_json() -> dict[str, object]:
    """Build conservative, Xcode 26 actool-verified icon.json schema."""
    return {
        "fill": {
            "linear-gradient": [
                _fmt_extended_srgb(TOP_RGB),
                _fmt_extended_srgb(BOT_RGB),
            ]
        },
        "groups": [
            {
                "layers": [
                    {
                        "blend-mode": "normal",
                        "glass": True,
                        "hidden": False,
                        "image-name": "cards-front.png",
                        "name": "cards-front",
                        "position": {"scale": 1, "translation-in-points": [0, 0]},
                    },
                    {
                        "blend-mode": "normal",
                        "glass": True,
                        "hidden": False,
                        "image-name": "cards-mid.png",
                        "name": "cards-mid",
                        "position": {"scale": 1, "translation-in-points": [0, 0]},
                    },
                    {
                        "blend-mode": "normal",
                        "glass": False,
                        "hidden": False,
                        "image-name": "cards-back.png",
                        "name": "cards-back",
                        "position": {"scale": 1, "translation-in-points": [0, 0]},
                    },
                ],
                "shadow": {"kind": "neutral", "opacity": 0.45},
                "translucency": {"enabled": True, "value": 0.4},
            }
        ],
        "supported-platforms": {
            "squares": ["macOS"],
        },
    }


def render_tray_template(size: int = TRAY_SIZE) -> Image.Image:
    """
    Render a crisp, 4x-supersampled monochrome 44x44 RGBA template icon
    (pure black RGB with alpha mask) for the macOS 22pt @2x menu bar.
    """
    k = TRAY_SUPERSAMPLE
    b = size * k  # 176x176
    alpha = Image.new("L", (b, b), 0)
    d = ImageDraw.Draw(alpha)

    def px(v: float) -> int:
        return round(v * k)

    # Back hollow rounded card (offset up-left); optical silhouette ~32x28 px (16x14pt @2x)
    bx0, by0, bx1, by1 = 6, 8, 29, 25
    d.rounded_rectangle(
        [px(bx0), px(by0), px(bx1), px(by1)],
        radius=px(4.5),
        outline=255,
        width=px(3),
    )

    # Crisp 2px transparent gutter around the front card so the overlap reads cleanly
    fx0, fy0, fx1, fy1 = 12, 14, 38, 36
    gutter = 2
    d.rounded_rectangle(
        [px(fx0 - gutter), px(fy0 - gutter), px(fx1 + gutter), px(fy1 + gutter)],
        radius=px(5 + gutter * 0.7),
        fill=0,
    )

    # Front filled rounded card
    d.rounded_rectangle(
        [px(fx0), px(fy0), px(fx1), px(fy1)],
        radius=px(5),
        fill=255,
    )

    # Three pixel-aligned transparent cutout list bars inside the 26x22 px front card
    bar_x0 = 17
    bar_h = 2
    bar_r = 1
    for by, bar_x1 in ((19, 33), (24, 33), (29, 27)):
        d.rounded_rectangle(
            [px(bar_x0), px(by), px(bar_x1), px(by + bar_h)],
            radius=px(bar_r),
            fill=0,
        )

    out_alpha = alpha.resize((size, size), Image.Resampling.LANCZOS)
    return _alpha_to_rgba(out_alpha, (0, 0, 0))


def _vertical_gradient(
    size: int, top: tuple[int, int, int], bot: tuple[int, int, int]
) -> Image.Image:
    img = Image.new("RGBA", (size, size))
    d = ImageDraw.Draw(img)
    for y in range(size):
        t = y / max(size - 1, 1)
        col = tuple(round(top[i] + (bot[i] - top[i]) * t) for i in range(3)) + (255,)
        d.line([(0, y), (size, y)], fill=col)
    return img


def _squircle_mask(size: int) -> Image.Image:
    mask = Image.new("L", (size, size), 0)
    r = round(size * 0.2237)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, size - 1, size - 1], radius=r, fill=255)
    return mask


def _checkerboard(size: int, cell: int = 16) -> Image.Image:
    img = Image.new("RGBA", (size, size), (220, 224, 230, 255))
    d = ImageDraw.Draw(img)
    for y in range(0, size, cell):
        for x in range(0, size, cell):
            if ((x // cell) + (y // cell)) % 2 == 1:
                d.rectangle([x, y, x + cell - 1, y + cell - 1], fill=(185, 190, 198, 255))
    return img


def write_preview(
    layers: dict[str, Image.Image],
    tray: Image.Image,
    preview_path: Path,
) -> None:
    """Save a composite visual-inspection sheet covering light/dark/tinted + tray."""
    tile = 256
    pad = 24
    cols = 4
    rows = 2
    sheet = Image.new(
        "RGBA",
        (cols * tile + (cols + 1) * pad, rows * tile + (rows + 1) * pad),
        (242, 244, 248, 255),
    )

    def compose(bg_top: tuple[int, int, int], bg_bot: tuple[int, int, int]) -> Image.Image:
        comp = _vertical_gradient(tile, bg_top, bg_bot)
        for key in ("cards-back.png", "cards-mid.png", "cards-front.png"):
            layer = layers[key].resize((tile, tile), Image.Resampling.LANCZOS)
            comp = Image.alpha_composite(comp, layer)
        framed = Image.new("RGBA", (tile, tile), (0, 0, 0, 0))
        framed.paste(comp, (0, 0), _squircle_mask(tile))
        return framed

    # Row 0: Default cobalt, Dark slate, Tinted mono, Small sizes (96/64/32/20)
    cobalt = compose(TOP_RGB, BOT_RGB)
    dark = compose((44, 48, 58), (22, 24, 30))
    tinted = compose((138, 144, 154), (96, 102, 112))
    smalls = Image.new("RGBA", (tile, tile), (228, 232, 238, 255))
    ox = 10
    for sz in (96, 64, 32, 20):
        s_img = cobalt.resize((sz, sz), Image.Resampling.LANCZOS)
        smalls.alpha_composite(s_img, (ox, (tile - sz) // 2))
        ox += sz + 8

    for idx, img in enumerate((cobalt, dark, tinted, smalls)):
        sheet.alpha_composite(img, (pad + idx * (tile + pad), pad))

    # Row 1: Individual layers on dark slate (so white alpha reads clearly) + tray panel
    for idx, key in enumerate(("cards-back.png", "cards-mid.png", "cards-front.png")):
        bg = _checkerboard(tile, 16)
        dark_tint = Image.new("RGBA", (tile, tile), (24, 34, 62, 185))
        bg = Image.alpha_composite(bg, dark_tint)
        bg = Image.alpha_composite(bg, layers[key].resize((tile, tile), Image.Resampling.LANCZOS))
        sheet.alpha_composite(bg, (pad + idx * (tile + pad), pad * 2 + tile))

    # Tray inspection panel (light & dark menu bar strips: 22px, 44px, 88px exact 2x nearest)
    tray_panel = Image.new("RGBA", (tile, tile), (236, 238, 242, 255))
    td = ImageDraw.Draw(tray_panel)
    td.rectangle([0, tile // 2, tile, tile], fill=(32, 34, 38, 255))
    tray_white = _alpha_to_rgba(tray.getchannel("A"), (255, 255, 255))
    tray_1x = tray.resize((22, 22), Image.Resampling.LANCZOS)
    tray_w_1x = tray_white.resize((22, 22), Image.Resampling.LANCZOS)
    tray_zoom = tray.resize((TRAY_SIZE * 2, TRAY_SIZE * 2), Image.Resampling.NEAREST)
    tray_w_zoom = tray_white.resize((TRAY_SIZE * 2, TRAY_SIZE * 2), Image.Resampling.NEAREST)

    tray_panel.alpha_composite(tray_1x, (22, 53))
    tray_panel.alpha_composite(tray, (66, 42))
    tray_panel.alpha_composite(tray_zoom, (136, 20))
    tray_panel.alpha_composite(tray_w_1x, (22, 128 + 53))
    tray_panel.alpha_composite(tray_white, (66, 128 + 42))
    tray_panel.alpha_composite(tray_w_zoom, (136, 128 + 20))
    sheet.alpha_composite(tray_panel, (pad + 3 * (tile + pad), pad * 2 + tile))

    preview_path.parent.mkdir(parents=True, exist_ok=True)
    sheet.save(preview_path)
    print("preview written:", preview_path)


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate macOS 26 .icon bundle and tray template PNG.")
    parser.add_argument("--preview", type=Path, default=None, help="Optional path to write a composite preview PNG.")
    args = parser.parse_args()

    root = Path(__file__).resolve().parent
    icons_dir = root / "src-tauri" / "icons"
    bundle_dir = icons_dir / "AppIcon.icon"
    assets_dir = bundle_dir / "Assets"
    assets_dir.mkdir(parents=True, exist_ok=True)

    layers = render_app_icon_layers(CANVAS_SIZE)
    for filename, img in layers.items():
        img.save(assets_dir / filename, format="PNG", optimize=True)

    icon_json_path = bundle_dir / "icon.json"
    icon_json_path.write_text(json.dumps(build_icon_json(), indent=2) + "\n", encoding="utf-8")

    tray = render_tray_template(TRAY_SIZE)
    tray_path = icons_dir / "tray-template.png"
    tray.save(tray_path, format="PNG", optimize=True)

    print("AppIcon.icon written:", bundle_dir)
    print("tray-template.png written:", tray_path)

    if args.preview is not None:
        write_preview(layers, tray, args.preview)


if __name__ == "__main__":
    main()
