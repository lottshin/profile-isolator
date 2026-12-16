"""
Generate flagship native installer artwork for Profile Isolator:

  1. desktop/src-tauri/dmg/background.png  (1320x800 RGB PNG, dpi=144.07)
  2. desktop/src-tauri/nsis/sidebar.bmp    (164x314 24-bit uncompressed RGB BMP)
  3. desktop/src-tauri/nsis/header.bmp     (150x57  24-bit uncompressed RGB BMP)

Renders studio-grade HTML/SVG via Playwright Chromium (supersampled for crisp
anti-aliasing and typography) and exports exact-spec PNG/BMP via Pillow.

Usage:
    python3 desktop/make_installer_assets.py
    python3 desktop/make_installer_assets.py --preview-dir /path/to/scratch
"""

from __future__ import annotations

import argparse
import base64
import io
import struct
from pathlib import Path

from PIL import Image
from playwright.sync_api import Browser, sync_playwright

# Exact asset specifications
DMG_WIDTH_PT = 660
DMG_HEIGHT_PT = 400
DMG_SCALE = 2  # 1320 x 800 @2x Retina
# Pillow rounds 144 -> 5669 px/m (143.9926 DPI), which makes Finder compute
# 660.03pt > 660pt and show phantom scrollbars. 144.07 writes 5672 px/m
# (144.0688 DPI -> 659.69 x 399.81pt), preventing Finder scrollbars cleanly.
DMG_DPI = (144.07, 144.07)

SIDEBAR_SIZE = (164, 314)
HEADER_SIZE = (150, 57)
NSIS_SUPERSAMPLE = 4

FONT_UI = (
    '"Inter", -apple-system, BlinkMacSystemFont, '
    '"SF Pro Text", "Segoe UI", "Roboto", "Liberation Sans", sans-serif'
)


def _file_to_data_uri(path: Path, mime: str = "image/png") -> str:
    b64 = base64.b64encode(path.read_bytes()).decode("ascii")
    return f"data:{mime};base64,{b64}"


def _bmp_to_png_data_uri(path: Path) -> str:
    """Convert a BMP file in memory to PNG data URI for browser preview embedding."""
    with Image.open(path) as img:
        buf = io.BytesIO()
        img.save(buf, format="PNG")
    b64 = base64.b64encode(buf.getvalue()).decode("ascii")
    return f"data:image/png;base64,{b64}"


def _render_html(
    browser: Browser,
    html: str,
    width: int,
    height: int,
    device_scale_factor: int = 2,
) -> Image.Image:
    page = browser.new_page(
        viewport={"width": width, "height": height},
        device_scale_factor=device_scale_factor,
    )
    try:
        page.set_content(html, wait_until="load")
        page.evaluate("() => document.fonts ? document.fonts.ready : Promise.resolve()")
        raw = page.screenshot(type="png", full_page=False)
    finally:
        page.close()
    return Image.open(io.BytesIO(raw))


