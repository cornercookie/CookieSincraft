#!/usr/bin/env python3
"""One-off fix for the Anime4K WGSL passes (task #5).

The generator wrote `out{c} += sum_k col[c][k] * v[k]`, i.e. it used each GLSL
mat4 *column* as an output row. GLSL `mat4(a..p) * v` is column-major, so the
correct expression is `out{r} += sum_c col[c][r] * v[c]`. This script
transposes every 4x4 weight block in place and clamps every textureLoad
coordinate to the texture (mpv's texOff clamps to edge; WGSL out-of-bounds
loads are undefined). Run from the repo root.
"""
import re
import sys
from pathlib import Path

DIR = Path("src-tauri/shaders/anime4k_cnn_passes")
LINE = re.compile(r"^(\s*)out(\d) = out\2 \+ \((.*)\);$")
TERM = re.compile(r"\(([-0-9.e+]+) \* (v\w+)\[(\d)\]\)")

for path in sorted(DIR.glob("conv2d*.wgsl")):
    lines = path.read_text().split("\n")
    out = []
    i = 0
    blocks = 0
    while i < len(lines):
        m = LINE.match(lines[i])
        if m and "*" in m.group(3):
            group = lines[i : i + 4]
            parsed = []
            for c, l in enumerate(group):
                mm = LINE.match(l)
                assert mm and int(mm.group(2)) == c, (path, l)
                terms = TERM.findall(mm.group(3))
                assert len(terms) == 4 and [int(t[2]) for t in terms] == [0, 1, 2, 3], l
                parsed.append(terms)
            var = parsed[0][0][1]
            indent = m.group(1)
            for r in range(4):
                expr = " + ".join(f"({parsed[c][r][0]} * {var}[{c}])" for c in range(4))
                out.append(f"{indent}out{r} = out{r} + ({expr});")
            i += 4
            blocks += 1
            continue
        out.append(lines[i])
        i += 1
    text = "\n".join(out)
    text = text.replace(
        "vec2<i32>(floor(uv * src_dims + vec2<f32>(",
        "clamp_coord(floor(uv * src_dims + vec2<f32>(",
    )
    if "fn clamp_coord" not in text:
        text = text.replace(
            "fn relu_pos(",
            "fn clamp_coord(p: vec2<f32>) -> vec2<i32> {\n"
            "    let d = vec2<i32>(textureDimensions(source0)) - vec2<i32>(1);\n"
            "    return clamp(vec2<i32>(p), vec2<i32>(0), d);\n"
            "}\n\nfn relu_pos(",
            1,
        )
    # Each textureLoad(...) call had `vec2<i32>(floor(...)), 0)`; after the
    # replacement the extra closing paren still matches clamp_coord(...).
    path.write_text(text)
    print(f"{path.name}: transposed {blocks} blocks")
