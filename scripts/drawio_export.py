#!/usr/bin/env python3
"""把 .drawio 封面框架图渲染为 SVG（可选深色变体）。

用法:
  python3 scripts/drawio_export.py assets/images/agent-cassette-cover.drawio \\
      -o assets/images/agent-cassette-cover.svg
  python3 scripts/drawio_export.py assets/images/agent-cassette-cover.drawio \\
      -o assets/images/agent-cassette-cover.dark.svg --dark

支持 drawio 子集 + 扩展风格标记：
  - 标准：rounded rect / cylinder3 / ellipse / 文本 / 正交箭头 / 渐变 / 阴影 / 虚线
  - 扩展：page(背景渐变+点阵) / badge(分区徽章) / icon(矢量图标) / accent(顶色条)
          chip(编号芯片) / capsule(连线标签胶囊) / letterSpacing / align=right
"""

import argparse
import html
import re
import xml.etree.ElementTree as ET

FONT = "system-ui, -apple-system, 'Segoe UI', 'PingFang SC', 'Microsoft YaHei', sans-serif"

# 深色模式只换背景/画布层，卡片与文字保持原样（避免共享颜色冲突）
PALETTE = {
    "#FCFDFE": "#0B1220",
    "#F1F4F9": "#111A2C",
    "#DEE5EE": "#1E2C42",
    "#E3E8EF": "#22324A",
    "#EEF2F6": "#22324A",
    "#E9EEF4": "#22324A",
}


def map_color(color, dark):
    if not dark:
        return color
    return PALETTE.get(color, color)


def parse_style(style):
    out = {}
    for part in (style or "").split(";"):
        if "=" in part:
            k, v = part.split("=", 1)
            out[k] = v
        elif part:
            out[part] = True
    return out


def text_lines(value):
    if not value:
        return []
    value = html.unescape(value)
    lines = []
    for raw in value.split("<br>"):
        line = re.sub(r"<[^>]+>", "", raw).strip()
        if line:
            lines.append(line)
    return lines


def parse_lines(value):
    if not value:
        return []
    value = html.unescape(value)
    out = []
    cur_size = None
    for raw in value.split("<br>"):
        raw = raw.strip()
        if not raw:
            continue
        has_close = "</font>" in raw
        bold = False
        m = re.match(r"<b>(.*?)</b>(.*)$", raw, re.S)
        if m:
            bold = True
            raw = m.group(1) + (m.group(2) or "")
        fm = re.search(r'<font size="?([0-9.]+)"?>', raw)
        if fm:
            cur_size = float(fm.group(1))
        size_ov = cur_size
        raw = re.sub(r"<[^>]+>", "", raw).strip()
        if raw:
            out.append((raw, bold, size_ov))
        if has_close:
            cur_size = None
    return out


def char_width(ch, size):
    return size if ord(ch) > 0x2E7F else size * 0.55


def wrap_line(text, size, max_w):
    lines = []
    cur = ""
    cur_w = 0.0
    for ch in text:
        w = char_width(ch, size)
        if cur and cur_w + w > max_w:
            lines.append(cur)
            cur = ch
            cur_w = w
        else:
            cur += ch
            cur_w += w
    if cur:
        lines.append(cur)
    return lines


def style_color(style, key, default, dark):
    return map_color(style.get(key, default), dark)


def rect_svg(svg, x, y, w, h, fill, stroke, dashed=False, rounded=False, stroke_w=2, shadow=False, fill_opacity=None):
    rx = 10 if rounded else 0
    dash = ' stroke-dasharray="8 5"' if dashed else ""
    flt = ' filter="url(#shadow)"' if shadow else ""
    op = f' opacity="{float(fill_opacity) / 100:.2f}"' if fill_opacity else ""
    svg.append(
        f'<rect x="{x:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h:.1f}" rx="{rx}" '
        f'fill="{fill}" stroke="{stroke}" stroke-width="{stroke_w}"{dash}{flt}{op}/>'
    )


def ellipse_svg(svg, x, y, w, h, fill, stroke, stroke_w=1.5, shadow=False):
    flt = ' filter="url(#shadow)"' if shadow else ""
    svg.append(
        f'<ellipse cx="{x + w / 2:.1f}" cy="{y + h / 2:.1f}" rx="{w / 2:.1f}" '
        f'ry="{h / 2:.1f}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_w}"{flt}/>'
    )