def build_dmg_background_html() -> str:
    """
    660 x 400 pt Finder content view (rendered @2x -> 1320 x 800 px).
    Real 128x128pt icons are placed by Finder at:
      - appPosition:               (185, 216) -> x=121..249, y=152..280
      - applicationFolderPosition: (475, 216) -> x=411..539, y=152..280
    Finder labels render below icons (~y=286..314) in near-black text.
    All focal artwork stays cleanly inside y=20..356pt (bottom 44pt clean
    porcelain for both 28pt Sequoia/Sonoma and 32pt Tahoe titlebars).
    """
    return f"""<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<style>
  * {{
    box-sizing: border-box;
    margin: 0;
    padding: 0;
  }}
  html, body {{
    width: {DMG_WIDTH_PT}px;
    height: {DMG_HEIGHT_PT}px;
    overflow: hidden;
    background: #F4F7FB;
    -webkit-font-smoothing: antialiased;
    -moz-osx-font-smoothing: grayscale;
    text-rendering: geometricPrecision;
  }}

  .canvas {{
    position: relative;
    width: {DMG_WIDTH_PT}px;
    height: {DMG_HEIGHT_PT}px;
    background:
      radial-gradient(460px 210px at 50% -10px, rgba(255, 255, 255, 0.90) 0%, rgba(255, 255, 255, 0) 72%),
      radial-gradient(350px 190px at 50% 214px, rgba(59, 130, 246, 0.085) 0%, rgba(59, 130, 246, 0.03) 56%, rgba(59, 130, 246, 0) 100%),
      radial-gradient(210px 170px at 475px 232px, rgba(37, 99, 235, 0.045) 0%, rgba(37, 99, 235, 0) 75%),
      linear-gradient(180deg, #FAFBFD 0%, #F4F7FB 54%, #EDF2F8 100%);
  }}

  .svg-layer {{
    position: absolute;
    inset: 0;
    width: {DMG_WIDTH_PT}px;
    height: {DMG_HEIGHT_PT}px;
    pointer-events: none;
  }}

  /* Top restrained header: title centered at y≈56, subtitle centered at y≈84 */
  .header {{
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    text-align: center;
  }}
  .title {{
    position: absolute;
    top: 43px;
    left: 0;
    width: 100%;
    font-family: {FONT_UI};
    font-size: 22px;
    font-weight: 600;
    line-height: 26px;
    letter-spacing: -0.025em;
    color: #0F172A;
  }}
  .subtitle {{
    position: absolute;
    top: 76px;
    left: 0;
    width: 100%;
    font-family: {FONT_UI};
    font-size: 12.5px;
    font-weight: 400;
    line-height: 16px;
    letter-spacing: -0.005em;
    color: #64748B;
  }}

  /* Symmetrical showcase pods: 178 x 200 pt, rx=24 pt, y=134..334 pt */
  .pod {{
    position: absolute;
    top: 134px;
    width: 178px;
    height: 200px;
    border-radius: 24px;
  }}

  .pod-left {{
    left: 96px;
    background:
      radial-gradient(140px 110px at 50% 34%, rgba(255, 255, 255, 0.98) 0%, rgba(255, 255, 255, 0) 75%),
      linear-gradient(180deg, rgba(255, 255, 255, 0.96) 0%, rgba(250, 252, 255, 0.91) 100%);
    border: 1px solid rgba(15, 23, 42, 0.082);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 1),
      inset 0 -1px 0 rgba(15, 23, 42, 0.025),
      0 1px 2px rgba(15, 23, 42, 0.04),
      0 6px 16px -4px rgba(15, 23, 42, 0.055),
      0 16px 30px -12px rgba(30, 64, 175, 0.085);
  }}

  .pod-right {{
    left: 386px;
    background: linear-gradient(180deg, rgba(239, 246, 255, 0.68) 0%, rgba(235, 244, 255, 0.58) 100%);
    box-shadow:
      inset 0 0 26px rgba(59, 130, 246, 0.068),
      inset 0 1px 0 rgba(255, 255, 255, 0.80),
      0 8px 22px -12px rgba(37, 99, 235, 0.09);
  }}

  /* Center directional medallion: 44 x 44 pt centered at (330, 216) */
  .medallion {{
    position: absolute;
    left: 308px;
    top: 194px;
    width: 44px;
    height: 44px;
    border-radius: 999px;
    background: linear-gradient(180deg, #FFFFFF 0%, #F5F9FF 100%);
    border: 1px solid rgba(37, 99, 235, 0.22);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 1),
      0 0 0 4px rgba(59, 130, 246, 0.055),
      0 2px 5px rgba(15, 23, 42, 0.05),
      0 8px 18px -4px rgba(37, 99, 235, 0.22);
    display: flex;
    align-items: center;
    justify-content: center;
  }}
</style>
</head>
<body>
  <div class="canvas">
    <!-- Precision radial-faded architectural dot matrix (cleanly excluded inside pods) -->
    <svg class="svg-layer" viewBox="0 0 {DMG_WIDTH_PT} {DMG_HEIGHT_PT}" xmlns="http://www.w3.org/2000/svg">
      <defs>
        <pattern id="dot-grid" x="2" y="4" width="16" height="16" patternUnits="userSpaceOnUse">
          <circle cx="8" cy="8" r="0.88" fill="#0F172A" />
        </pattern>
        <radialGradient id="dot-fade" cx="50%" cy="54%" rx="44%" ry="42%">
          <stop offset="0%" stop-color="#FFFFFF" stop-opacity="1" />
          <stop offset="58%" stop-color="#FFFFFF" stop-opacity="0.72" />
          <stop offset="86%" stop-color="#FFFFFF" stop-opacity="0.18" />
          <stop offset="100%" stop-color="#FFFFFF" stop-opacity="0" />
        </radialGradient>
        <mask id="dot-mask">
          <rect width="{DMG_WIDTH_PT}" height="{DMG_HEIGHT_PT}" fill="url(#dot-fade)" />
          <!-- Exclude inside of both pods and a small halo so dots stay strictly on studio canvas -->
          <rect x="94" y="132" width="182" height="204" rx="25" fill="#000000" />
          <rect x="384" y="132" width="182" height="204" rx="25" fill="#000000" />
        </mask>

        <!-- Horizontal flow hairline gradients around center medallion -->
        <linearGradient id="flow-left" x1="278" y1="216" x2="303" y2="216" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#3B82F6" stop-opacity="0" />
          <stop offset="100%" stop-color="#3B82F6" stop-opacity="0.34" />
        </linearGradient>
        <linearGradient id="flow-right" x1="357" y1="216" x2="382" y2="216" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#3B82F6" stop-opacity="0.36" />
          <stop offset="100%" stop-color="#3B82F6" stop-opacity="0" />
        </linearGradient>
      </defs>

      <!-- Architectural dot field (~6.4% opacity, fading cleanly to 0 at edges & inside cards) -->
      <rect width="{DMG_WIDTH_PT}" height="{DMG_HEIGHT_PT}" fill="url(#dot-grid)" opacity="0.064" mask="url(#dot-mask)" />
    </svg>

    <!-- Header -->
    <div class="header">
      <div class="title">Profile Isolator</div>
      <div class="subtitle">Drag to Applications</div>
    </div>

    <!-- Left & Right Showcase Pods -->
    <div class="pod pod-left"></div>
    <div class="pod pod-right"></div>

    <!-- Vector overlays: crisp seamless SVG dashed border for drop zone + subtle flow hairlines -->
    <svg class="svg-layer" viewBox="0 0 {DMG_WIDTH_PT} {DMG_HEIGHT_PT}" xmlns="http://www.w3.org/2000/svg">
      <!-- Mathematically uniform dashed rounded rect via pathLength=640 (64 equal cycles of 5.4 + 4.6) -->
      <rect
        x="386.75"
        y="134.75"
        width="176.5"
        height="198.5"
        rx="23.25"
        ry="23.25"
        fill="none"
        stroke="rgba(59, 130, 246, 0.42)"
        stroke-width="1.5"
        pathLength="640"
        stroke-dasharray="5.4 4.6"
        stroke-linecap="round"
      />

      <!-- Clean fading horizontal flow hairlines linking pods across (330, 216) -->
      <line x1="278" y1="216" x2="303" y2="216" stroke="url(#flow-left)" stroke-width="1.35" stroke-linecap="round" />
      <line x1="357" y1="216" x2="382" y2="216" stroke="url(#flow-right)" stroke-width="1.35" stroke-linecap="round" />
    </svg>

    <!-- Frosted Circular Medallion with Minimalist Right Arrow -->
    <div class="medallion">
      <svg width="20" height="20" viewBox="0 0 20 20" fill="none" xmlns="http://www.w3.org/2000/svg">
        <path
          d="M4.25 10H15.25"
          stroke="#2563EB"
          stroke-width="2"
          stroke-linecap="round"
        />
        <path
          d="M10.75 5.5L15.25 10L10.75 14.5"
          stroke="#2563EB"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      </svg>
    </div>
  </div>
</body>
</html>
"""


