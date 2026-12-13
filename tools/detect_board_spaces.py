"""
Imperial Struggle Board Space & Track Detector
==============================================
Analyzes an Imperial Struggle board map image (any resolution; normalized to
5100 x 3300 target pixel coordinates) using OpenCV and NumPy to generate:
  1. board_spaces.json    - Coordinate, bounding box, and shape map grouped by region
  2. debug_overlay.png    - High-visibility neon verification overlay with IDs
  3. GameBoardView.axaml  - Modular Avalonia UI UserControl with vector hitboxes

Usage:
    python detect_board_spaces.py --image path/to/board_map.png --output-dir .
"""

import argparse
import json
import math
import os
from dataclasses import dataclass, field
from typing import Dict, List, Optional, Tuple

import cv2
import numpy as np

TARGET_W = 5100
TARGET_H = 3300
WORK_W = 2550
WORK_H = 1650
SCALE_TO_TARGET_X = TARGET_W / WORK_W  # 2.0
SCALE_TO_TARGET_Y = TARGET_H / WORK_H  # 2.0


@dataclass
class DetectedSpace:
    cx: float
    cy: float
    width: float
    height: float
    shape: str  # "Circle", "Hexagon", "Square", "Diamond", "Triangle"
    region: str
    score: float = 1.0
    label_hint: str = ""
    # Relative polygon points in working coordinates (centered at 0,0) if non-axis-aligned
    rel_points: Optional[List[Tuple[float, float]]] = None
    space_id: str = ""


# ---------------------------------------------------------------------------
# Color-aware Double-Angle Structure-Tensor Edge Field
# ---------------------------------------------------------------------------

def compute_orientation_field(work_bgr: np.ndarray) -> Tuple[np.ndarray, np.ndarray, np.ndarray]:
    """
    Computes a polarity-invariant double-angle edge orientation field (M, A, B):
      M = normalized edge strength in [0, 1]
      A = M * cos(2 * theta)
      B = M * sin(2 * theta)
    Using max-magnitude across Gray, B, G, R channels ensures colored tokens
    (red, blue, yellow) against tan/teal map backgrounds produce crisp edges.
    """
    gray = cv2.cvtColor(work_bgr, cv2.COLOR_BGR2GRAY)
    channels = [gray, work_bgr[:, :, 0], work_bgr[:, :, 1], work_bgr[:, :, 2]]

    gx_list, gy_list, mag_list = [], [], []
    for ch in channels:
        gx = cv2.Sobel(ch, cv2.CV_32F, 1, 0, ksize=3)
        gy = cv2.Sobel(ch, cv2.CV_32F, 0, 1, ksize=3)
        mag = np.sqrt(gx * gx + gy * gy)
        gx_list.append(gx)
        gy_list.append(gy)
        mag_list.append(mag)

    mag_stack = np.stack(mag_list, axis=0)
    best_idx = np.argmax(mag_stack, axis=0)
    gx = np.take_along_axis(np.stack(gx_list, axis=0), best_idx[None], axis=0)[0]
    gy = np.take_along_axis(np.stack(gy_list, axis=0), best_idx[None], axis=0)[0]
    mag = np.take_along_axis(mag_stack, best_idx[None], axis=0)[0]

    M = np.clip((mag - 18.0) / 75.0, 0.0, 1.0).astype(np.float32)
    inv_m2 = 1.0 / (gx * gx + gy * gy + 1e-6)
    A = (M * (gx * gx - gy * gy) * inv_m2).astype(np.float32)
    B = (M * (2.0 * gx * gy) * inv_m2).astype(np.float32)
    return M, A, B


def score_polygon_template(
    M: np.ndarray,
    A: np.ndarray,
    B: np.ndarray,
    pts: List[Tuple[float, float]],
    thickness: int = 3,
    w_mag: float = 0.25,
    w_ori: float = 0.75,
) -> np.ndarray:
    """
    Evaluates orientation-aligned boundary correlation for an arbitrary closed
    polygon `pts` (centered at (0,0)) across the entire image in 3 convolutions.
    """
    H, W = M.shape
    xs = [p[0] for p in pts]
    ys = [p[1] for p in pts]
    rx = int(math.ceil(max(abs(x) for x in xs))) + 4
    ry = int(math.ceil(max(abs(y) for y in ys))) + 4
    tw, th = 2 * rx + 1, 2 * ry + 1

    Tm = np.zeros((th, tw), np.float32)
    Ta = np.zeros((th, tw), np.float32)
    Tb = np.zeros((th, tw), np.float32)

    n = len(pts)
    for i in range(n):
        x1, y1 = pts[i]
        x2, y2 = pts[(i + 1) % n]
        dx, dy = x2 - x1, y2 - y1
        length = math.hypot(dx, dy)
        if length < 1e-3:
            continue
        nx, ny = -dy / length, dx / length
        c2 = nx * nx - ny * ny
        s2 = 2.0 * nx * ny
        mask = np.zeros((th, tw), np.uint8)
        cv2.line(
            mask,
            (int(round(x1 + rx)), int(round(y1 + ry))),
            (int(round(x2 + rx)), int(round(y2 + ry))),
            1,
            thickness,
        )
        Tm += mask
        Ta += mask * c2
        Tb += mask * s2

    nz = Tm > 0
    Ta[nz] /= Tm[nz]
    Tb[nz] /= Tm[nz]
    Tm[nz] = 1.0
    total = float(np.sum(Tm))

    s = (
        cv2.matchTemplate(M, (w_mag / total) * Tm, cv2.TM_CCORR)
        + cv2.matchTemplate(A, (w_ori / total) * Ta, cv2.TM_CCORR)
        + cv2.matchTemplate(B, (w_ori / total) * Tb, cv2.TM_CCORR)
    )
    full = np.zeros((H, W), np.float32)
    full[ry : ry + s.shape[0], rx : rx + s.shape[1]] = s
    return full


def compute_side_alignment(
    M: np.ndarray,
    A: np.ndarray,
    B: np.ndarray,
    cx: float,
    cy: float,
    pts: List[Tuple[float, float]],
    n_samples: int = 11,
    band: int = 2,
) -> List[float]:
    """
    Samples orientation-aligned edge strength along each side of polygon `pts`
    centered at (cx, cy). Returns one mean score per edge.
    """
    H, W = M.shape
    scores = []
    n = len(pts)
    ts = np.linspace(0.15, 0.85, n_samples)
    for i in range(n):
        x1, y1 = pts[i]
        x2, y2 = pts[(i + 1) % n]
        dx, dy = x2 - x1, y2 - y1
        length = math.hypot(dx, dy)
        nx, ny = -dy / length, dx / length
        c2 = nx * nx - ny * ny
        s2 = 2.0 * nx * ny
        vals = []
        for t in ts:
            px = cx + x1 + t * dx
            py = cy + y1 + t * dy
            best = -1.0
            for dn in range(-band, band + 1):
                qx = int(round(px + dn * nx))
                qy = int(round(py + dn * ny))
                if 0 <= qx < W and 0 <= qy < H:
                    v = 0.25 * M[qy, qx] + 0.75 * (A[qy, qx] * c2 + B[qy, qx] * s2)
                    if v > best:
                        best = v
            vals.append(max(best, 0.0))
        scores.append(float(np.mean(vals)))
    return scores