def text_svg(svg, x, y, w, lines, size, color, bold=False, align="center", height=None, letter_spacing=None):
    anchor = {"center": "middle", "left": "start", "right": "end"}[align]
    tx = x + w / 2 if align == "center" else x
    if align == "right":
        tx = x + w
    line_h = size * 1.35
    if height is not None and align == "center":
        start_y = y + height / 2 - (len(lines) - 1) * line_h / 2
    else:
        start_y = y + size
    ls = f' letter-spacing="{letter_spacing:.1f}"' if letter_spacing else ""
    svg.append(
        f'<text x="{tx:.1f}" y="{start_y:.1f}" text-anchor="{anchor}" '
        f'font-family="{FONT}" font-size="{size}" fill="{color}" '
        f'font-weight="{"bold" if bold else "normal"}"{ls}>'
    )
    for i, line in enumerate(lines):
        svg.append(f'<tspan x="{tx:.1f}" dy="{i * line_h:.1f}">{html.escape(line)}</tspan>')
    svg.append("</text>")


def render_block_text(svg, x, y, w, h, lines, base_size, color, align="center", valign="middle", padding=10, letter_spacing=None):
    max_w = max(30, w - 2 * padding)
    rendered = []
    for text, bold, ov in lines:
        size = ov if ov else (base_size + 3 if bold else base_size - 2)
        for piece in wrap_line(text, size, max_w):
            rendered.append((piece, bold, size))
    if not rendered:
        return
    line_h = [sz * 1.35 for _, _, sz in rendered]
    total = sum(line_h)
    if valign == "top":
        y0 = y + padding + line_h[0]
    else:
        y0 = y + h / 2 - total / 2 + line_h[0]
    tx = x + w / 2 if align == "center" else x + padding
    if align == "right":
        tx = x + w - padding
    anchor = "middle" if align == "center" else ("end" if align == "right" else "start")
    ls = f' letter-spacing="{letter_spacing:.1f}"' if letter_spacing else ""
    for i, ((t, bold, sz), lh) in enumerate(zip(rendered, line_h)):
        yy = y0 + sum(line_h[:i])
        svg.append(
            f'<text x="{tx:.1f}" y="{yy:.1f}" text-anchor="{anchor}" '
            f'font-family="{FONT}" font-size="{sz:.1f}" fill="{color}" '
            f'font-weight="{"bold" if bold else "normal"}"{ls}>{html.escape(t)}</text>'
        )


# ---- 矢量图标（在圆形底内绘制） ----
def icon_robot(svg, cx, cy, c):
    svg.append(
        f'<path d="M{cx - 6:.1f} {cy + 5:.1f} L{cx + 6:.1f} {cy + 5:.1f} '
        f'M{cx - 6:.1f} {cy + 5:.1f} L{cx:.1f} {cy - 7:.1f} '
        f'M{cx + 6:.1f} {cy + 5:.1f} L{cx:.1f} {cy - 7:.1f}" '
        f'fill="none" stroke="{c}" stroke-width="1.5"/>'
    )
    for dx, dy in ((-6, 5), (0, -7), (6, 5)):
        svg.append(
            f'<circle cx="{cx + dx:.1f}" cy="{cy + dy:.1f}" r="3.2" fill="#FFFFFF" stroke="none"/>'
        )


def icon_gateway(svg, cx, cy, c):
    for dy in (-8, 0, 8):
        svg.append(f'<circle cx="{cx - 10:.1f}" cy="{cy + dy:.1f}" r="1.8" fill="#F59E0B"/>')
    svg.append(
        f'<path d="M{cx - 8:.1f} {cy - 8:.1f} L{cx + 7:.1f} {cy:.1f} '
        f'M{cx - 8:.1f} {cy:.1f} L{cx + 7:.1f} {cy:.1f} '
        f'M{cx - 8:.1f} {cy + 8:.1f} L{cx + 7:.1f} {cy:.1f}" '
        f'stroke="#F59E0B" stroke-width="1.6" fill="none"/>'
    )
    svg.append(f'<circle cx="{cx + 10:.1f}" cy="{cy:.1f}" r="2.6" fill="#FBBF24"/>')


def icon_sliders(svg, cx, cy, c):
    for dy in (-6, 0, 6):
        svg.append(
            f'<path d="M{cx - 9:.1f} {cy + dy:.1f} L{cx + 9:.1f} {cy + dy:.1f}" '
            f'stroke="{c}" stroke-width="2" stroke-linecap="round" fill="none"/>'
        )
    for dx, dy in ((2, -6), (-4, 0), (5, 6)):
        svg.append(
            f'<circle cx="{cx + dx:.1f}" cy="{cy + dy:.1f}" r="2.6" fill="#FFFBEB" '
            f'stroke="{c}" stroke-width="1.2"/>'
        )