def build_nsis_sidebar_html(icon_data_uri: str) -> str:
    """
    164 x 314 px NSIS Welcome/Finish sidebar artwork.
    Rich deep sapphire-to-midnight vertical gradient, real app icon squircle,
    crisp white wordmark, subtle accent hairline, and faint layered-card motif.
    """
    w, h = SIDEBAR_SIZE
    return f"""<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<style>
  * {{
    box-sizing: border-box;
    margin: 0;
    padding: 0;
  }}
  html, body {{
    width: {w}px;
    height: {h}px;
    overflow: hidden;
    background: #0F172A;
    -webkit-font-smoothing: antialiased;
    text-rendering: geometricPrecision;
  }}
  .sidebar {{
    position: relative;
    width: {w}px;
    height: {h}px;
    background:
      radial-gradient(155px 145px at 22px 24px, rgba(96, 165, 250, 0.36) 0%, rgba(59, 130, 246, 0.14) 48%, rgba(37, 99, 235, 0) 78%),
      radial-gradient(108px 108px at 82px 92px, rgba(147, 197, 253, 0.24) 0%, rgba(59, 130, 246, 0.06) 58%, rgba(15, 23, 42, 0) 82%),
      linear-gradient(172deg, #2563EB 0%, #1D4ED8 24%, #1E3A8A 56%, #111D3B 82%, #0F172A 100%);
  }}
  .motif-svg {{
    position: absolute;
    inset: 0;
    width: {w}px;
    height: {h}px;
  }}
  .icon-wrap {{
    position: absolute;
    left: 48px;
    top: 58px;
    width: 68px;
    height: 68px;
    display: flex;
    align-items: center;
    justify-content: center;
  }}
  .icon-img {{
    width: 68px;
    height: 68px;
    display: block;
    filter:
      drop-shadow(0 12px 18px rgba(7, 13, 30, 0.50))
      drop-shadow(0 2px 5px rgba(7, 13, 30, 0.34));
  }}
  .wordmark {{
    position: absolute;
    top: 146px;
    left: 0;
    width: {w}px;
    padding: 0 12px;
    text-align: center;
    font-family: {FONT_UI};
    font-size: 14.5px;
    font-weight: 600;
    line-height: 19px;
    letter-spacing: -0.015em;
    color: #F8FAFC;
    text-shadow: 0 1px 3px rgba(7, 13, 30, 0.34);
  }}
  .accent-line {{
    position: absolute;
    top: 176px;
    left: 68px;
    width: 28px;
    height: 1.5px;
    border-radius: 99px;
    background: linear-gradient(
      90deg,
      rgba(147, 197, 253, 0.08) 0%,
      rgba(147, 197, 253, 0.45) 22%,
      rgba(147, 197, 253, 0.45) 78%,
      rgba(147, 197, 253, 0.08) 100%
    );
  }}
  /* Subtle inner right hairline for crisp junction with white NSIS wizard pane */
  .right-edge {{
    position: absolute;
    top: 0;
    right: 0;
    width: 1px;
    height: {h}px;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.14) 0%, rgba(255, 255, 255, 0.05) 100%);
  }}
</style>
</head>
<body>
  <div class="sidebar">
    <!-- Delicate layered-card architectural motif echoing app icon (opacity ~0.08) -->
    <svg class="motif-svg" viewBox="0 0 {w} {h}" fill="none" xmlns="http://www.w3.org/2000/svg">
      <defs>
        <radialGradient id="motif-mask-grad" cx="56%" cy="88%" r="54%">
          <stop offset="0%" stop-color="#FFFFFF" stop-opacity="1" />
          <stop offset="72%" stop-color="#FFFFFF" stop-opacity="0.55" />
          <stop offset="100%" stop-color="#FFFFFF" stop-opacity="0" />
        </radialGradient>
        <mask id="motif-mask">
          <rect width="{w}" height="{h}" fill="url(#motif-mask-grad)" />
        </mask>
        <pattern id="sidebar-dots" width="12" height="12" patternUnits="userSpaceOnUse">
          <circle cx="6" cy="6" r="0.65" fill="#93C5FD" />
        </pattern>
        <radialGradient id="top-dot-mask-grad" cx="25%" cy="18%" r="55%">
          <stop offset="0%" stop-color="#FFFFFF" stop-opacity="1" />
          <stop offset="100%" stop-color="#FFFFFF" stop-opacity="0" />
        </radialGradient>
        <mask id="top-dot-mask">
          <rect width="{w}" height="150" fill="url(#top-dot-mask-grad)" />
        </mask>
      </defs>

      <!-- Whisper-faint atmospheric dot grid in top-left glow -->
      <rect width="{w}" height="150" fill="url(#sidebar-dots)" opacity="0.11" mask="url(#top-dot-mask)" />

      <!-- Staggered layered profile cards near bottom -->
      <g mask="url(#motif-mask)">
        <rect x="20" y="214" width="96" height="72" rx="15" fill="#FFFFFF" fill-opacity="0.045" stroke="#BFDBFE" stroke-opacity="0.13" stroke-width="1" />
        <rect x="34" y="228" width="104" height="76" rx="16" fill="#FFFFFF" fill-opacity="0.065" stroke="#BFDBFE" stroke-opacity="0.16" stroke-width="1" />
        <rect x="48" y="244" width="112" height="80" rx="17" fill="#FFFFFF" fill-opacity="0.085" stroke="#DBEAFE" stroke-opacity="0.20" stroke-width="1" />
        <!-- Faint horizontal content lines inside front card -->
        <rect x="66" y="268" width="64" height="4.5" rx="2.25" fill="#DBEAFE" fill-opacity="0.15" />
        <rect x="66" y="280" width="64" height="4.5" rx="2.25" fill="#DBEAFE" fill-opacity="0.11" />
        <rect x="66" y="292" width="42" height="4.5" rx="2.25" fill="#DBEAFE" fill-opacity="0.09" />
      </g>
    </svg>

    <div class="icon-wrap">
      <img class="icon-img" src="{icon_data_uri}" alt="Profile Isolator" />
    </div>
    <div class="wordmark">Profile Isolator</div>
    <div class="accent-line"></div>
    <div class="right-edge"></div>
  </div>
</body>
</html>
"""