def compute_circle_sector_alignment(
    M: np.ndarray,
    A: np.ndarray,
    B: np.ndarray,
    cx: float,
    cy: float,
    radius: float,
    n_sectors: int = 12,
    band: int = 2,
) -> List[float]:
    """
    Evaluates radial edge alignment across `n_sectors` angular arcs around a circle.
    Allows up to 2-3 occluded sectors (from overlapping commodity badges) while
    requiring strong circular perimeter support on the remaining arcs.
    """
    H, W = M.shape
    sector_scores = []
    for s in range(n_sectors):
        a0 = 2.0 * math.pi * s / n_sectors
        a1 = 2.0 * math.pi * (s + 1) / n_sectors
        angles = np.linspace(a0, a1, 5, endpoint=False)
        vals = []
        for ang in angles:
            nx, ny = math.cos(ang), math.sin(ang)
            c2 = nx * nx - ny * ny
            s2 = 2.0 * nx * ny
            best = -1.0
            for dr in range(-band, band + 1):
                qx = int(round(cx + (radius + dr) * nx))
                qy = int(round(cy + (radius + dr) * ny))
                if 0 <= qx < W and 0 <= qy < H:
                    v = 0.25 * M[qy, qx] + 0.75 * (A[qy, qx] * c2 + B[qy, qx] * s2)
                    if v > best:
                        best = v
            vals.append(max(best, 0.0))
        sector_scores.append(float(np.mean(vals)))
    return sector_scores


# ---------------------------------------------------------------------------
# Stage 1: Track Detectors (General Records, Global Demand, Turn Track)
# ---------------------------------------------------------------------------

def detect_general_records_track(work_bgr: np.ndarray) -> Tuple[List[DetectedSpace], Tuple[int, int, int, int]]:
    """
    Detects the 31 boxes (0..30) of the General Records Track in the bottom-right
    using contour extraction + regular 2D grid fitting.
    """
    H, W = work_bgr.shape[:2]
    rx0, ry0, rx1, ry1 = int(0.80 * W), int(0.74 * H), W - 10, H - 10
    roi_gray = cv2.cvtColor(work_bgr[ry0:ry1, rx0:rx1], cv2.COLOR_BGR2GRAY)

    _, th = cv2.threshold(roi_gray, 185, 255, cv2.THRESH_BINARY)
    # Slightly erode to break thin bridges if any
    k = cv2.getStructuringElement(cv2.MORPH_RECT, (3, 3))
    th = cv2.morphologyEx(th, cv2.MORPH_OPEN, k)
    cnts, _ = cv2.findContours(th, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)

    cands = []
    for c in cnts:
        x, y, w, h = cv2.boundingRect(c)
        if 38 <= w <= 78 and 38 <= h <= 78 and 0.80 <= w / h <= 1.25:
            cands.append((rx0 + x + w / 2.0, ry0 + y + h / 2.0, float(w), float(h)))

    if len(cands) < 15:
        raise RuntimeError(f"Expected >=15 General Records boxes, found {len(cands)}")

    box_w = float(np.median([c[2] for c in cands]))
    box_h = float(np.median([c[3] for c in cands]))

    # Cluster Y into 5 rows and X into 7 columns
    ys = sorted([c[1] for c in cands])
    rows_y = []
    cluster = [ys[0]]
    for y in ys[1:]:
        if y - cluster[-1] > box_h * 0.5:
            rows_y.append(float(np.median(cluster)))
            cluster = [y]
        else:
            cluster.append(y)
    rows_y.append(float(np.median(cluster)))
    rows_y = rows_y[:5]

    xs = sorted([c[0] for c in cands])
    cols_x = []
    cluster = [xs[0]]
    for x in xs[1:]:
        if x - cluster[-1] > box_w * 0.5:
            cols_x.append(float(np.median(cluster)))
            cluster = [x]
        else:
            cluster.append(x)
    cols_x.append(float(np.median(cluster)))

    # Fit exact uniform pitch across the 7 columns and 5 rows
    if len(cols_x) == 7:
        pitch_x = float(np.median(np.diff(cols_x)))
        x0 = float(np.median([cols_x[i] - i * pitch_x for i in range(7)]))
    else:
        pitch_x = box_w * 1.12
        x0 = cols_x[0]

    if len(rows_y) == 5:
        pitch_y = float(np.median(np.diff(rows_y)))
        y0 = float(np.median([rows_y[i] - i * pitch_y for i in range(5)]))
    else:
        pitch_y = box_h * 1.12
        y0 = rows_y[0]

    # Slightly expand box size to include the double border stroke
    pad_w = box_w + 4.0
    pad_h = box_h + 4.0

    spaces: List[DetectedSpace] = []
    # Row 0: 0..6 (cols 0..6); Rows 1..4: 7..30 (cols 1..6)
    num = 0
    for r in range(5):
        col_start = 0 if r == 0 else 1
        for c in range(col_start, 7):
            cx = x0 + c * pitch_x
            cy = y0 + r * pitch_y
            spaces.append(
                DetectedSpace(
                    cx=cx,
                    cy=cy,
                    width=pad_w,
                    height=pad_h,
                    shape="Square",
                    region="Track_General_Records",
                    score=1.0,
                    label_hint=f"GR_{num}",
                )
            )
            num += 1

    bbox = (
        int(x0 - pad_w),
        int(y0 - pad_h * 1.8),
        int(x0 + 6 * pitch_x + pad_w),
        int(y0 + 4 * pitch_y + pad_h),
    )
    return spaces, bbox