def icon_record(svg, cx, cy, c):
    svg.append(f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="5.5" fill="#EF4444"/>')
    svg.append(
        f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="10" fill="none" stroke="#EF4444" '
        f'stroke-width="1.5" opacity="0.55"/>'
    )


def icon_replay(svg, cx, cy, c):
    svg.append(
        f'<path d="M {cx + 5.5:.1f} {cy:.1f} A 5.5 5.5 0 1 1 {cx:.1f} {cy - 5.5:.1f}" '
        f'fill="none" stroke="{c}" stroke-width="2" marker-end="url(#rhe)"/>'
    )


def icon_forward(svg, cx, cy, c):
    svg.append(
        f'<path d="M{cx - 7:.1f} {cy - 8:.1f} L{cx:.1f} {cy:.1f} L{cx - 7:.1f} {cy + 8:.1f} '
        f'M{cx + 1:.1f} {cy - 8:.1f} L{cx + 8:.1f} {cy:.1f} L{cx + 1:.1f} {cy + 8:.1f}" '
        f'fill="none" stroke="{c}" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>'
    )


def icon_server(svg, cx, cy, c):
    for dy in (-10, -3, 4):
        svg.append(
            f'<rect x="{cx - 11:.1f}" y="{cy + dy:.1f}" width="22" height="6" rx="1.5" '
            f'fill="#FFFFFF" stroke="{c}" stroke-width="1.6"/>'
        )
        for dx in (-7, 0, 7):
            svg.append(f'<circle cx="{cx + dx:.1f}" cy="{cy + dy + 3:.1f}" r="1.2" fill="{c}"/>')


def icon_chart(svg, cx, cy, c):
    svg.append(
        f'<rect x="{cx - 9:.1f}" y="{cy:.1f}" width="4" height="8" fill="{c}"/>'
        f'<rect x="{cx - 2:.1f}" y="{cy - 4:.1f}" width="4" height="12" fill="{c}"/>'
        f'<rect x="{cx + 5:.1f}" y="{cy - 9:.1f}" width="4" height="17" fill="{c}"/>'
        f'<line x1="{cx - 11:.1f}" y1="{cy + 9:.1f}" x2="{cx + 11:.1f}" y2="{cy + 9:.1f}" '
        f'stroke="{c}" stroke-width="1.5"/>'
    )


def icon_grid(svg, cx, cy, c):
    for dx in (-9, 2):
        for dy in (-9, 2):
            svg.append(
                f'<rect x="{cx + dx:.1f}" y="{cy + dy:.1f}" width="7" height="7" rx="1.5" '
                f'fill="none" stroke="{c}" stroke-width="1.5"/>'
            )


def icon_pulse(svg, cx, cy, c):
    svg.append(
        f'<path d="M{cx - 10:.1f} {cy:.1f} L{cx - 4:.1f} {cy:.1f} L{cx - 1.5:.1f} {cy - 7:.1f} '
        f'L{cx + 2:.1f} {cy + 7:.1f} L{cx + 4.5:.1f} {cy:.1f} L{cx + 10:.1f} {cy:.1f}" '
        f'fill="none" stroke="{c}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>'
    )


def icon_logo(svg, cx, cy, c):
    for dx in (-8, 8):
        svg.append(
            f'<circle cx="{cx + dx:.1f}" cy="{cy:.1f}" r="5" fill="none" stroke="#F59E0B" stroke-width="2"/>'
        )
    svg.append(
        f'<line x1="{cx - 15:.1f}" y1="{cy + 10:.1f}" x2="{cx + 15:.1f}" y2="{cy + 10:.1f}" '
        f'stroke="#F59E0B" stroke-width="2" stroke-linecap="round"/>'
    )


ICONS = {
    "robot": icon_robot,
    "gateway": icon_gateway,
    "sliders": icon_sliders,
    "record": icon_record,
    "replay": icon_replay,
    "forward": icon_forward,
    "server": icon_server,
    "chart": icon_chart,
    "grid": icon_grid,
    "pulse": icon_pulse,
    "logo": icon_logo,
}


def draw_icon(svg, cx, cy, kind, bg, stroke, r):
    svg.append(f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r:.1f}" fill="{bg}" stroke="none"/>')
    ICONS[kind](svg, cx, cy, stroke)


def badge_svg(svg, x, y, text, dark):
    w = len(text) * 7.0 + 28
    rect_svg(svg, x, y, w, 24, "#0F172A", "#0F172A", rounded=True, stroke_w=0)
    text_svg(svg, x + 14, y, w - 28, [text], 11.5, "#FFFFFF", bold=True, align="left")


def draw_edge(svg, c, cells, dark):
    src = cells.get(c.get("source"))
    tgt = cells.get(c.get("target"))
    if not src or not tgt:
        return
    st = parse_style(c["style"])
    sx = src["x"] + src["w"] * float(st.get("exitX", 0.5))
    sy = src["y"] + src["h"] * float(st.get("exitY", 0.5))
    tx = tgt["x"] + tgt["w"] * float(st.get("entryX", 0.5))
    ty = tgt["y"] + tgt["h"] * float(st.get("entryY", 0.5))
    color = style_color(st, "strokeColor", "#64748B", dark)
    width = float(st.get("strokeWidth", 2))
    dashed = "stroke-dasharray='6 4'" if st.get("dashed") else ""
    if c.get("points"):
        points = [(sx, sy)] + c["points"] + [(tx, ty)]
    else:
        if st.get("exitY", "0.5") != "0.5":
            if abs(sx - tx) < 2:
                points = [(sx, sy), (tx, ty)]
            else:
                mid = (sy + ty) / 2
                points = [(sx, sy), (sx, mid), (tx, mid), (tx, ty)]
        elif st.get("exitX", "0.5") != "0.5":
            if abs(sy - ty) < 2:
                points = [(sx, sy), (tx, ty)]
            else:
                mid = (sx + tx) / 2
                points = [(sx, sy), (mid, sy), (mid, ty), (tx, ty)]
        else:
            points = [(sx, sy), (tx, ty)]
    dedup = []
    for p in points:
        if not dedup or dedup[-1] != p:
            dedup.append(p)
    points = dedup
    if len(points) < 2:
        return
    if color == "#F59E0B":
        marker = "aos" if width <= 2 else "ao"
    else:
        marker = "as"
    d = " ".join(
        f"M {p[0]:.1f} {p[1]:.1f} L {q[0]:.1f} {q[1]:.1f}"
        for p, q in zip(points, points[1:])
    )
    svg.append(
        f'<path d="{d}" fill="none" stroke="{color}" stroke-width="{width}" '
        f'marker-end="url(#{marker})" {dashed}/>'
    )
    if c.get("value"):
        lines = text_lines(c["value"])
        if lines:
            fc = style_color(st, "fontColor", "#7C2D12", dark)
            fs = float(st.get("fontSize", 11))
            capsule = st.get("capsule")
            if c.get("points"):
                segs = list(zip(points, points[1:]))
                longest = max(segs, key=lambda s: abs(s[0][0] - s[1][0]) + abs(s[0][1] - s[1][1]))
                (ax, ay), (bx, by) = longest
                cx, cy = (ax + bx) / 2, (ay + by) / 2
            elif st.get("exitY", "0.5") != "0.5" and abs(sx - tx) < 2:
                cx, cy = min(sx, tx), (sy + ty) / 2
            elif st.get("exitX", "0.5") != "0.5" and abs(sy - ty) < 2:
                cx, cy = (sx + tx) / 2, min(sy, ty)
            else:
                cx, cy = (sx + tx) / 2, (sy + ty) / 2
            if capsule:
                tw = max(len(l) for l in lines) * fs * 0.62 + 24
                if capsule == "slate":
                    rect_svg(svg, cx - tw / 2, cy - 12, tw, 24, "#F8FAFC", "#CBD5E1", rounded=True, stroke_w=0.75)
                    text_svg(svg, cx - tw / 2, cy - 12, tw, lines, fs, "#475569", align="center", height=24)
                else:
                    rect_svg(svg, cx - tw / 2, cy - 12, tw, 24, "#FFFBEB", "#F59E0B", rounded=True, stroke_w=0.75)
                    text_svg(svg, cx - tw / 2, cy - 12, tw, lines, fs, "#B45309", align="center", height=24)
            else:
                text_svg(svg, cx - 60, cy - 12, 120, lines, fs, fc)


def cylinder_svg(svg, x, y, w, h, fill, stroke, lines, size, color, dark, fill_opacity=None):
    rx = w / 2
    tr = max(7, h * 0.16)
    br = max(6, h * 0.14)
    d = (
        f"M {x:.1f},{y + tr:.1f} "
        f"L {x:.1f},{y + h - br:.1f} "
        f"A {rx:.1f},{br:.1f} 0 0 0 {x + w:.1f},{y + h - br:.1f} "
        f"L {x + w:.1f},{y + tr:.1f} "
        f"A {rx:.1f},{tr:.1f} 0 0 0 {x:.1f},{y + tr:.1f} Z"
    )
    op = f' opacity="{float(fill_opacity) / 100:.2f}"' if fill_opacity else ""
    svg.append(f'<path d="{d}" fill="{fill}" stroke="{stroke}" stroke-width="2"{op}/>')
    svg.append(
        f'<ellipse cx="{x + w / 2:.1f}" cy="{y + tr:.1f}" rx="{rx:.1f}" '
        f'ry="{tr:.1f}" fill="{fill}" stroke="{stroke}" stroke-width="2"{op}/>'
    )
    if lines:
        render_block_text(svg, x, y, w, h, lines, size, color, padding=12)


def render(cells, dark, width=1920, height=1080):
    svg = []
    svg.append(
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0f}" height="{height:.0f}" '
        f'viewBox="0 0 {width:.0f} {height:.0f}" font-family="{FONT}">'
    )
    defs = [
        '<defs>',
        '<filter id="shadow" x="-20%" y="-20%" width="140%" height="140%">',
        '<feDropShadow dx="0" dy="3" stdDeviation="7" flood-color="#0F172A" flood-opacity="0.08"/>',
        '</filter>',
        '<marker id="ao" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">',
        '<path d="M 0 0 L 10 5 L 0 10 z" fill="#F59E0B"/></marker>',
        '<marker id="aos" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="5.5" markerHeight="5.5" orient="auto-start-reverse">',
        '<path d="M 0 0 L 10 5 L 0 10 z" fill="#F59E0B"/></marker>',
        '<marker id="as" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">',
        '<path d="M 0 0 L 10 5 L 0 10 z" fill="#64748B"/></marker>',
        '<marker id="rhe" viewBox="0 0 10 10" refX="7" refY="5" markerWidth="4.5" markerHeight="4.5" orient="auto-start-reverse">',
        '<path d="M 0 0 L 10 5 L 0 10 z" fill="#059669"/></marker>',
    ]
    for cid, c in cells.items():
        st = parse_style(c["style"])
        if st.get("page"):
            bg1 = map_color(st.get("bg1", "#FCFDFE"), dark)
            bg2 = map_color(st.get("bg2", "#F1F4F9"), dark)
            dots = map_color(st.get("dots", "#DEE5EE"), dark)
            defs.append(
                f'<linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">'
                f'<stop offset="0" stop-color="{bg1}"/><stop offset="1" stop-color="{bg2}"/></linearGradient>'
            )
            defs.append(
                f'<pattern id="dots" width="26" height="26" patternUnits="userSpaceOnUse">'
                f'<circle cx="1.5" cy="1.5" r="1.2" fill="{dots}"/></pattern>'
            )
        if st.get("gradientColor") and st.get("fillColor"):
            c0 = map_color(st["fillColor"], dark)
            c1 = map_color(st["gradientColor"], dark)
            defs.append(
                f'<linearGradient id="grad-{cid}" x1="0" y1="0" x2="0" y2="1">'
                f'<stop offset="0" stop-color="{c0}"/><stop offset="1" stop-color="{c1}"/></linearGradient>'
            )
    defs.append("</defs>")
    svg.extend(defs)

    if any("page" in parse_style(c["style"]) for c in cells.values()):
        svg.append('<rect width="1920" height="1080" fill="url(#bg)"/>')
        svg.append('<rect width="1920" height="1080" fill="url(#dots)" opacity="0.5"/>')

    vertices = [
        c for c in cells.values()
        if c.get("vertex") and not parse_style(c["style"]).get("page")
    ]
    edges = [c for c in cells.values() if c.get("edge")]

    for c in vertices:
        st = parse_style(c["style"])
        x, y, w, h = c["x"], c["y"], c["w"], c["h"]
        lines = text_lines(c["value"])
        parsed = parse_lines(c["value"])
        fill = style_color(st, "fillColor", "none", dark)
        stroke = style_color(st, "strokeColor", "#64748B", dark)
        fc = style_color(st, "fontColor", "#111827", dark)
        fs = float(st.get("fontSize", 12))
        bold = int(st.get("fontStyle", 0)) % 2 == 1
        rounded = st.get("rounded") == "1"
        dashed = st.get("dashed") == "1"
        shadow = st.get("shadow") == "1"
        fill_opacity = st.get("fillOpacity")
        if st.get("gradientColor") and st.get("fillColor"):
            fill = f"url(#grad-{c['id']})"

        if st.get("shape") == "cylinder3":
            cylinder_svg(svg, x, y, w, h, fill, stroke, parsed, fs, fc, dark, fill_opacity=fill_opacity)
            continue
        if st.get("shape") == "ellipse":
            ellipse_svg(svg, x, y, w, h, fill, stroke, shadow=shadow)
            if c["value"]:
                text_svg(svg, x, y, w, lines, fs, fc, bold=bold, align="center", height=h)
            continue

        if fill != "none" or rounded:
            rect_svg(svg, x, y, w, h, fill, stroke, dashed, rounded, shadow=shadow, fill_opacity=fill_opacity)
        if st.get("accent"):
            rect_svg(svg, x + 2, y + 2, w - 4, 5, st["accent"], st["accent"], rounded=True, stroke_w=0)
        if st.get("badge"):
            badge_svg(svg, x + 24, y - 12, st["badge"], dark)
        if st.get("chip"):
            circle_x = x + 17
            svg.append(f'<circle cx="{circle_x:.1f}" cy="{y + h / 2:.1f}" r="8.5" fill="#F59E0B"/>')
            text_svg(
                svg, circle_x - 8, y + h / 2 - 8, 16, [st["chip"]], 10, "#FFFFFF",
                bold=True, align="center", height=16,
            )
        if st.get("icon") and st["icon"] in ICONS:
            bg = style_color(st, "iconbg", "#F1F5F9", dark)
            iconc = style_color(st, "iconstroke", "#475569", dark)
            r = float(st.get("iconr", 15))
            if w <= 80:
                draw_icon(svg, x + w / 2, y + h / 2, st["icon"], bg, iconc, r)
            else:
                draw_icon(svg, x + 42, y + h / 2, st["icon"], bg, iconc, r)
        align = st.get("align", "center")
        valign = st.get("verticalAlign", "middle")
        ls = st.get("letterSpacing")
        if not st.get("shape") and not rounded and fill == "none":
            text_svg(
                svg, x, y, w, lines, fs, fc, bold=bold, align=align, height=h,
                letter_spacing=float(ls) if ls else None,
            )
        elif c["value"]:
            render_block_text(
                svg, x, y, w, h, parsed, fs, fc, align=align, valign=valign, padding=10,
                letter_spacing=float(ls) if ls else None,
            )
    for c in edges:
        draw_edge(svg, c, cells, dark)
    svg.append("</svg>")
    return "\n".join(svg)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("drawio")
    ap.add_argument("-o", "--out", required=True)
    ap.add_argument("--dark", action="store_true")
    args = ap.parse_args()

    root = ET.parse(args.drawio).getroot()
    diagram = root.find(".//diagram")
    model = diagram.find(".//mxGraphModel")
    width = float(model.get("pageWidth") or 1920)
    height = float(model.get("pageHeight") or 1080)
    cells = {}
    for cell in model.iter("mxCell"):
        cid = cell.get("id")
        if cid in ("0", "1"):
            continue
        entry = {
            "id": cid,
            "vertex": cell.get("vertex") == "1",
            "edge": cell.get("edge") == "1",
            "source": cell.get("source"),
            "target": cell.get("target"),
            "value": cell.get("value") or "",
            "style": cell.get("style") or "",
        }
        geo = cell.find("mxGeometry")
        if geo is not None:
            entry["x"] = float(geo.get("x") or 0)
            entry["y"] = float(geo.get("y") or 0)
            entry["w"] = float(geo.get("width") or 0)
            entry["h"] = float(geo.get("height") or 0)
            pts = geo.find("Array")
            if pts is not None:
                entry["points"] = [
                    (float(p.get("x")), float(p.get("y"))) for p in pts.findall("mxPoint")
                ]
        cells[cid] = entry

    svg = render(cells, args.dark, width, height)
    with open(args.out, "w", encoding="utf-8") as f:
        f.write(svg)
    print(f"written: {args.out} ({len(svg)} bytes)")


if __name__ == "__main__":
    main()