def build_nsis_header_html(icon_data_uri: str) -> str:
    """
    150 x 57 px NSIS right-aligned header banner.
    Left edge (x=0..24) MUST be 100% pure #FFFFFF so it blends seamlessly with
    the white NSIS header bar with zero visible vertical seam.
    """
    w, h = HEADER_SIZE
    return f"""<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<style>
  * {{
    box-sizing: border-box;
    margin: 0;
    padding: 0;
  }}
  html, body {{
    width: {w}px;
    height: {h}px;
    overflow: hidden;
    background: #FFFFFF;
  }}
  .header {{
    position: relative;
    width: {w}px;
    height: {h}px;
    background:
      radial-gradient(64px 52px at 120px 28px, rgba(59, 130, 246, 0.085) 0%, rgba(59, 130, 246, 0.025) 55%, rgba(255, 255, 255, 0) 82%),
      linear-gradient(90deg, #FFFFFF 0%, #FFFFFF 22%, #F8FBFF 58%, #EEF4FF 100%);
  }}
  /* Guarantee absolute pure #FFFFFF left blend zone (x=0..18) */
  .left-guard {{
    position: absolute;
    left: 0;
    top: 0;
    width: 18px;
    height: {h}px;
    background: #FFFFFF;
  }}
  .icon-img {{
    position: absolute;
    left: 98px;
    top: 10px;
    width: 36px;
    height: 36px;
    display: block;
    filter:
      drop-shadow(0 3px 6px rgba(37, 99, 235, 0.16))
      drop-shadow(0 1px 2px rgba(15, 23, 42, 0.08));
  }}
</style>
</head>
<body>
  <div class="header">
    <div class="left-guard"></div>
    <img class="icon-img" src="{icon_data_uri}" alt="Profile Isolator" />
  </div>
</body>
</html>
"""


