#!/usr/bin/env python3
"""
EXOSHELL — Pure-Python Silhouette Value Separation & PNG Contrast Analyzer (WS8)

Implements automated 3:1 foreground/background silhouette contrast verification
per `docs/04-aaa-art-pipeline.md` (Rule 1: 30/60/10 Value Separation & Section 5:
Silhouette & Contrast Linter).

Zero third-party dependencies (pure Python 3 stdlib: struct, zlib, math).
Uses IEC 61966-2-1 sRGB-to-linear luminance and WCAG 2.x relative luminance
contrast ratio:

    CR = (max(L_fg, L_bg) + 0.05) / (min(L_fg, L_bg) + 0.05)

which evaluates figure-ground separation symmetrically for both bright/rim-lit
fighters on dark backdrops and dark silhouettes against backlit mist, while
preventing dark-on-dark false positives via the 0.05 optical flare floor.
"""

from __future__ import annotations

import argparse
import math
import struct
import sys
import tempfile
import zlib
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Sequence

PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"

# Precomputed IEC 61966-2-1 sRGB -> linear LUT for 8-bit channel values (0..255).
SRGB_TO_LINEAR_LUT: tuple[float, ...] = tuple(
    (c / 255.0) / 12.92
    if (c / 255.0) <= 0.04045
    else (((c / 255.0) + 0.055) / 1.055) ** 2.4
    for c in range(256)
)


@dataclass(frozen=True)
class PngImage:
    width: int
    height: int
    rgb: bytearray  # Contiguous width * height * 3 bytes (8-bit sRGB)


@dataclass(frozen=True)
class FighterContrastMetrics:
    slot: str
    silhouette_pixels: int
    rim_pixels: int
    halo_pixels: int
    bbox_px: tuple[int, int, int, int]  # (x, y, w, h)
    fg_mean_luminance: float
    fg_rim_mean_luminance: float
    fg_p75_luminance: float
    fg_srgb_luma_pct: float
    bg_behind_luminance: float
    bg_halo_luminance: float
    bg_local_luminance: float
    bg_srgb_luma_pct: float
    body_contrast_ratio: float
    bg_behind_contrast_ratio: float
    halo_contrast_ratio: float
    rim_contrast_ratio: float
    per_pixel_mean_contrast_ratio: float
    effective_contrast_ratio: float
    passed: bool
    failure_reason: str = ""


@dataclass(frozen=True)
class CaptureContrastResult:
    width: int
    height: int
    min_contrast_required: float
    contrast_metric: str
    fighters: dict[str, FighterContrastMetrics]
    min_fighter_contrast_ratio: float
    mean_fighter_contrast_ratio: float
    bg_frame_mean_srgb_luma_pct: float
    passed: bool
    failure_reasons: tuple[str, ...]

    def to_dict(self) -> dict:
        data = asdict(self)
        data["failure_reasons"] = list(self.failure_reasons)
        return data


def relative_luminance_rgb(r: int, g: int, b: int) -> float:
    """Compute Rec. 709 / WCAG 2.x linear relative luminance in [0.0, 1.0]."""
    return (
        0.2126 * SRGB_TO_LINEAR_LUT[r]
        + 0.7152 * SRGB_TO_LINEAR_LUT[g]
        + 0.0722 * SRGB_TO_LINEAR_LUT[b]
    )


def perceptual_srgb_luma_pct(r: int, g: int, b: int) -> float:
    """Compute perceptual sRGB luma percentage in [0.0, 100.0]."""
    return (0.2126 * r + 0.7152 * g + 0.0722 * b) * (100.0 / 255.0)


def wcag_contrast_ratio(lum_a: float, lum_b: float) -> float:
    """Standard WCAG 2.x relative luminance contrast ratio in [1.0, 21.0]."""
    hi = max(lum_a, lum_b)
    lo = min(lum_a, lum_b)
    return (hi + 0.05) / (lo + 0.05)