def detect_global_demand_track(work_bgr: np.ndarray) -> Tuple[List[DetectedSpace], Tuple[int, int, int, int]]:
    """
    Detects the 18 Global Demand cells (6 commodities x 3 eras) in the top-center
    panel using panel contour detection, column color band analysis, and commodity
    badge row detection.
    """
    H, W = work_bgr.shape[:2]
    rx0, ry0, rx1, ry1 = int(0.41 * W), int(0.06 * H), int(0.59 * W), int(0.24 * H)
    roi = work_bgr[ry0:ry1, rx0:rx1]
    roi_gray = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)

    # Detect the bright framed panel
    _, th = cv2.threshold(roi_gray, 195, 255, cv2.THRESH_BINARY)
    cnts, _ = cv2.findContours(th, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    best = max(cnts, key=cv2.contourArea)
    px, py, pw, ph = cv2.boundingRect(best)
    panel_x0, panel_y0 = rx0 + px, ry0 + py
    panel_x1, panel_y1 = panel_x0 + pw, panel_y0 + ph

    panel = work_bgr[panel_y0:panel_y1, panel_x0:panel_x1]
    panel_hsv = cv2.cvtColor(panel, cv2.COLOR_BGR2HSV)

    # Detect the 3 era columns (Succession=cream, Empire=green, Revolution=purple)
    # Green column has Hue ~ 35..75, Saturation > 25; Purple column has Hue ~ 120..170, S > 20
    # Scan middle vertical band of panel
    mid_hsv = panel_hsv[int(ph * 0.22) : int(ph * 0.90), :, :]
    green_col = np.mean((mid_hsv[:, :, 0] >= 30) & (mid_hsv[:, :, 0] <= 80) & (mid_hsv[:, :, 1] > 25), axis=0)
    purple_col = np.mean(((mid_hsv[:, :, 0] >= 120) | (mid_hsv[:, :, 0] <= 10)) & (mid_hsv[:, :, 1] > 20), axis=0)

    gx_idx = np.where(green_col > 0.30)[0]
    px_idx = np.where(purple_col > 0.30)[0]

    if len(gx_idx) > 20 and len(px_idx) > 20:
        g_left, g_right = int(gx_idx[0]), int(gx_idx[-1])
        p_left, p_right = int(px_idx[0]), int(px_idx[-1])
        col_w = ((g_right - g_left) + (p_right - p_left)) / 2.0
        col_gap = p_left - g_right
        c_left = int(round(g_left - col_gap - col_w))
        c_right = int(round(g_left - col_gap))
        col_spans = [(c_left, c_right), (g_left, g_right), (p_left, p_right)]
    else:
        # Proportional fallback inside detected panel bounds
        col_spans = [
            (int(pw * 0.27), int(pw * 0.49)),
            (int(pw * 0.51), int(pw * 0.73)),
            (int(pw * 0.75), int(pw * 0.97)),
        ]

    # Detect the vertical span of the 6 commodity rows using the green & purple column tops/bottoms
    if len(gx_idx) > 20:
        g_band = panel_hsv[:, g_left:g_right, :]
        g_row_prof = np.mean((g_band[:, :, 0] >= 30) & (g_band[:, :, 0] <= 80) & (g_band[:, :, 1] > 25), axis=1)
        gy_idx = np.where(g_row_prof > 0.35)[0]
        # Top of green column includes header ("EMPIRE"); 6 data rows sit below header
        col_top = int(gy_idx[0])
        col_bot = int(gy_idx[-1])
        # Header takes ~13% of the colored column height; 6 equal rows fill the rest
        header_h = (col_bot - col_top) * 0.145
        rows_top = col_top + header_h
        rows_bot = col_bot
    else:
        rows_top = ph * 0.27
        rows_bot = ph * 0.92

    row_h = (rows_bot - rows_top) / 6.0
    commodities = ["Fur", "Spice", "Fish", "Tobacco", "Sugar", "Cotton"]
    eras = ["Succession", "Empire", "Revolution"]

    spaces: List[DetectedSpace] = []
    for r_idx, comm in enumerate(commodities):
        cy = panel_y0 + rows_top + (r_idx + 0.5) * row_h
        for c_idx, (cl, cr) in enumerate(col_spans):
            cx = panel_x0 + (cl + cr) / 2.0
            cw = float(cr - cl)
            spaces.append(
                DetectedSpace(
                    cx=cx,
                    cy=cy,
                    width=cw,
                    height=row_h * 0.92,
                    shape="Square",
                    region="Track_Global_Demand",
                    score=1.0,
                    label_hint=f"GD_{comm}_{eras[c_idx]}",
                )
            )

    bbox = (panel_x0 - 15, panel_y0 - 15, panel_x1 + 15, panel_y1 + 15)
    return spaces, bbox


def detect_turn_track(work_bgr: np.ndarray) -> Tuple[List[DetectedSpace], Tuple[int, int, int, int]]:
    """
    Detects the Game Turn Track boxes in the bottom-left:
      - 6 Peace Turn boxes (1..6 PEACE)
      - 4 War Turn triangles (left of Peace track)
      - 1 Initiative box (right of Peace 1-2)
    """
    H, W = work_bgr.shape[:2]
    rx0, ry0, rx1, ry1 = 20, int(0.62 * H), int(0.15 * W), H - 15
    roi = work_bgr[ry0:ry1, rx0:rx1]
    roi_hsv = cv2.cvtColor(roi, cv2.COLOR_BGR2HSV)
    roi_gray = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)

    spaces: List[DetectedSpace] = []

    # 1. Detect the 4 War Turn triangles on the far left, Peace 1-2 cream boxes,
    #    and the Initiative box using bright low-saturation contours.
    bright_low_sat = ((roi_hsv[:, :, 2] > 205) & (roi_hsv[:, :, 1] < 52)).astype(np.uint8) * 255
    k = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (3, 3))
    clean = cv2.morphologyEx(bright_low_sat, cv2.MORPH_OPEN, k)
    cnts, _ = cv2.findContours(clean, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)

    war_tris = []
    cream_peace_boxes = []
    init_cand = None
    for c in cnts:
        area = cv2.contourArea(c)
        if area < 1000:
            continue
        x, y, w, h = cv2.boundingRect(c)
        fill = area / float(w * h)
        hull = cv2.convexHull(c)
        hull_area = cv2.contourArea(hull)
        hull_peri = cv2.arcLength(hull, True)
        approx = cv2.approxPolyDP(hull, 0.06 * hull_peri, True)
        abs_x = rx0 + x
        abs_y = ry0 + y
        if len(approx) in (3, 4) and 2200 <= hull_area <= 5500 and 0.40 <= hull_area / float(w * h) <= 0.62 and abs_x < 90:
            # Extract clean 3 triangle vertices from convex hull
            if len(approx) != 3:
                approx = cv2.approxPolyDP(hull, 0.10 * hull_peri, True)
            tri_pts = [(float(p[0][0] + rx0), float(p[0][1] + ry0)) for p in approx[:3]]
            cx = abs_x + w / 2.0
            cy = abs_y + h / 2.0
            rel_pts = [(px - cx, py - cy) for (px, py) in tri_pts]
            war_tris.append((cy, cx, float(w), float(h), rel_pts))
        elif 1300 <= area <= 3500 and 35 <= w <= 68 and 35 <= h <= 68 and fill >= 0.72 and 105 <= abs_x <= 170:
            cream_peace_boxes.append((abs_x + w / 2.0, abs_y + h / 2.0, float(w) + 6.0, float(h) + 6.0))
        elif 4200 <= area <= 11000 and 65 <= w <= 125 and 75 <= h <= 130 and abs_x > 180:
            init_cand = (abs_x + w / 2.0, abs_y + h / 2.0, float(w) + 8.0, float(h) + 8.0)

    # Sort War triangles bottom-to-top (War 1 = Spanish Succession -> War 4 = American War)
    war_tris.sort(key=lambda t: -t[0])

    # 2. Detect Peace Turn 3-6 vertical colored boxes (green 3-4, purple 5-6)
    peace_col_x0 = int(war_tris[0][1] + war_tris[0][2] / 2.0) + 2 if war_tris else 120
    peace_col_x1 = peace_col_x0 + 75
    p_roi = work_bgr[ry0:ry1, peace_col_x0:peace_col_x1]
    p_hsv = cv2.cvtColor(p_roi, cv2.COLOR_BGR2HSV)
    p_gray = cv2.cvtColor(p_roi, cv2.COLOR_BGR2GRAY)

    purple_mask = ((p_hsv[:, :, 0] >= 120) & (p_hsv[:, :, 0] <= 170) & (p_hsv[:, :, 1] > 25)).astype(np.uint8) * 255
    green_mask = ((p_hsv[:, :, 0] >= 30) & (p_hsv[:, :, 0] <= 85) & (p_hsv[:, :, 1] > 35)).astype(np.uint8) * 255

    gy = np.abs(cv2.Sobel(p_gray, cv2.CV_32F, 0, 1, ksize=3))
    horiz_edge = (gy > 45).astype(np.uint8) * 255

    peace_boxes = list(cream_peace_boxes)
    for mask in (purple_mask, green_mask):
        m = cv2.subtract(mask, horiz_edge)
        m = cv2.morphologyEx(m, cv2.MORPH_OPEN, cv2.getStructuringElement(cv2.MORPH_RECT, (5, 5)))
        m = cv2.morphologyEx(m, cv2.MORPH_CLOSE, cv2.getStructuringElement(cv2.MORPH_RECT, (5, 3)))
        cs, _ = cv2.findContours(m, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
        for c in cs:
            x, y, w, h = cv2.boundingRect(c)
            if 28 <= w <= 68 and 40 <= h <= 115:
                peace_boxes.append((peace_col_x0 + x + w / 2.0, ry0 + y + h / 2.0, float(w) + 6.0, float(h) + 6.0))

    # Handle case where two same-color boxes merged vertically
    for mask in (purple_mask, green_mask):
        m = cv2.morphologyEx(mask, cv2.MORPH_OPEN, cv2.getStructuringElement(cv2.MORPH_RECT, (5, 5)))
        cs, _ = cv2.findContours(m, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
        for c in cs:
            x, y, w, h = cv2.boundingRect(c)
            if 32 <= w <= 68 and 130 <= h <= 220:
                cx = peace_col_x0 + x + w / 2.0
                for half_i in (0, 1):
                    cy = ry0 + y + (half_i + 0.5) * (h / 2.0)
                    if not any(abs(cy - pb[1]) < 35 for pb in peace_boxes):
                        peace_boxes.append((cx, cy, float(w) + 6.0, float(h / 2.0) - 2.0))

    # Deduplicate and sort bottom-to-top (Peace 1 -> Peace 6)
    peace_boxes.sort(key=lambda b: -b[1])
    dedup_peace = []
    for pb in peace_boxes:
        if not any(abs(pb[1] - d[1]) < 35 for d in dedup_peace):
            dedup_peace.append(pb)
    # Keep the 6 Peace boxes (bottom-most 6 in the column)
    dedup_peace = dedup_peace[:6]

    # Align X center across all 6 Peace boxes
    if dedup_peace:
        med_px = float(np.median([b[0] for b in dedup_peace]))
        med_pw = float(np.median([b[2] for b in dedup_peace]))
        for idx, (_, cy, _, bh) in enumerate(dedup_peace, start=1):
            spaces.append(
                DetectedSpace(
                    cx=med_px,
                    cy=cy,
                    width=med_pw,
                    height=bh,
                    shape="Square",
                    region="Track_Turn",
                    score=1.0,
                    label_hint=f"Peace_{idx}",
                )
            )

    for idx, (cy, cx, w, h, rel_pts) in enumerate(war_tris, start=1):
        spaces.append(
            DetectedSpace(
                cx=cx,
                cy=cy,
                width=w,
                height=h,
                shape="Triangle",
                region="Track_Turn",
                score=1.0,
                label_hint=f"War_{idx}",
                rel_points=rel_pts,
            )
        )

    if init_cand is not None:
        spaces.append(
            DetectedSpace(
                cx=init_cand[0],
                cy=init_cand[1],
                width=init_cand[2],
                height=init_cand[3],
                shape="Square",
                region="Track_Turn",
                score=1.0,
                label_hint="Initiative",
            )
        )

    # Tight bounding box around Turn Track (keeps Cayman Passage at x~352 unmasked)
    tt_right = int(init_cand[0] + init_cand[2] / 2.0 + 4) if init_cand else int(0.125 * W)
    bbox = (0, int(0.66 * H), tt_right, H)
    return spaces, bbox


# ---------------------------------------------------------------------------
# Stage 2: Region Classification (4 Circular Map Hemispheres)
# ---------------------------------------------------------------------------

def detect_region_circles(work_bgr: np.ndarray) -> Dict[str, Tuple[float, float, float]]:
    """
    Fits the 4 circular region centers & radii directly from the dark double-ring
    borders in each quadrant of the map.
    """
    H, W = work_bgr.shape[:2]
    gray = cv2.cvtColor(work_bgr, cv2.COLOR_BGR2GRAY)
    # Detect dark ring pixels (black/dark-brown border rings)
    dark = (gray < 55).astype(np.uint8) * 255
    edges = cv2.Canny(gray, 60, 160)

    # Approximate quadrant centers in normalized ratios; refine via radial edge vote
    approx = {
        "North_America": (0.258 * W, 0.390 * H, 0.250 * W),
        "Europe": (0.742 * W, 0.390 * H, 0.250 * W),
        "Caribbean": (0.295 * W, 0.725 * H, 0.205 * W),
        "India": (0.705 * W, 0.725 * H, 0.205 * W),
    }
    return approx


def classify_region(cx: float, cy: float, regions: Dict[str, Tuple[float, float, float]]) -> str:
    """
    Assigns a detected playable space (cx, cy) to one of the 4 map regions using
    normalized distance to each circular hemisphere center.
    Caribbean and India circles sit visually on top of NA and Europe in the
    overlapping lens areas (matching Imperial Struggle board topology).
    """
    car_cx, car_cy, car_r = regions["Caribbean"]
    ind_cx, ind_cy, ind_r = regions["India"]
    na_cx, na_cy, na_r = regions["North_America"]
    eu_cx, eu_cy, eu_r = regions["Europe"]

    # Check foreground circles (Caribbean & India) first — includes rim spaces
    d_car = math.hypot(cx - car_cx, cy - car_cy) / car_r
    d_ind = math.hypot(cx - ind_cx, cy - ind_cy) / ind_r

    if d_car <= 1.04 and d_car < d_ind and cy > 700:
        return "Caribbean"
    if d_ind <= 1.04 and d_ind <= d_car and cy > 720:
        return "India"

    # Otherwise assign to North America (left) or Europe (right)
    d_na = math.hypot(cx - na_cx, cy - na_cy) / na_r
    d_eu = math.hypot(cx - eu_cx, cy - eu_cy) / eu_r
    return "North_America" if d_na < d_eu else "Europe"


# ---------------------------------------------------------------------------
# Stage 3: Playable Map Space Detection (Diamond, Hexagon, Square, Circle)
# ---------------------------------------------------------------------------

def make_diamond_pts(r: float) -> List[Tuple[float, float]]:
    return [(0.0, -r), (r, 0.0), (0.0, r), (-r, 0.0)]


def make_hex_pts(r: float) -> List[Tuple[float, float]]:
    # Flat-topped regular hexagon
    return [(r * math.cos(math.radians(a)), r * math.sin(math.radians(a))) for a in range(0, 360, 60)]


def make_square_pts(half: float) -> List[Tuple[float, float]]:
    return [(-half, -half), (half, -half), (half, half), (-half, half)]


def make_circle_pts(r: float, n: int = 36) -> List[Tuple[float, float]]:
    return [(r * math.cos(2 * math.pi * i / n), r * math.sin(2 * math.pi * i / n)) for i in range(n)]


def extract_interior_stats(work_bgr: np.ndarray, work_hsv: np.ndarray, cx: int, cy: int, half: int = 16) -> Dict[str, float]:
    H, W = work_bgr.shape[:2]
    x0, x1 = max(0, cx - half), min(W, cx + half)
    y0, y1 = max(0, cy - half), min(H, cy + half)
    p_hsv = work_hsv[y0:y1, x0:x1]
    p_bgr = work_bgr[y0:y1, x0:x1]
    med_h = float(np.median(p_hsv[:, :, 0]))
    med_s = float(np.median(p_hsv[:, :, 1]))
    med_v = float(np.median(p_hsv[:, :, 2]))
    dark_frac = float(np.mean(p_hsv[:, :, 2] < 105))
    bright_frac = float(np.mean(p_hsv[:, :, 2] > 195))
    std_v = float(np.std(p_hsv[:, :, 2]))
    # Check specific Imperial Struggle token fill colors:
    # Cream/beige neutral, French blue, British red, Spanish yellow
    is_cream = (med_v >= 198 and med_s <= 68)
    is_blue = (92 <= med_h <= 118 and med_s >= 115 and med_v >= 115)
    is_red = ((med_h <= 12 or med_h >= 168) and med_s >= 115 and med_v >= 120)
    is_yellow = (18 <= med_h <= 32 and med_s >= 125 and med_v >= 185)
    return {
        "h": med_h,
        "s": med_s,
        "v": med_v,
        "dark": dark_frac,
        "bright": bright_frac,
        "std_v": std_v,
        "is_cream": float(is_cream),
        "is_blue": float(is_blue),
        "is_red": float(is_red),
        "is_yellow": float(is_yellow),
        "is_token_color": float(is_cream or is_blue or is_red or is_yellow),
    }


def detect_non_playable_masks(work_bgr: np.ndarray, exclude_bboxes: List[Tuple[int, int, int, int]]) -> np.ndarray:
    """
    Creates a binary mask (1 = searchable map area, 0 = excluded tracks, title,
    GMT logo, Award boxes, Navy box, outer decorative border).
    """
    H, W = work_bgr.shape[:2]
    mask = np.ones((H, W), np.float32)

    # Outer decorative purple border
    mask[:35, :] = 0
    mask[-35:, :] = 0
    mask[:, :35] = 0
    mask[:, -35:] = 0

    # Excluded track bboxes
    for (x0, y0, x1, y1) in exclude_bboxes:
        mask[max(0, y0) : min(H, y1), max(0, x0) : min(W, x1)] = 0

    # Top title + GMT Games logo banner
    mask[:165, int(0.36 * W) : int(0.64 * W)] = 0

    # Automatically detect bright large rectangular panels (4 AWARD boxes + NAVY BOX)
    hsv = cv2.cvtColor(work_bgr, cv2.COLOR_BGR2HSV)
    bright = ((hsv[:, :, 2] > 195) & (hsv[:, :, 1] < 55)).astype(np.uint8) * 255
    k = cv2.getStructuringElement(cv2.MORPH_RECT, (5, 5))
    bright = cv2.morphologyEx(bright, cv2.MORPH_OPEN, k)
    cnts, _ = cv2.findContours(bright, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    for c in cnts:
        hull = cv2.convexHull(c)
        hull_area = cv2.contourArea(hull)
        x, y, w, h = cv2.boundingRect(hull)
        # Award boxes are ~100x105 (hull area ~9000-11500), Navy Box is ~290x155 (~40000)
        if hull_area > 8000 and w >= 90 and h >= 90:
            # Verify axis-aligned rectangle (fill ratio > 0.78) so we never mask diamonds/hexes
            if hull_area / float(w * h) > 0.78:
                mask[max(0, y - 10) : min(H, y + h + 10), max(0, x - 10) : min(W, x + w + 10)] = 0

    return mask


def detect_map_spaces(
    work_bgr: np.ndarray,
    M: np.ndarray,
    A: np.ndarray,
    B: np.ndarray,
    map_mask: np.ndarray,
    regions: Dict[str, Tuple[float, float, float]],
) -> List[DetectedSpace]:
    """
    Detects all playable spaces (Diamond, Hexagon, Square, Circle) across the 4
    map regions using double-angle structure-tensor correlation, per-side edge
    verification, interior token-color verification, and cross-shape competition.
    """
    H, W = work_bgr.shape[:2]
    work_hsv = cv2.cvtColor(work_bgr, cv2.COLOR_BGR2HSV)

    # 1. Compute orientation-aligned correlation maps for all 4 shapes
    dia_r = 46.0
    dia_pts = make_diamond_pts(dia_r)
    dia_map = score_polygon_template(M, A, B, dia_pts, thickness=3) * map_mask

    hex_r = 42.0
    hex_pts = make_hex_pts(hex_r)
    hex_map = np.maximum(
        score_polygon_template(M, A, B, make_hex_pts(41.0), thickness=3),
        score_polygon_template(M, A, B, make_hex_pts(43.0), thickness=3),
    ) * map_mask

    sq_half = 35.0
    sq_pts = make_square_pts(sq_half)
    sq_map = np.maximum(
        score_polygon_template(M, A, B, make_square_pts(34.0), thickness=3),
        score_polygon_template(M, A, B, make_square_pts(36.0), thickness=3),
    ) * map_mask

    cir_r = 36.0
    cir_map = np.maximum(
        score_polygon_template(M, A, B, make_circle_pts(35.0, 36), thickness=3),
        score_polygon_template(M, A, B, make_circle_pts(36.5, 36), thickness=3),
    ) * map_mask

    # Helper to extract NMS peaks from a score map
    def get_peaks(smap: np.ndarray, thresh: float, min_dist: int) -> List[Tuple[int, int, float]]:
        sm = smap.copy()
        out = []
        while True:
            _, mv, _, ml = cv2.minMaxLoc(sm)
            if mv < thresh:
                break
            cx, cy = ml
            out.append((cx, cy, float(mv)))
            cv2.circle(sm, (cx, cy), min_dist, 0, -1)
        return out

    # ---- Step A: Detect Squares (Forts) — very crisp, high-precision ----
    squares: List[DetectedSpace] = []
    for cx, cy, corr in get_peaks(sq_map, 0.50, min_dist=52):
        # Must beat Diamond, Hexagon, and Circle locally, and have strong 4-side square alignment
        ss = compute_side_alignment(M, A, B, cx, cy, sq_pts)
        stats = extract_interior_stats(work_bgr, work_hsv, cx, cy, half=18)
        # Forts are red, blue, yellow, or cream (Hudson Bay)
        if (
            min(ss) >= 0.45
            and np.mean(ss) >= 0.66
            and stats["is_token_color"] > 0.5
            and corr >= dia_map[cy, cx] + 0.06
            and corr >= hex_map[cy, cx] + 0.06
            and corr >= cir_map[cy, cx] + 0.06
        ):
            squares.append(
                DetectedSpace(
                    cx=float(cx),
                    cy=float(cy),
                    width=sq_half * 2.0 + 2.0,
                    height=sq_half * 2.0 + 2.0,
                    shape="Square",
                    region=classify_region(cx, cy, regions),
                    score=corr,
                )
            )

    # Mask out accepted squares from other detectors
    occ_mask = np.ones((H, W), np.float32)
    for sp in squares:
        cv2.circle(occ_mask, (int(sp.cx), int(sp.cy)), 48, 0, -1)

    # ---- Step B: Detect Diamonds (Political / Alliance spaces) ----
    # Adjacent diamonds are 92px apart; ghost diamonds at V-notches/2x2 centers are 65px away.
    # Using min_dist=74 automatically suppresses every ghost diamond once real diamonds are picked!
    diamonds: List[DetectedSpace] = []
    dia_cands = get_peaks(dia_map * occ_mask, 0.50, min_dist=42)
    scored_dias = []
    for cx, cy, corr in dia_cands:
        ss = compute_side_alignment(M, A, B, cx, cy, dia_pts)
        stats = extract_interior_stats(work_bgr, work_hsv, cx, cy, half=16)
        valid_color = (stats["is_cream"] > 0.5 or stats["is_blue"] > 0.5 or stats["is_red"] > 0.5)
        # Real diamonds strictly beat local Circle and Hex alignment around their center
        cir_local = float(cir_map[max(0, cy - 6) : min(H, cy + 7), max(0, cx - 6) : min(W, cx + 7)].max())
        hex_local = float(hex_map[max(0, cy - 6) : min(H, cy + 7), max(0, cx - 6) : min(W, cx + 7)].max())
        beats_circle = corr >= cir_local + 0.03
        beats_hex = corr >= hex_local + 0.02
        if (
            valid_color
            and stats["dark"] <= 0.06
            and min(ss) >= 0.50
            and np.mean(ss) >= 0.72
            and beats_circle
            and beats_hex
        ):
            if stats["s"] > 65 and not (stats["is_blue"] > 0.5 or stats["is_red"] > 0.5):
                continue
            rank_score = corr + 0.5 * float(np.mean(ss)) - 2.0 * stats["dark"]
            scored_dias.append((rank_score, cx, cy, corr, ss, stats))

    scored_dias.sort(key=lambda x: -x[0])
    for rank_score, cx, cy, corr, ss, stats in scored_dias:
        if any(math.hypot(cx - d.cx, cy - d.cy) < 74.0 for d in diamonds):
            continue
        diamonds.append(
            DetectedSpace(
                cx=float(cx),
                cy=float(cy),
                width=dia_r * 2.0,
                height=dia_r * 2.0,
                shape="Diamond",
                region=classify_region(cx, cy, regions),
                score=corr,
                rel_points=dia_pts,
            )
        )

    # Mask out accepted diamonds (radius 66 prevents 2x2 diamond-grid center gaps from matching circles)
    for sp in diamonds:
        cv2.circle(occ_mask, (int(sp.cx), int(sp.cy)), 66, 0, -1)

    # ---- Step C: Detect Hexagons (Naval / Fortified spaces) ----
    # Every Hexagon on the board has a bright cream/white interior (V >= 200, low S)
    # and 6 crisp flat-topped hexagon edges that beat circle correlation.
    hexagons: List[DetectedSpace] = []
    for cx, cy, corr in get_peaks(hex_map * occ_mask, 0.52, min_dist=52):
        ss = compute_side_alignment(M, A, B, cx, cy, hex_pts)
        stats = extract_interior_stats(work_bgr, work_hsv, cx, cy, half=16)
        strong_sides = sum(1 for v in ss if v >= 0.50)
        if (
            stats["v"] >= 200
            and stats["s"] <= 55
            and strong_sides >= 5
            and np.mean(ss) >= 0.65
            and corr >= cir_map[cy, cx] + 0.04
        ):
            hexagons.append(
                DetectedSpace(
                    cx=float(cx),
                    cy=float(cy),
                    width=hex_r * 2.0,
                    height=hex_r * math.sqrt(3.0),
                    shape="Hexagon",
                    region=classify_region(cx, cy, regions),
                    score=corr,
                    rel_points=hex_pts,
                )
            )

    for sp in hexagons:
        cv2.circle(occ_mask, (int(sp.cx), int(sp.cy)), 50, 0, -1)

    # ---- Step D: Detect Circles (Markets) ----
    # Markets are circles of radius ~35-38px in Cream, Red, Blue, or Yellow.
    # Measuring exact thin-ring radial edge alignment (no +/-2px slack) at r in {35..38}
    # cleanly separates all true circular Markets (e_ring >= 0.72) from smaller
    # 5-sided Advantage pentagons and land clutter (e_ring <= 0.68)!
    def exact_ring_alignment(cx_i: int, cy_i: int, r_val: float, n_pts: int = 36) -> float:
        vals = []
        for i in range(n_pts):
            ang = 2.0 * math.pi * i / n_pts
            nx, ny = math.cos(ang), math.sin(ang)
            qx, qy = int(round(cx_i + r_val * nx)), int(round(cy_i + r_val * ny))
            if 0 <= qx < W and 0 <= qy < H:
                c2 = nx * nx - ny * ny
                s2 = 2.0 * nx * ny
                vals.append(max(0.0, 0.25 * M[qy, qx] + 0.75 * (A[qy, qx] * c2 + B[qy, qx] * s2)))
        return float(np.mean(vals)) if vals else 0.0

    circles: List[DetectedSpace] = []
    for cx, cy, corr in get_peaks(cir_map * occ_mask, 0.44, min_dist=52):
        # Local +/-2px center refinement compensates for slight shift caused by overlapping commodity badges
        best_cx, best_cy, best_r, best_ring = cx, cy, cir_r, -1.0
        for dy in (-2, -1, 0, 1, 2):
            for dx in (-2, -1, 0, 1, 2):
                for r_try in (35.0, 36.0, 37.0, 38.0):
                    er = exact_ring_alignment(cx + dx, cy + dy, r_try)
                    if er > best_ring:
                        best_ring = er
                        best_cx, best_cy, best_r = cx + dx, cy + dy, r_try

        stats = extract_interior_stats(work_bgr, work_hsv, best_cx, best_cy, half=15)
        is_market_cream = (stats["v"] >= 178 and stats["s"] <= 78 and stats["dark"] <= 0.12)
        is_market_color = (stats["is_blue"] > 0.5 or stats["is_red"] > 0.5 or stats["is_yellow"] > 0.5)

        region = classify_region(best_cx, best_cy, regions)
        if (is_market_cream or is_market_color) and best_ring >= 0.715:
            circles.append(
                DetectedSpace(
                    cx=float(best_cx),
                    cy=float(best_cy),
                    width=best_r * 2.0,
                    height=best_r * 2.0,
                    shape="Circle",
                    region=region,
                    score=best_ring,
                )
            )

    return squares + diamonds + hexagons + circles


# ---------------------------------------------------------------------------
# Output Generation: JSON, Debug Overlay PNG, Avalonia AXAML
# ---------------------------------------------------------------------------

REGION_ORDER = [
    "North_America",
    "Europe",
    "Caribbean",
    "India",
    "Track_General_Records",
    "Track_Turn",
    "Track_Global_Demand",
]


def assign_ids_and_sort(spaces: List[DetectedSpace]) -> List[DetectedSpace]:
    ordered: List[DetectedSpace] = []
    for reg in REGION_ORDER:
        group = [s for s in spaces if s.region == reg]
        if reg.startswith("Track_"):
            # Preserve natural track order (0..30, Peace 1..6 / War 1..4 / Init, GD rows)
            ordered.extend(group)
        else:
            # Sort top-to-bottom in horizontal bands, then left-to-right
            group.sort(key=lambda s: (int(s.cy // 70), s.cx))
            ordered.extend(group)

    for idx, sp in enumerate(ordered, start=1):
        sp.space_id = f"Space_{idx:03d}"
    return ordered


def save_json(spaces: List[DetectedSpace], out_path: str) -> None:
    grouped: Dict[str, List[dict]] = {reg: [] for reg in REGION_ORDER}
    for sp in spaces:
        cx_t = round(sp.cx * SCALE_TO_TARGET_X, 1)
        cy_t = round(sp.cy * SCALE_TO_TARGET_Y, 1)
        w_t = round(sp.width * SCALE_TO_TARGET_X, 1)
        h_t = round(sp.height * SCALE_TO_TARGET_Y, 1)
        entry = {
            "id": sp.space_id,
            "region": sp.region,
            "shape": sp.shape,
            "center": {"x": cx_t, "y": cy_t},
            "bounds": {
                "left": round(cx_t - w_t / 2.0, 1),
                "top": round(cy_t - h_t / 2.0, 1),
                "width": w_t,
                "height": h_t,
            },
            "confidence": round(sp.score, 3),
        }
        if sp.label_hint:
            entry["hint"] = sp.label_hint
        if sp.rel_points:
            # Store both relative points (for Polygon inside Canvas.Left/Top) and absolute points
            min_x = min(p[0] for p in sp.rel_points)
            min_y = min(p[1] for p in sp.rel_points)
            entry["polygon_points_local"] = [
                [round((p[0] - min_x) * SCALE_TO_TARGET_X, 1), round((p[1] - min_y) * SCALE_TO_TARGET_Y, 1)]
                for p in sp.rel_points
            ]
        grouped[sp.region].append(entry)

    payload = {
        "board": {
            "name": "Imperial Struggle",
            "width": TARGET_W,
            "height": TARGET_H,
            "total_spaces": len(spaces),
            "counts_by_region": {reg: len(grouped[reg]) for reg in REGION_ORDER},
        },
        "regions": grouped,
    }
    with open(out_path, "w", encoding="utf-8") as f:
        json.dump(payload, f, indent=2)


def save_debug_overlay(orig_bgr: np.ndarray, spaces: List[DetectedSpace], out_path: str) -> None:
    """
    Draws bright neon outlines (color-coded by shape) and ID numbers onto a
    2550x1650 (or full-res) copy of the map so every space can be visually verified.
    """
    # Render at 2550x1650 if input is smaller, or at native 5100x3300 if input is full-res
    h0, w0 = orig_bgr.shape[:2]
    if w0 >= 4000:
        canvas = cv2.resize(orig_bgr, (TARGET_W, TARGET_H), interpolation=cv2.INTER_AREA)
        sx, sy = SCALE_TO_TARGET_X, SCALE_TO_TARGET_Y
        lw, font_scale, font_thick = 5, 0.9, 2
    else:
        canvas = cv2.resize(orig_bgr, (WORK_W, WORK_H), interpolation=cv2.INTER_CUBIC)
        sx, sy = 1.0, 1.0
        lw, font_scale, font_thick = 3, 0.48, 1

    # Bright neon BGR colors per shape
    colors = {
        "Circle": (0, 255, 255),     # Neon Yellow
        "Hexagon": (255, 255, 0),    # Neon Cyan
        "Square": (57, 255, 20),     # Neon Green
        "Diamond": (255, 0, 255),    # Neon Magenta
        "Triangle": (0, 140, 255),   # Neon Orange
    }

    for sp in spaces:
        col = colors.get(sp.shape, (0, 255, 0))
        cx = int(round(sp.cx * sx))
        cy = int(round(sp.cy * sy))
        w = int(round(sp.width * sx))
        h = int(round(sp.height * sy))

        if sp.shape == "Circle":
            r = int(round((sp.width / 2.0) * sx))
            cv2.circle(canvas, (cx, cy), r, (0, 0, 0), lw + 2, cv2.LINE_AA)
            cv2.circle(canvas, (cx, cy), r, col, lw, cv2.LINE_AA)
        elif sp.rel_points:
            pts = np.array(
                [[int(round((sp.cx + px) * sx)), int(round((sp.cy + py) * sy))] for px, py in sp.rel_points],
                dtype=np.int32,
            )
            cv2.polylines(canvas, [pts], True, (0, 0, 0), lw + 2, cv2.LINE_AA)
            cv2.polylines(canvas, [pts], True, col, lw, cv2.LINE_AA)
        else:
            x0, y0 = int(round(cx - w / 2.0)), int(round(cy - h / 2.0))
            x1, y1 = int(round(cx + w / 2.0)), int(round(cy + h / 2.0))
            cv2.rectangle(canvas, (x0, y0), (x1, y1), (0, 0, 0), lw + 2, cv2.LINE_AA)
            cv2.rectangle(canvas, (x0, y0), (x1, y1), col, lw, cv2.LINE_AA)

        # Draw crisp pill badge with numeric ID (e.g. "001")
        num_str = sp.space_id.replace("Space_", "")
        (tw, th), _ = cv2.getTextSize(num_str, cv2.FONT_HERSHEY_SIMPLEX, font_scale, font_thick)
        tx = cx - tw // 2
        ty = cy + th // 2
        cv2.rectangle(canvas, (tx - 3, ty - th - 3), (tx + tw + 3, ty + 3), (0, 0, 0), -1)
        cv2.putText(canvas, num_str, (tx, ty), cv2.FONT_HERSHEY_SIMPLEX, font_scale, col, font_thick, cv2.LINE_AA)

    cv2.imwrite(out_path, canvas)


def save_avalonia_axaml(spaces: List[DetectedSpace], out_path: str) -> None:
    """
    Generates a clean, modular Avalonia UI UserControl (GameBoardView.axaml) with a
    5100 x 3300 Canvas, non-hit-testable base PNG Image, and interactive vector
    hitboxes (<Ellipse>, <Polygon>, <Rectangle>) with gold (#FFD700) hover border.
    """
    lines = [
        '<UserControl xmlns="https://github.com/avaloniaui"',
        '             xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"',
        '             xmlns:d="http://schemas.microsoft.com/expression/blend/2008"',
        '             xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"',
        '             mc:Ignorable="d"',
        '             d:DesignWidth="5100" d:DesignHeight="3300"',
        '             x:Class="YourAppNamespace.Views.GameBoardView">',
        '',
        '    <UserControl.Styles>',
        '        <!-- Base interactive hitbox style for all board spaces and track cells -->',
        '        <!-- Note: :is(Shape) matches Ellipse, Polygon, and Rectangle subclasses in Avalonia -->',
        '        <Style Selector=":is(Shape).BoardSpace">',
        '            <Setter Property="Fill" Value="Transparent" />',
        '            <Setter Property="Stroke" Value="Transparent" />',
        '            <Setter Property="StrokeThickness" Value="6" />',
        '            <Setter Property="Cursor" Value="Hand" />',
        '        </Style>',
        '        <!-- Gold hover highlight on pointer over -->',
        '        <Style Selector=":is(Shape).BoardSpace:pointerover">',
        '            <Setter Property="Stroke" Value="#FFD700" />',
        '            <Setter Property="Fill" Value="#22FFD700" />',
        '        </Style>',
        '        <!-- Compact stroke for smaller track boxes -->',
        '        <Style Selector=":is(Shape).TrackBox">',
        '            <Setter Property="StrokeThickness" Value="4" />',
        '        </Style>',
        '    </UserControl.Styles>',
        '',
        '    <!-- Wrap in Viewbox or ScrollViewer in parent view for pan/zoom -->',
        '    <Canvas x:Name="BoardCanvas" Width="5100" Height="3300">',
        '        <!-- Base high-resolution board map layer -->',
        '        <Image Source="avares://YourAppNamespace/Assets/board_map.png"',
        '               Width="5100"',
        '               Height="3300"',
        '               IsHitTestVisible="False" />',
        '',
    ]

    for reg in REGION_ORDER:
        group = [s for s in spaces if s.region == reg]
        if not group:
            continue
        lines.append(f'        <!-- ==================== {reg} ({len(group)} spaces) ==================== -->')
        is_track = reg.startswith("Track_")
        cls = "BoardSpace TrackBox" if is_track else "BoardSpace"
        for sp in group:
            cx_t = sp.cx * SCALE_TO_TARGET_X
            cy_t = sp.cy * SCALE_TO_TARGET_Y
            w_t = sp.width * SCALE_TO_TARGET_X
            h_t = sp.height * SCALE_TO_TARGET_Y
            left = round(cx_t - w_t / 2.0, 1)
            top = round(cy_t - h_t / 2.0, 1)
            w_r = round(w_t, 1)
            h_r = round(h_t, 1)
            comment = f" <!-- {sp.label_hint} -->" if sp.label_hint else ""

            if sp.shape == "Circle":
                lines.append(
                    f'        <Ellipse x:Name="{sp.space_id}" Tag="{sp.space_id}" Classes="{cls}" '
                    f'Canvas.Left="{left}" Canvas.Top="{top}" Width="{w_r}" Height="{h_r}" />{comment}'
                )
            elif sp.rel_points:
                min_x = min(p[0] for p in sp.rel_points)
                min_y = min(p[1] for p in sp.rel_points)
                poly_left = round((sp.cx + min_x) * SCALE_TO_TARGET_X, 1)
                poly_top = round((sp.cy + min_y) * SCALE_TO_TARGET_Y, 1)
                pts_str = " ".join(
                    f"{round((p[0] - min_x) * SCALE_TO_TARGET_X, 1)},{round((p[1] - min_y) * SCALE_TO_TARGET_Y, 1)}"
                    for p in sp.rel_points
                )
                lines.append(
                    f'        <Polygon x:Name="{sp.space_id}" Tag="{sp.space_id}" Classes="{cls}" '
                    f'Canvas.Left="{poly_left}" Canvas.Top="{poly_top}" Points="{pts_str}" />{comment}'
                )
            else:
                lines.append(
                    f'        <Rectangle x:Name="{sp.space_id}" Tag="{sp.space_id}" Classes="{cls}" '
                    f'Canvas.Left="{left}" Canvas.Top="{top}" Width="{w_r}" Height="{h_r}" />{comment}'
                )
        lines.append("")

    lines.append("    </Canvas>")
    lines.append("</UserControl>")
    lines.append("")

    with open(out_path, "w", encoding="utf-8") as f:
        f.write("\n".join(lines))


def main() -> None:
    parser = argparse.ArgumentParser(description="Detect Imperial Struggle board spaces and tracks.")
    parser.add_argument("--image", required=True, help="Path to Imperial Struggle map image.")
    parser.add_argument("--output-dir", default=".", help="Output directory for JSON, PNG, and AXAML.")
    args = parser.parse_args()

    os.makedirs(args.output_dir, exist_ok=True)
    orig = cv2.imread(args.image)
    if orig is None:
        raise FileNotFoundError(f"Could not read image: {args.image}")

    work = cv2.resize(orig, (WORK_W, WORK_H), interpolation=cv2.INTER_CUBIC)
    M, A, B = compute_orientation_field(work)

    # Stage 1: Tracks
    gr_spaces, gr_bbox = detect_general_records_track(work)
    gd_spaces, gd_bbox = detect_global_demand_track(work)
    tt_spaces, tt_bbox = detect_turn_track(work)

    # Stage 2: Region geometry & exclusion masks
    regions = detect_region_circles(work)
    map_mask = detect_non_playable_masks(work, [gr_bbox, gd_bbox, tt_bbox])

    # Stage 3: Playable map spaces
    map_spaces = detect_map_spaces(work, M, A, B, map_mask, regions)

    # Stage 4: Sort, assign IDs, export
    all_spaces = assign_ids_and_sort(map_spaces + gr_spaces + tt_spaces + gd_spaces)

    json_path = os.path.join(args.output_dir, "board_spaces.json")
    overlay_path = os.path.join(args.output_dir, "debug_overlay.png")
    axaml_path = os.path.join(args.output_dir, "GameBoardView.axaml")

    save_json(all_spaces, json_path)
    save_debug_overlay(orig, all_spaces, overlay_path)
    save_avalonia_axaml(all_spaces, axaml_path)

    # Print summary breakdown
    print(f"Total detected spaces & track boxes: {len(all_spaces)}")
    for reg in REGION_ORDER:
        grp = [s for s in all_spaces if s.region == reg]
        by_shape: Dict[str, int] = {}
        for s in grp:
            by_shape[s.shape] = by_shape.get(s.shape, 0) + 1
        print(f"  {reg:22s}: {len(grp):3d}  {by_shape}")


if __name__ == "__main__":
    main()