def build_dmg_preview_html(bg_data_uri: str, icon_data_uri: str) -> str:
    """
    Realistic macOS Finder DMG window simulation (660 x 428 pt @2x inside a
    light studio presentation frame) compositing our REAL background.png,
    our REAL 128x128pt icon.png at (185, 216), and a realistic macOS blue
    Applications folder symlink icon at (475, 216) with dark 16pt labels.
    """
    return f"""<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<style>
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  html, body {{
    width: 740px;
    height: 508px;
    overflow: hidden;
    background: linear-gradient(145deg, #DCE4F0 0%, #CFD9E8 100%);
    display: flex;
    align-items: center;
    justify-content: center;
    font-family: {FONT_UI};
    -webkit-font-smoothing: antialiased;
  }}

  .window {{
    width: 660px;
    height: 428px;
    border-radius: 12px;
    overflow: hidden;
    background: #FFFFFF;
    box-shadow:
      0 0 0 0.5px rgba(15, 23, 42, 0.18),
      0 22px 54px -10px rgba(15, 23, 42, 0.30),
      0 6px 16px -4px rgba(15, 23, 42, 0.14);
  }}

  /* Native macOS 28pt titlebar */
  .titlebar {{
    position: relative;
    width: 660px;
    height: 28px;
    background: linear-gradient(180deg, #F8F9FB 0%, #ECEEF2 100%);
    border-bottom: 1px solid rgba(15, 23, 42, 0.10);
    display: flex;
    align-items: center;
    justify-content: center;
  }}
  .traffic-lights {{
    position: absolute;
    left: 11px;
    top: 8px;
    display: flex;
    gap: 8px;
  }}
  .dot {{
    width: 12px;
    height: 12px;
    border-radius: 50%;
  }}
  .dot-close {{ background: #FF5F57; box-shadow: inset 0 0 0 0.5px rgba(0,0,0,0.16); }}
  .dot-min   {{ background: #FEBC2E; box-shadow: inset 0 0 0 0.5px rgba(0,0,0,0.14); }}
  .dot-max   {{ background: #28C840; box-shadow: inset 0 0 0 0.5px rgba(0,0,0,0.14); }}
  .win-title {{
    font-size: 13px;
    font-weight: 600;
    color: #1D1D1F;
    letter-spacing: -0.01em;
  }}

  /* 660 x 400 Finder icon-view content area */
  .content {{
    position: relative;
    width: 660px;
    height: 400px;
    background-image: url("{bg_data_uri}");
    background-size: 660px 400px;
    background-repeat: no-repeat;
  }}

  /* Finder 128x128 icon slots centered at (185, 216) and (475, 216) */
  .finder-item {{
    position: absolute;
    width: 160px;
    display: flex;
    flex-direction: column;
    align-items: center;
  }}
  .item-app {{
    left: 105px; /* center = 105 + 80 = 185 */
    top: 152px;  /* 128px icon spans y=152..280 -> center y=216 */
  }}
  .item-apps {{
    left: 395px; /* center = 395 + 80 = 475 */
    top: 152px;
  }}

  .app-icon-box {{
    width: 128px;
    height: 128px;
    display: flex;
    align-items: center;
    justify-content: center;
  }}
  .app-icon {{
    /* Full-bleed icon.icns inside 128x128 Finder icon cell */
    width: 118px;
    height: 118px;
    filter: drop-shadow(0 6px 12px rgba(15, 23, 42, 0.22));
  }}

  .folder-icon-box {{
    position: relative;
    width: 128px;
    height: 128px;
    display: flex;
    align-items: center;
    justify-content: center;
  }}

  .finder-label {{
    margin-top: 7px;
    font-size: 15.5px;
    font-weight: 500;
    line-height: 19px;
    letter-spacing: -0.01em;
    color: #1D1D1F;
    text-align: center;
    white-space: nowrap;
  }}
</style>
</head>
<body>
  <div class="window">
    <div class="titlebar">
      <div class="traffic-lights">
        <span class="dot dot-close"></span>
        <span class="dot dot-min"></span>
        <span class="dot dot-max"></span>
      </div>
      <div class="win-title">Profile Isolator</div>
    </div>
    <div class="content">
      <!-- Real app icon centered at (185, 216) -->
      <div class="finder-item item-app">
        <div class="app-icon-box">
          <img class="app-icon" src="{icon_data_uri}" alt="Profile Isolator" />
        </div>
        <div class="finder-label">Profile Isolator</div>
      </div>

      <!-- Realistic macOS Applications folder symlink centered at (475, 216) -->
      <div class="finder-item item-apps">
        <div class="folder-icon-box">
          <svg width="118" height="108" viewBox="0 0 116 106" fill="none" xmlns="http://www.w3.org/2000/svg" style="filter: drop-shadow(0 6px 11px rgba(15, 23, 42, 0.20));">
            <defs>
              <linearGradient id="folder-back" x1="58" y1="8" x2="58" y2="96" gradientUnits="userSpaceOnUse">
                <stop offset="0%" stop-color="#6AC4FA" />
                <stop offset="100%" stop-color="#3B9EE8" />
              </linearGradient>
              <linearGradient id="folder-front" x1="58" y1="22" x2="58" y2="98" gradientUnits="userSpaceOnUse">
                <stop offset="0%" stop-color="#7FD0FF" />
                <stop offset="48%" stop-color="#58B6F6" />
                <stop offset="100%" stop-color="#3D9EE8" />
              </linearGradient>
            </defs>
            <!-- Folder back tab -->
            <path d="M12 10H41C44.5 10 47.2 12 49.5 15.2L53 19.5H104C108.4 19.5 112 23.1 112 27.5V88C112 92.4 108.4 96 104 96H12C7.6 96 4 92.4 4 88V18C4 13.6 7.6 10 12 10Z" fill="url(#folder-back)" />
            <!-- Folder front body -->
            <rect x="4" y="23" width="108" height="75" rx="9" fill="url(#folder-front)" />
            <rect x="4.5" y="23.5" width="107" height="74" rx="8.5" stroke="rgba(255,255,255,0.42)" stroke-width="1" />
            <!-- Subtle bottom grooves -->
            <line x1="6" y1="90" x2="110" y2="90" stroke="rgba(20,85,155,0.16)" stroke-width="1" />
            <line x1="6" y1="93" x2="110" y2="93" stroke="rgba(255,255,255,0.22)" stroke-width="1" />
            <!-- Embossed Applications 'A' icon glyph -->
            <g opacity="0.42" stroke="#125FA3" stroke-width="3.6" stroke-linecap="round" stroke-linejoin="round">
              <path d="M58 41L41 74" />
              <path d="M58 41L75 74" />
              <path d="M44 65H72" />
            </g>
            <!-- macOS symlink curved arrow badge -->
            <g transform="translate(8, 70)">
              <rect x="0" y="0" width="24" height="24" rx="6" fill="#FFFFFF" fill-opacity="0.96" stroke="rgba(15,23,42,0.14)" stroke-width="0.8" />
              <path d="M7.5 16.5C8 11.8 10.6 9.5 15.5 9.5M15.5 9.5L12.3 6.5M15.5 9.5L12.3 12.5" stroke="#1D1D1F" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
            </g>
          </svg>
        </div>
        <div class="finder-label">Applications</div>
      </div>
    </div>
  </div>
</body>
</html>
"""