def decode_png(path: Path) -> PngImage:
    """Decode an 8-bit non-interlaced PNG (Gray, GA, RGB, or RGBA) to contiguous RGB."""
    raw = path.read_bytes()
    if len(raw) < 33 or raw[:8] != PNG_SIGNATURE:
        raise ValueError(f"{path}: invalid PNG signature")

    pos = 8
    idat = bytearray()
    width = height = bit_depth = color_type = interlace = 0
    saw_ihdr = False

    while pos + 8 <= len(raw):
        length, chunk_type = struct.unpack_from(">I4s", raw, pos)
        data_start = pos + 8
        data_end = data_start + length
        if data_end + 4 > len(raw):
            raise ValueError(f"{path}: truncated PNG chunk {chunk_type!r}")
        data = raw[data_start:data_end]
        pos = data_end + 4

        if chunk_type == b"IHDR":
            width, height, bit_depth, color_type, _comp, _filt, interlace = struct.unpack(
                ">IIBBBBB", data
            )
            saw_ihdr = True
        elif chunk_type == b"IDAT":
            idat.extend(data)
        elif chunk_type == b"IEND":
            break

    if not saw_ihdr or width <= 0 or height <= 0:
        raise ValueError(f"{path}: missing or invalid IHDR")
    if bit_depth != 8:
        raise ValueError(f"{path}: unsupported PNG bit depth {bit_depth} (expected 8)")
    if interlace != 0:
        raise ValueError(f"{path}: interlaced PNGs are not supported")

    bpp_map = {0: 1, 2: 3, 4: 2, 6: 4}
    if color_type not in bpp_map:
        raise ValueError(f"{path}: unsupported PNG color type {color_type}")
    bpp = bpp_map[color_type]

    decompressed = zlib.decompress(bytes(idat))
    stride = width * bpp
    expected_len = height * (stride + 1)
    if len(decompressed) < expected_len:
        raise ValueError(
            f"{path}: decompressed PNG data shorter than expected ({len(decompressed)} < {expected_len})"
        )

    raw_pixels = bytearray(height * stride)
    prev = bytearray(stride)

    for y in range(height):
        row_start = y * (stride + 1)
        ftype = decompressed[row_start]
        dst = bytearray(decompressed[row_start + 1 : row_start + 1 + stride])
        if ftype == 0:
            pass
        elif ftype == 1:  # Sub
            for i in range(bpp, stride):
                dst[i] = (dst[i] + dst[i - bpp]) & 0xFF
        elif ftype == 2:  # Up
            for i in range(stride):
                dst[i] = (dst[i] + prev[i]) & 0xFF
        elif ftype == 3:  # Average
            for i in range(stride):
                left = dst[i - bpp] if i >= bpp else 0
                dst[i] = (dst[i] + ((left + prev[i]) >> 1)) & 0xFF
        elif ftype == 4:  # Paeth
            for i in range(stride):
                a = dst[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                p = a + b - c
                pa = abs(p - a)
                pb = abs(p - b)
                pc = abs(p - c)
                if pa <= pb and pa <= pc:
                    pr = a
                elif pb <= pc:
                    pr = b
                else:
                    pr = c
                dst[i] = (dst[i] + pr) & 0xFF
        else:
            raise ValueError(f"{path}: unknown PNG scanline filter {ftype} at row {y}")

        row_out = y * stride
        raw_pixels[row_out : row_out + stride] = dst
        prev = dst

    if color_type == 2:
        rgb = raw_pixels
    elif color_type == 6:
        rgb = bytearray(width * height * 3)
        rgb[0::3] = raw_pixels[0::4]
        rgb[1::3] = raw_pixels[1::4]
        rgb[2::3] = raw_pixels[2::4]
    elif color_type == 0:
        rgb = bytearray(width * height * 3)
        rgb[0::3] = raw_pixels
        rgb[1::3] = raw_pixels
        rgb[2::3] = raw_pixels
    else:  # color_type == 4 (Gray + Alpha)
        rgb = bytearray(width * height * 3)
        gray = raw_pixels[0::2]
        rgb[0::3] = gray
        rgb[1::3] = gray
        rgb[2::3] = gray

    return PngImage(width=width, height=height, rgb=rgb)


def _png_chunk(chunk_type: bytes, data: bytes) -> bytes:
    crc = zlib.crc32(chunk_type + data) & 0xFFFFFFFF
    return struct.pack(">I", len(data)) + chunk_type + data + struct.pack(">I", crc)


def encode_png_rgb(width: int, height: int, rgb: bytes | bytearray) -> bytes:
    """Encode an 8-bit RGB buffer into a valid PNG byte stream (pure stdlib)."""
    if len(rgb) != width * height * 3:
        raise ValueError(f"Expected {width * height * 3} RGB bytes, got {len(rgb)}")
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    stride = width * 3
    scanlines = bytearray(height * (stride + 1))
    for y in range(height):
        src_off = y * stride
        dst_off = y * (stride + 1)
        scanlines[dst_off] = 0  # Filter None
        scanlines[dst_off + 1 : dst_off + 1 + stride] = rgb[src_off : src_off + stride]
    compressed = zlib.compress(bytes(scanlines), level=6)
    return (
        PNG_SIGNATURE
        + _png_chunk(b"IHDR", ihdr)
        + _png_chunk(b"IDAT", compressed)
        + _png_chunk(b"IEND", b"")
    )


def _percentile(sorted_vals: Sequence[float], q: float) -> float:
    if not sorted_vals:
        return 0.0
    idx = int(round((len(sorted_vals) - 1) * max(0.0, min(1.0, q))))
    return sorted_vals[idx]


def _find_mask_bboxes(mask: PngImage, coarse_step: int = 4) -> dict[str, tuple[int, int, int, int] | None]:
    """Quickly find tight bounding boxes (x0, y0, x1, y1) for P1 (R>128) and P2 (B>128)."""
    w, h, buf = mask.width, mask.height, mask.rgb
    bounds: dict[str, list[int]] = {
        "p1": [w, h, -1, -1],
        "p2": [w, h, -1, -1],
    }

    for y in range(0, h, coarse_step):
        row_off = y * w * 3
        for x in range(0, w, coarse_step):
            idx = row_off + x * 3
            r = buf[idx]
            b = buf[idx + 2]
            if r > 128:
                bp = bounds["p1"]
                if x < bp[0]:
                    bp[0] = x
                if y < bp[1]:
                    bp[1] = y
                if x > bp[2]:
                    bp[2] = x
                if y > bp[3]:
                    bp[3] = y
            elif b > 128:
                bp = bounds["p2"]
                if x < bp[0]:
                    bp[0] = x
                if y < bp[1]:
                    bp[1] = y
                if x > bp[2]:
                    bp[2] = x
                if y > bp[3]:
                    bp[3] = y

    # Refine edges by expanding by coarse_step (also covers thin silhouettes if coarse missed edge)
    result: dict[str, tuple[int, int, int, int] | None] = {}
    for slot, bp in bounds.items():
        if bp[2] < 0:
            # Fallback full scan in case silhouette is tiny (< coarse_step)
            chan = 0 if slot == "p1" else 2
            x0, y0, x1, y1 = w, h, -1, -1
            for y in range(h):
                row_off = y * w * 3
                for x in range(w):
                    if buf[row_off + x * 3 + chan] > 128:
                        if x < x0:
                            x0 = x
                        if y < y0:
                            y0 = y
                        if x > x1:
                            x1 = x
                        if y > y1:
                            y1 = y
            result[slot] = None if x1 < 0 else (x0, y0, x1, y1)
        else:
            result[slot] = (
                max(0, bp[0] - coarse_step),
                max(0, bp[1] - coarse_step),
                min(w - 1, bp[2] + coarse_step),
                min(h - 1, bp[3] + coarse_step),
            )
    return result


def analyze_fighter_slot(
    slot: str,
    fighter_code: int,
    comp: PngImage,
    bg: PngImage | None,
    mask: PngImage,
    coarse_bbox: tuple[int, int, int, int] | None,
    min_contrast: float = 3.0,
    contrast_metric: str = "silhouette",
    rim_radius: int = 6,
    halo_radius: int = 18,
    min_silhouette_pixels: int = 200,
) -> FighterContrastMetrics:
    """Compute exact pixel-level silhouette vs background luminance contrast for one fighter."""
    if coarse_bbox is None:
        return FighterContrastMetrics(
            slot=slot,
            silhouette_pixels=0,
            rim_pixels=0,
            halo_pixels=0,
            bbox_px=(0, 0, 0, 0),
            fg_mean_luminance=0.0,
            fg_rim_mean_luminance=0.0,
            fg_p75_luminance=0.0,
            fg_srgb_luma_pct=0.0,
            bg_behind_luminance=0.0,
            bg_halo_luminance=0.0,
            bg_local_luminance=0.0,
            bg_srgb_luma_pct=0.0,
            body_contrast_ratio=1.0,
            bg_behind_contrast_ratio=1.0,
            halo_contrast_ratio=1.0,
            rim_contrast_ratio=1.0,
            per_pixel_mean_contrast_ratio=1.0,
            effective_contrast_ratio=1.0,
            passed=False,
            failure_reason=f"{slot}: silhouette missing (0 pixels visible in frame)",
        )

    w, h = comp.width, comp.height
    pad = halo_radius + 2
    rx0 = max(0, coarse_bbox[0] - pad)
    ry0 = max(0, coarse_bbox[1] - pad)
    rx1 = min(w - 1, coarse_bbox[2] + pad)
    ry1 = min(h - 1, coarse_bbox[3] + pad)
    gw = rx1 - rx0 + 1
    gh = ry1 - ry0 + 1

    # Build compact label grid: 0=bg, 1=p1, 2=p2
    grid = bytearray(gw * gh)
    m_rgb = mask.rgb
    tight_x0, tight_y0, tight_x1, tight_y1 = w, h, -1, -1

    for dy in range(gh):
        y = ry0 + dy
        row_src = (y * w + rx0) * 3
        row_dst = dy * gw
        for dx in range(gw):
            idx = row_src + dx * 3
            r = m_rgb[idx]
            b = m_rgb[idx + 2]
            if r > 128:
                code = 1
            elif b > 128:
                code = 2
            else:
                code = 0
            grid[row_dst + dx] = code
            if code == fighter_code:
                x = rx0 + dx
                if x < tight_x0:
                    tight_x0 = x
                if y < tight_y0:
                    tight_y0 = y
                if x > tight_x1:
                    tight_x1 = x
                if y > tight_y1:
                    tight_y1 = y

    if tight_x1 < 0:
        return analyze_fighter_slot(
            slot,
            fighter_code,
            comp,
            bg,
            mask,
            None,
            min_contrast=min_contrast,
            contrast_metric=contrast_metric,
            rim_radius=rim_radius,
            halo_radius=halo_radius,
            min_silhouette_pixels=min_silhouette_pixels,
        )

    comp_rgb = comp.rgb
    bg_rgb = bg.rgb if bg is not None else None
    lut = SRGB_TO_LINEAR_LUT

    rim_offsets = (
        (-1, 0),
        (1, 0),
        (0, -1),
        (0, 1),
        (-rim_radius, 0),
        (rim_radius, 0),
        (0, -rim_radius),
        (0, rim_radius),
        (-max(1, rim_radius // 2), -max(1, rim_radius // 2)),
        (max(1, rim_radius // 2), -max(1, rim_radius // 2)),
        (-max(1, rim_radius // 2), max(1, rim_radius // 2)),
        (max(1, rim_radius // 2), max(1, rim_radius // 2)),
    )
    halo_steps = (3, 7, 12, halo_radius)
    halo_offsets: list[tuple[int, int]] = []
    for d in halo_steps:
        if d <= halo_radius:
            halo_offsets.extend(
                [
                    (-d, 0),
                    (d, 0),
                    (0, -d),
                    (0, d),
                    (-d, -d),
                    (d, -d),
                    (-d, d),
                    (d, d),
                ]
            )

    fg_y_list: list[float] = []
    fg_y_sum = 0.0
    fg_srgb_sum = 0.0
    fg_rim_sum = 0.0
    fg_rim_count = 0

    bg_behind_sum = 0.0
    bg_behind_count = 0
    bg_behind_srgb_sum = 0.0
    per_pixel_cr_sum = 0.0

    bg_halo_sum = 0.0
    bg_halo_count = 0
    bg_halo_srgb_sum = 0.0

    for dy in range(gh):
        y = ry0 + dy
        row_g = dy * gw
        row_img = (y * w + rx0) * 3
        for dx in range(gw):
            code = grid[row_g + dx]
            if code == fighter_code:
                px_off = row_img + dx * 3
                r = comp_rgb[px_off]
                g = comp_rgb[px_off + 1]
                b = comp_rgb[px_off + 2]
                fy = 0.2126 * lut[r] + 0.7152 * lut[g] + 0.0722 * lut[b]
                fg_y_list.append(fy)
                fg_y_sum += fy
                fg_srgb_sum += (0.2126 * r + 0.7152 * g + 0.0722 * b) * (100.0 / 255.0)

                if bg_rgb is not None:
                    br = bg_rgb[px_off]
                    bg_g = bg_rgb[px_off + 1]
                    bb = bg_rgb[px_off + 2]
                    by = 0.2126 * lut[br] + 0.7152 * lut[bg_g] + 0.0722 * lut[bb]
                    bg_behind_sum += by
                    bg_behind_count += 1
                    bg_behind_srgb_sum += (0.2126 * br + 0.7152 * bg_g + 0.0722 * bb) * (
                        100.0 / 255.0
                    )
                    hi = fy if fy >= by else by
                    lo = by if fy >= by else fy
                    per_pixel_cr_sum += (hi + 0.05) / (lo + 0.05)

                # Rim detection: silhouette pixel near non-fighter background
                is_rim = False
                for ox, oy in rim_offsets:
                    nx = dx + ox
                    ny = dy + oy
                    if nx < 0 or nx >= gw or ny < 0 or ny >= gh or grid[ny * gw + nx] == 0:
                        is_rim = True
                        break
                if is_rim:
                    fg_rim_sum += fy
                    fg_rim_count += 1

            elif code == 0:
                # Check if pixel lies in adjacent halo outside fighter silhouette
                in_halo = False
                for ox, oy in halo_offsets:
                    nx = dx + ox
                    ny = dy + oy
                    if 0 <= nx < gw and 0 <= ny < gh and grid[ny * gw + nx] == fighter_code:
                        in_halo = True
                        break
                if in_halo:
                    px_off = row_img + dx * 3
                    src_buf = bg_rgb if bg_rgb is not None else comp_rgb
                    hr = src_buf[px_off]
                    hg = src_buf[px_off + 1]
                    hb = src_buf[px_off + 2]
                    hy = 0.2126 * lut[hr] + 0.7152 * lut[hg] + 0.0722 * lut[hb]
                    bg_halo_sum += hy
                    bg_halo_count += 1
                    bg_halo_srgb_sum += (0.2126 * hr + 0.7152 * hg + 0.0722 * hb) * (
                        100.0 / 255.0
                    )

    n_fg = len(fg_y_list)
    fg_y_list.sort()
    fg_mean = fg_y_sum / n_fg
    fg_p75 = _percentile(fg_y_list, 0.75)
    fg_rim_mean = (fg_rim_sum / fg_rim_count) if fg_rim_count > 0 else fg_mean
    fg_srgb_pct = fg_srgb_sum / n_fg

    bg_behind_mean = (bg_behind_sum / bg_behind_count) if bg_behind_count > 0 else 0.0
    bg_halo_mean = (bg_halo_sum / bg_halo_count) if bg_halo_count > 0 else bg_behind_mean
    if bg_behind_count > 0 and bg_halo_count > 0:
        bg_local_mean = 0.5 * (bg_behind_mean + bg_halo_mean)
        bg_srgb_pct = 0.5 * (
            (bg_behind_srgb_sum / bg_behind_count) + (bg_halo_srgb_sum / bg_halo_count)
        )
    elif bg_halo_count > 0:
        bg_local_mean = bg_halo_mean
        bg_srgb_pct = bg_halo_srgb_sum / bg_halo_count
    else:
        bg_local_mean = bg_behind_mean
        bg_srgb_pct = (bg_behind_srgb_sum / bg_behind_count) if bg_behind_count > 0 else 0.0

    body_cr = wcag_contrast_ratio(fg_mean, bg_local_mean)
    behind_cr = wcag_contrast_ratio(fg_mean, bg_behind_mean) if bg_behind_count > 0 else body_cr
    halo_cr = wcag_contrast_ratio(fg_mean, bg_halo_mean) if bg_halo_count > 0 else body_cr
    rim_cr = wcag_contrast_ratio(fg_rim_mean, bg_halo_mean)
    per_px_cr = (per_pixel_cr_sum / bg_behind_count) if bg_behind_count > 0 else body_cr

    if contrast_metric == "body":
        effective_cr = body_cr
    elif contrast_metric == "rim":
        effective_cr = rim_cr
    elif contrast_metric == "silhouette":
        effective_cr = max(body_cr, rim_cr)
    else:
        raise ValueError(f"Unsupported contrast_metric '{contrast_metric}'")

    reasons: list[str] = []
    if n_fg < min_silhouette_pixels:
        reasons.append(f"{slot}: silhouette area {n_fg}px < {min_silhouette_pixels}px minimum")
    if effective_cr < min_contrast:
        reasons.append(
            f"{slot}: {contrast_metric} contrast {effective_cr:.2f}:1 < {min_contrast:.2f}:1 "
            f"(body={body_cr:.2f}:1, rim={rim_cr:.2f}:1, fg_Y={fg_mean:.4f}, bg_Y={bg_local_mean:.4f})"
        )

    return FighterContrastMetrics(
        slot=slot,
        silhouette_pixels=n_fg,
        rim_pixels=fg_rim_count,
        halo_pixels=bg_halo_count,
        bbox_px=(tight_x0, tight_y0, tight_x1 - tight_x0 + 1, tight_y1 - tight_y0 + 1),
        fg_mean_luminance=round(fg_mean, 5),
        fg_rim_mean_luminance=round(fg_rim_mean, 5),
        fg_p75_luminance=round(fg_p75, 5),
        fg_srgb_luma_pct=round(fg_srgb_pct, 2),
        bg_behind_luminance=round(bg_behind_mean, 5),
        bg_halo_luminance=round(bg_halo_mean, 5),
        bg_local_luminance=round(bg_local_mean, 5),
        bg_srgb_luma_pct=round(bg_srgb_pct, 2),
        body_contrast_ratio=round(body_cr, 3),
        bg_behind_contrast_ratio=round(behind_cr, 3),
        halo_contrast_ratio=round(halo_cr, 3),
        rim_contrast_ratio=round(rim_cr, 3),
        per_pixel_mean_contrast_ratio=round(per_px_cr, 3),
        effective_contrast_ratio=round(effective_cr, 3),
        passed=(len(reasons) == 0),
        failure_reason="; ".join(reasons),
    )


def _sample_frame_bg_luma_pct(img: PngImage, step: int = 8) -> float:
    w, h, buf = img.width, img.height, img.rgb
    total = 0.0
    count = 0
    for y in range(0, h, step):
        row = y * w * 3
        for x in range(0, w, step):
            idx = row + x * 3
            total += (0.2126 * buf[idx] + 0.7152 * buf[idx + 1] + 0.0722 * buf[idx + 2]) * (
                100.0 / 255.0
            )
            count += 1
    return round(total / count, 2) if count else 0.0


def analyze_capture_images(
    comp: PngImage,
    mask: PngImage,
    bg: PngImage | None = None,
    min_contrast: float = 3.0,
    contrast_metric: str = "silhouette",
    min_silhouette_pixels: int = 200,
) -> CaptureContrastResult:
    """Analyze P1 and P2 3:1 silhouette value separation on decoded capture images."""
    if comp.width != mask.width or comp.height != mask.height:
        raise ValueError(
            f"Composite ({comp.width}x{comp.height}) and mask ({mask.width}x{mask.height}) dimensions differ"
        )
    if bg is not None and (bg.width != comp.width or bg.height != comp.height):
        raise ValueError(
            f"Composite ({comp.width}x{comp.height}) and background ({bg.width}x{bg.height}) dimensions differ"
        )

    bboxes = _find_mask_bboxes(mask)
    p1 = analyze_fighter_slot(
        "p1",
        1,
        comp,
        bg,
        mask,
        bboxes["p1"],
        min_contrast=min_contrast,
        contrast_metric=contrast_metric,
        min_silhouette_pixels=min_silhouette_pixels,
    )
    p2 = analyze_fighter_slot(
        "p2",
        2,
        comp,
        bg,
        mask,
        bboxes["p2"],
        min_contrast=min_contrast,
        contrast_metric=contrast_metric,
        min_silhouette_pixels=min_silhouette_pixels,
    )

    fighters = {"p1": p1, "p2": p2}
    min_cr = min(p1.effective_contrast_ratio, p2.effective_contrast_ratio)
    mean_cr = round(0.5 * (p1.effective_contrast_ratio + p2.effective_contrast_ratio), 3)
    failures = tuple(f.failure_reason for f in (p1, p2) if not f.passed and f.failure_reason)
    bg_luma_pct = _sample_frame_bg_luma_pct(bg if bg is not None else comp)

    return CaptureContrastResult(
        width=comp.width,
        height=comp.height,
        min_contrast_required=min_contrast,
        contrast_metric=contrast_metric,
        fighters=fighters,
        min_fighter_contrast_ratio=round(min_cr, 3),
        mean_fighter_contrast_ratio=mean_cr,
        bg_frame_mean_srgb_luma_pct=bg_luma_pct,
        passed=(p1.passed and p2.passed),
        failure_reasons=failures,
    )


def analyze_capture_files(
    composite_png: Path,
    mask_png: Path,
    background_png: Path | None = None,
    min_contrast: float = 3.0,
    contrast_metric: str = "silhouette",
    min_silhouette_pixels: int = 200,
) -> CaptureContrastResult:
    comp = decode_png(composite_png)
    mask = decode_png(mask_png)
    bg = decode_png(background_png) if background_png is not None and background_png.exists() else None
    return analyze_capture_images(
        comp=comp,
        mask=mask,
        bg=bg,
        min_contrast=min_contrast,
        contrast_metric=contrast_metric,
        min_silhouette_pixels=min_silhouette_pixels,
    )


def _make_synthetic_frame(
    width: int,
    height: int,
    bg_rgb: tuple[int, int, int],
    p1_rgb: tuple[int, int, int],
    p2_rgb: tuple[int, int, int],
    p1_rim_rgb: tuple[int, int, int] | None = None,
    p2_rim_rgb: tuple[int, int, int] | None = None,
) -> tuple[PngImage, PngImage, PngImage]:
    """Generate synthetic composite, background, and mask frames for deterministic testing."""
    comp = bytearray(width * height * 3)
    bg = bytearray(width * height * 3)
    mask = bytearray(width * height * 3)

    p1_box = (int(width * 0.22), int(height * 0.30), int(width * 0.34), int(height * 0.80))
    p2_box = (int(width * 0.66), int(height * 0.30), int(width * 0.78), int(height * 0.80))
    rim_w = 4

    for y in range(height):
        for x in range(width):
            idx = (y * width + x) * 3
            bg[idx : idx + 3] = bytes(bg_rgb)
            comp[idx : idx + 3] = bytes(bg_rgb)

            if p1_box[0] <= x <= p1_box[2] and p1_box[1] <= y <= p1_box[3]:
                mask[idx] = 255
                is_edge = (
                    x - p1_box[0] < rim_w
                    or p1_box[2] - x < rim_w
                    or y - p1_box[1] < rim_w
                    or p1_box[3] - y < rim_w
                )
                col = p1_rim_rgb if (is_edge and p1_rim_rgb is not None) else p1_rgb
                comp[idx : idx + 3] = bytes(col)
            elif p2_box[0] <= x <= p2_box[2] and p2_box[1] <= y <= p2_box[3]:
                mask[idx + 2] = 255
                is_edge = (
                    x - p2_box[0] < rim_w
                    or p2_box[2] - x < rim_w
                    or y - p2_box[1] < rim_w
                    or p2_box[3] - y < rim_w
                )
                col = p2_rim_rgb if (is_edge and p2_rim_rgb is not None) else p2_rgb
                comp[idx : idx + 3] = bytes(col)

    return (
        PngImage(width, height, comp),
        PngImage(width, height, bg),
        PngImage(width, height, mask),
    )


def run_self_test() -> int:
    """Run built-in unit checks on PNG codec, WCAG luminance, and 3:1 separation gates."""
    # 1. WCAG reference endpoints
    cr_bw = wcag_contrast_ratio(relative_luminance_rgb(255, 255, 255), relative_luminance_rgb(0, 0, 0))
    assert math.isclose(cr_bw, 21.0, rel_tol=1e-6), f"Black/white contrast must be 21:1, got {cr_bw}"
    cr_same = wcag_contrast_ratio(relative_luminance_rgb(64, 64, 64), relative_luminance_rgb(64, 64, 64))
    assert math.isclose(cr_same, 1.0, rel_tol=1e-6), f"Identical contrast must be 1:1, got {cr_same}"

    # 2. PNG round-trip + high contrast PASS (bright fighters on dark grimdark backdrop)
    comp, bg, mask = _make_synthetic_frame(200, 120, (24, 28, 36), (175, 185, 195), (190, 160, 130))
    with tempfile.TemporaryDirectory() as tmp:
        td = Path(tmp)
        c_path, b_path, m_path = td / "c.png", td / "b.png", td / "m.png"
        c_path.write_bytes(encode_png_rgb(comp.width, comp.height, comp.rgb))
        b_path.write_bytes(encode_png_rgb(bg.width, bg.height, bg.rgb))
        m_path.write_bytes(encode_png_rgb(mask.width, mask.height, mask.rgb))
        res_pass = analyze_capture_files(c_path, m_path, b_path, min_contrast=3.0)
        assert res_pass.passed, f"Expected high-contrast PASS, got {res_pass}"
        assert res_pass.min_fighter_contrast_ratio >= 5.0

    # 3. Dark-on-dark congestion FAIL (< 3.0:1)
    comp_d, bg_d, mask_d = _make_synthetic_frame(200, 120, (28, 30, 34), (44, 46, 52), (38, 36, 40))
    res_fail = analyze_capture_images(comp_d, mask_d, bg_d, min_contrast=3.0)
    assert not res_fail.passed, f"Expected dark-on-dark FAIL, got {res_fail}"
    assert res_fail.min_fighter_contrast_ratio < 2.0
    assert len(res_fail.failure_reasons) == 2

    # 4. Dark fighter silhouette against backlit atmospheric mist PASS (>= 3.0:1)
    comp_inv, bg_inv, mask_inv = _make_synthetic_frame(200, 120, (145, 155, 165), (22, 24, 28), (18, 22, 26))
    res_inv = analyze_capture_images(comp_inv, mask_inv, bg_inv, min_contrast=3.0)
    assert res_inv.passed, f"Expected dark-on-bright backlit PASS, got {res_inv}"

    # 5. Fresnel rim-lit dark armor fighter PASS on silhouette metric, FAIL on strict body metric
    comp_rim, bg_rim, mask_rim = _make_synthetic_frame(
        200, 120, (24, 28, 34), (55, 60, 68), (52, 56, 64), p1_rim_rgb=(195, 225, 240), p2_rim_rgb=(235, 195, 145)
    )
    res_rim = analyze_capture_images(comp_rim, mask_rim, bg_rim, min_contrast=3.0, contrast_metric="silhouette")
    assert res_rim.passed, f"Expected Fresnel rim-lit fighter PASS, got {res_rim}"
    assert res_rim.fighters["p1"].rim_contrast_ratio >= 3.0

    print(
        "PASS: silhouette_contrast.py self-test verified PNG codec, WCAG luminance, "
        f"high-contrast ({res_pass.min_fighter_contrast_ratio:.2f}:1 PASS), "
        f"dark-on-dark ({res_fail.min_fighter_contrast_ratio:.2f}:1 FAIL), "
        f"backlit-silhouette ({res_inv.min_fighter_contrast_ratio:.2f}:1 PASS), "
        f"and rim-lit ({res_rim.min_fighter_contrast_ratio:.2f}:1 PASS)."
    )
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="EXOSHELL 3:1 Silhouette Value Separation Analyzer")
    parser.add_argument("--self-test", action="store_true", help="Run built-in unit self-tests")
    parser.add_argument("--composite", type=Path, help="Full-window stage+fighters PNG")
    parser.add_argument("--mask", type=Path, help="P1(R)/P2(B) silhouette mask PNG")
    parser.add_argument("--background", type=Path, default=None, help="Optional fighters-hidden background PNG")
    parser.add_argument("--min-contrast", type=float, default=3.0, help="Minimum required contrast ratio (default: 3.0)")
    parser.add_argument(
        "--metric",
        choices=("silhouette", "body", "rim"),
        default="silhouette",
        help="Gating contrast metric (default: silhouette)",
    )
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    if not args.composite or not args.mask:
        parser.error("provide --composite <png> --mask <png> or --self-test")

    res = analyze_capture_files(
        args.composite,
        args.mask,
        args.background,
        min_contrast=args.min_contrast,
        contrast_metric=args.metric,
    )
    import json

    print(json.dumps(res.to_dict(), indent=2))
    return 0 if res.passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