def build_nsis_preview_html(
    sidebar_data_uri: str,
    header_data_uri: str,
    icon_data_uri: str,
) -> str:
    """
    Side-by-side realistic Windows 11 NSIS installer mockup:
      - Left: Welcome Page with real 164x314 sidebar.bmp
      - Right: Choose Install Location Page with real 150x57 header.bmp flush right
        against a pure #FFFFFF top header bar (verifying seamless white junction).
    """
    return f"""<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<style>
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  html, body {{
    width: 1086px;
    height: 468px;
    overflow: hidden;
    background: linear-gradient(145deg, #DCE4F0 0%, #CFD9E8 100%);
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 28px;
    font-family: {FONT_UI};
    -webkit-font-smoothing: antialiased;
  }}

  .nsis-win {{
    width: 497px;
    height: 388px;
    border-radius: 8px;
    overflow: hidden;
    background: #F0F0F0;
    display: flex;
    flex-direction: column;
    box-shadow:
      0 0 0 1px rgba(15, 23, 42, 0.16),
      0 20px 44px -10px rgba(15, 23, 42, 0.28),
      0 4px 12px -2px rgba(15, 23, 42, 0.12);
  }}

  .win-titlebar {{
    height: 31px;
    background: #FFFFFF;
    border-bottom: 1px solid #E5E7EB;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 0 0 10px;
    flex-shrink: 0;
  }}
  .win-title-left {{
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: #1F2937;
  }}
  .win-title-left img {{
    width: 15px;
    height: 15px;
    border-radius: 3px;
  }}
  .win-controls {{
    display: flex;
    height: 31px;
  }}
  .win-ctrl {{
    width: 38px;
    height: 31px;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 11px;
    color: #4B5563;
  }}

  /* Welcome page body: exact 314px height for 164x314 sidebar.bmp */
  .welcome-body {{
    display: flex;
    height: 314px;
    background: #FFFFFF;
    flex-shrink: 0;
  }}
  .sidebar-img {{
    width: 164px;
    height: 314px;
    display: block;
    flex-shrink: 0;
  }}
  .welcome-content {{
    flex: 1;
    padding: 22px 24px 18px 22px;
    color: #111827;
  }}
  .welcome-h1 {{
    font-family: {FONT_UI};
    font-size: 16.5px;
    font-weight: 600;
    line-height: 22px;
    letter-spacing: -0.02em;
    color: #0F172A;
    margin-bottom: 14px;
  }}
  .welcome-p {{
    font-size: 11.5px;
    line-height: 17px;
    color: #374151;
    margin-bottom: 12px;
  }}

  /* Interior page header: 57px white content + 1px bottom bevel below header.bmp */
  .inner-header {{
    height: 58px;
    width: 497px;
    background: #FFFFFF;
    border-bottom: 1px solid #DCDCDC;
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-shrink: 0;
  }}
  .inner-header-text {{
    padding: 0 12px 0 20px;
  }}
  .inner-header-title {{
    font-size: 12.5px;
    font-weight: 600;
    color: #0F172A;
    margin-bottom: 3px;
  }}
  .inner-header-sub {{
    font-size: 11px;
    color: #4B5563;
  }}
  .header-img {{
    width: 150px;
    height: 57px;
    display: block;
    flex-shrink: 0;
  }}

  .inner-body {{
    height: 256px;
    background: #F3F4F6;
    padding: 18px 22px;
    font-size: 11.5px;
    color: #374151;
    line-height: 17px;
    flex-shrink: 0;
  }}
  .group-box {{
    margin-top: 22px;
    border: 1px solid #D1D5DB;
    border-radius: 4px;
    background: #F9FAFB;
    padding: 14px 12px 12px;
    position: relative;
  }}
  .group-label {{
    position: absolute;
    top: -8px;
    left: 10px;
    background: #F3F4F6;
    padding: 0 5px;
    font-size: 11px;
    color: #374151;
  }}
  .path-row {{
    display: flex;
    gap: 8px;
    align-items: center;
  }}
  .path-input {{
    flex: 1;
    height: 24px;
    background: #FFFFFF;
    border: 1px solid #9CA3AF;
    border-radius: 3px;
    padding: 0 8px;
    font-size: 11px;
    color: #111827;
    display: flex;
    align-items: center;
  }}
  .win-btn {{
    min-width: 74px;
    height: 24px;
    border-radius: 4px;
    border: 1px solid #C6CBD2;
    background: #FFFFFF;
    font-size: 11.5px;
    color: #111827;
    display: flex;
    align-items: center;
    justify-content: center;
  }}
  .win-btn-primary {{
    background: #2563EB;
    border-color: #1D4ED8;
    color: #FFFFFF;
    font-weight: 500;
  }}
  .space-info {{
    margin-top: 52px;
    font-size: 11px;
    color: #4B5563;
  }}

  .nsis-footer {{
    height: 43px;
    background: #F0F0F0;
    border-top: 1px solid #DCDCDC;
    padding: 0 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-shrink: 0;
  }}
  .footer-brand {{
    font-size: 10.5px;
    color: #9CA3AF;
  }}
  .footer-btns {{
    display: flex;
    gap: 8px;
  }}
</style>
</head>
<body>
  <!-- Left: NSIS Welcome Page (sidebar.bmp = 164x314) -->
  <div class="nsis-win">
    <div class="win-titlebar">
      <div class="win-title-left">
        <img src="{icon_data_uri}" alt="" />
        <span>Profile Isolator Setup</span>
      </div>
      <div class="win-controls">
        <div class="win-ctrl">—</div>
        <div class="win-ctrl">×</div>
      </div>
    </div>
    <div class="welcome-body">
      <img class="sidebar-img" src="{sidebar_data_uri}" alt="Sidebar" />
      <div class="welcome-content">
        <div class="welcome-h1">Welcome to Profile Isolator Setup</div>
        <div class="welcome-p">
          Setup will guide you through the installation of Profile Isolator.
        </div>
        <div class="welcome-p">
          It is recommended that you close all other applications before starting Setup.
          This will make it possible to update relevant system files without having to reboot your computer.
        </div>
        <div class="welcome-p">Click Next to continue.</div>
      </div>
    </div>
    <div class="nsis-footer">
      <div class="footer-brand">Profile Isolator</div>
      <div class="footer-btns">
        <div class="win-btn win-btn-primary">Next &gt;</div>
        <div class="win-btn">Cancel</div>
      </div>
    </div>
  </div>

  <!-- Right: NSIS Choose Install Location Page (header.bmp = 150x57 flush right) -->
  <div class="nsis-win">
    <div class="win-titlebar">
      <div class="win-title-left">
        <img src="{icon_data_uri}" alt="" />
        <span>Profile Isolator Setup</span>
      </div>
      <div class="win-controls">
        <div class="win-ctrl">—</div>
        <div class="win-ctrl">×</div>
      </div>
    </div>
    <div class="inner-header">
      <div class="inner-header-text">
        <div class="inner-header-title">Choose Install Location</div>
        <div class="inner-header-sub">Choose the folder in which to install Profile Isolator.</div>
      </div>
      <img class="header-img" src="{header_data_uri}" alt="Header" />
    </div>
    <div class="inner-body">
      <div>Setup will install Profile Isolator in the following folder. To install in a different folder, click Browse and select another folder.</div>
      <div class="group-box">
        <div class="group-label">Destination Folder</div>
        <div class="path-row">
          <div class="path-input">C:\\Users\\Developer\\AppData\\Local\\Profile Isolator</div>
          <div class="win-btn">Browse...</div>
        </div>
      </div>
      <div class="space-info">Space required: 18.4 MB</div>
    </div>
    <div class="nsis-footer">
      <div class="footer-brand">Profile Isolator</div>
      <div class="footer-btns">
        <div class="win-btn">&lt; Back</div>
        <div class="win-btn win-btn-primary">Install</div>
        <div class="win-btn">Cancel</div>
      </div>
    </div>
  </div>
</body>
</html>
"""


def verify_png_phys(path: Path, expected_size: tuple[int, int]) -> tuple[float, float]:
    """Verify exact dimensions, RGB mode, Pillow DPI, and raw PNG pHYs chunk."""
    with Image.open(path) as img:
        assert img.format == "PNG", f"Expected PNG, got {img.format}"
        assert img.mode == "RGB", f"Expected RGB PNG, got {img.mode}"
        assert img.size == expected_size, f"Expected {expected_size}, got {img.size}"
        dpi = img.info.get("dpi")
        assert dpi is not None, "Missing DPI metadata in PNG"
        dpi_x, dpi_y = float(dpi[0]), float(dpi[1])
        assert 144.0 < dpi_x <= 145.0, f"dpi_x out of (144.0, 145.0]: {dpi_x}"
        assert 144.0 < dpi_y <= 145.0, f"dpi_y out of (144.0, 145.0]: {dpi_y}"

    # Also verify raw PNG pHYs chunk with stdlib struct (matches CI verification)
    data = path.read_bytes()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", "Invalid PNG signature"
    offset = 8
    phys_found = False
    while offset < len(data):
        length, chunk_type = struct.unpack(">I4s", data[offset : offset + 8])
        chunk_data = data[offset + 8 : offset + 8 + length]
        if chunk_type == b"pHYs":
            ppu_x, ppu_y, unit = struct.unpack(">IIB", chunk_data)
            assert unit == 1, f"pHYs unit must be 1 (meters), got {unit}"
            raw_dpi_x = ppu_x * 0.0254
            raw_dpi_y = ppu_y * 0.0254
            assert 144.0 < raw_dpi_x <= 145.0, f"raw pHYs dpi_x={raw_dpi_x}"
            assert 144.0 < raw_dpi_y <= 145.0, f"raw pHYs dpi_y={raw_dpi_y}"
            phys_found = True
            break
        offset += 12 + length
    assert phys_found, "PNG missing pHYs chunk"
    return dpi_x, dpi_y


def verify_bmp_24bit(
    path: Path,
    expected_size: tuple[int, int],
    require_white_left_edge: bool = False,
) -> None:
    """Verify exact dimensions, uncompressed 24-bit RGB BMP header, and optional left edge."""
    with Image.open(path) as img:
        assert img.format == "BMP", f"Expected BMP, got {img.format}"
        assert img.mode == "RGB", f"Expected RGB BMP, got {img.mode}"
        assert img.size == expected_size, f"Expected {expected_size}, got {img.size}"
        if require_white_left_edge:
            px = img.load()
            for x in range(10):
                for y in range(expected_size[1]):
                    assert px[x, y] == (255, 255, 255), (
                        f"Header left edge pixel ({x}, {y}) is {px[x, y]}, expected pure white"
                    )

    data = path.read_bytes()
    assert data[:2] == b"BM", "Invalid BMP signature"
    width, height, planes, bpp, compression = struct.unpack("<iiHHI", data[18:34])
    assert width == expected_size[0], f"BMP width={width}, expected {expected_size[0]}"
    assert abs(height) == expected_size[1], f"BMP height={height}, expected {expected_size[1]}"
    assert planes == 1, f"BMP planes={planes}"
    assert bpp == 24, f"BMP bpp={bpp}, expected 24"
    assert compression == 0, f"BMP compression={compression}, expected 0 (BI_RGB)"


def generate_assets(repo_desktop: Path, preview_dir: Path | None = None) -> None:
    tauri_dir = repo_desktop / "src-tauri"
    icon_path = tauri_dir / "icons" / "icon.png"
    if not icon_path.is_file():
        raise FileNotFoundError(f"Missing app icon: {icon_path}")

    dmg_dir = tauri_dir / "dmg"
    nsis_dir = tauri_dir / "nsis"
    dmg_dir.mkdir(parents=True, exist_ok=True)
    nsis_dir.mkdir(parents=True, exist_ok=True)

    dmg_bg_path = dmg_dir / "background.png"
    sidebar_path = nsis_dir / "sidebar.bmp"
    header_path = nsis_dir / "header.bmp"

    icon_uri = _file_to_data_uri(icon_path, "image/png")

    with sync_playwright() as p:
        browser = p.chromium.launch()
        try:
            # 1. macOS DMG background (1320 x 800 RGB PNG, dpi=144.07)
            dmg_img = _render_html(
                browser,
                build_dmg_background_html(),
                width=DMG_WIDTH_PT,
                height=DMG_HEIGHT_PT,
                device_scale_factor=DMG_SCALE,
            ).convert("RGB")
            dmg_img.save(dmg_bg_path, format="PNG", dpi=DMG_DPI, optimize=True)

            # 2. Windows NSIS sidebar (164 x 314 24-bit RGB BMP)
            sidebar_hi = _render_html(
                browser,
                build_nsis_sidebar_html(icon_uri),
                width=SIDEBAR_SIZE[0],
                height=SIDEBAR_SIZE[1],
                device_scale_factor=NSIS_SUPERSAMPLE,
            ).convert("RGB")
            sidebar_img = sidebar_hi.resize(SIDEBAR_SIZE, Image.Resampling.LANCZOS)
            sidebar_img.save(sidebar_path, format="BMP")

            # 3. Windows NSIS header (150 x 57 24-bit RGB BMP, pure white left edge)
            header_hi = _render_html(
                browser,
                build_nsis_header_html(icon_uri),
                width=HEADER_SIZE[0],
                height=HEADER_SIZE[1],
                device_scale_factor=NSIS_SUPERSAMPLE,
            ).convert("RGB")
            header_img = header_hi.resize(HEADER_SIZE, Image.Resampling.LANCZOS)
            header_img.save(header_path, format="BMP")

            # Strict format verification on committed outputs
            dpi_x, dpi_y = verify_png_phys(
                dmg_bg_path, (DMG_WIDTH_PT * DMG_SCALE, DMG_HEIGHT_PT * DMG_SCALE)
            )
            verify_bmp_24bit(sidebar_path, SIDEBAR_SIZE)
            verify_bmp_24bit(header_path, HEADER_SIZE, require_white_left_edge=True)

            print(
                f"OK {dmg_bg_path}: {DMG_WIDTH_PT * DMG_SCALE}x{DMG_HEIGHT_PT * DMG_SCALE} "
                f"RGB PNG, dpi=({dpi_x:.4f}, {dpi_y:.4f}), {dmg_bg_path.stat().st_size} bytes"
            )
            print(
                f"OK {sidebar_path}: {SIDEBAR_SIZE[0]}x{SIDEBAR_SIZE[1]} "
                f"24-bit RGB BMP, {sidebar_path.stat().st_size} bytes"
            )
            print(
                f"OK {header_path}: {HEADER_SIZE[0]}x{HEADER_SIZE[1]} "
                f"24-bit RGB BMP, {header_path.stat().st_size} bytes"
            )

            # Optional realistic preview mockups (written outside git repo)
            if preview_dir is not None:
                preview_dir.mkdir(parents=True, exist_ok=True)

                dmg_preview_path = preview_dir / "dmg-preview-simulated.png"
                dmg_preview = _render_html(
                    browser,
                    build_dmg_preview_html(
                        _file_to_data_uri(dmg_bg_path, "image/png"),
                        icon_uri,
                    ),
                    width=740,
                    height=508,
                    device_scale_factor=2,
                ).convert("RGB")
                dmg_preview.save(dmg_preview_path, format="PNG", optimize=True)

                nsis_preview_path = preview_dir / "nsis-preview-simulated.png"
                nsis_preview = _render_html(
                    browser,
                    build_nsis_preview_html(
                        _bmp_to_png_data_uri(sidebar_path),
                        _bmp_to_png_data_uri(header_path),
                        icon_uri,
                    ),
                    width=1086,
                    height=468,
                    device_scale_factor=2,
                ).convert("RGB")
                nsis_preview.save(nsis_preview_path, format="PNG", optimize=True)

                print(f"OK preview: {dmg_preview_path} ({dmg_preview_path.stat().st_size} bytes)")
                print(f"OK preview: {nsis_preview_path} ({nsis_preview_path.stat().st_size} bytes)")
        finally:
            browser.close()


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Generate macOS DMG and Windows NSIS installer artwork for Profile Isolator."
    )
    parser.add_argument(
        "--preview-dir",
        type=Path,
        default=None,
        help="Optional directory outside the repository to write simulated installer preview PNGs.",
    )
    args = parser.parse_args()
    generate_assets(Path(__file__).resolve().parent, preview_dir=args.preview_dir)


if __name__ == "__main__":
    main()
