#!/usr/bin/env python3
"""Independent NumPy reference for Anime4K_Upscale_CNN_x2_M (task #5).

Reads the weights straight from the upstream GLSL (column-major mat4, the
GLSL convention) and runs the 9 hooks on the CPU, so the WGSL port can be
checked pixel by pixel.

Usage: anime4k_reference.py <glsl> <input.png> <gpu_output_2x.png>
Prints max / mean absolute RGB difference (0-255 scale) and exits 1 when the
mean difference exceeds 1.0.
"""
import re
import sys

import numpy as np
from PIL import Image

NUM = r"-?\d+\.?\d*(?:e[+-]?\d+)?"


def hooks(text):
    return [b for b in re.split(r"(?=//!DESC)", text) if "//!HOOK MAIN" in b]


def mat(nums):
    # GLSL mat4(a..p): first four numbers are column 0.
    return np.array(nums, dtype=np.float64).reshape(4, 4).T


def shift(img, dx, dy):
    h, w = img.shape[:2]
    ys = np.clip(np.arange(h) + dy, 0, h - 1)
    xs = np.clip(np.arange(w) + dx, 0, w - 1)
    return img[ys][:, xs]


def conv3x3(block, src, first):
    pos = np.maximum(src, 0)
    neg = np.maximum(-src, 0)
    out = np.zeros_like(src)
    pat = re.compile(r"mat4\(([^)]*)\)\s*\*\s*go_(\d)\(\s*(" + NUM + r")\s*,\s*(" + NUM + r")\s*\)")
    for m in pat.finditer(block):
        nums = [float(x) for x in re.findall(NUM, m.group(1))]
        which = int(m.group(2))
        dx, dy = int(float(m.group(3))), int(float(m.group(4)))
        v = src if first else (pos if which == 0 else neg)
        out += shift(v, dx, dy) @ mat(nums).T
    bias = re.search(r"result \+= vec4\(([^)]*)\);", block)
    out += np.array([float(x) for x in re.findall(NUM, bias.group(1))])
    return out


def conv_last(block, feats):
    out = np.zeros_like(feats[0])
    for m in re.finditer(r"mat4\(([^)]*)\)\s*\*\s*g_(\d+)", block):
        nums = [float(x) for x in re.findall(NUM, m.group(1))]
        g = int(m.group(2))
        f = feats[g // 2]
        v = np.maximum(f, 0) if g % 2 == 0 else np.maximum(-f, 0)
        out += v @ mat(nums).T
    bias = re.findall(r"result \+= vec4\(([^)]*)\);", block)[-1]
    out += np.array([float(x) for x in re.findall(NUM, bias)])
    return out


def bilinear_2x(img):
    h, w = img.shape[:2]
    ys = (np.arange(2 * h) + 0.5) / 2 - 0.5
    xs = (np.arange(2 * w) + 0.5) / 2 - 0.5
    y0 = np.clip(np.floor(ys).astype(int), 0, h - 1)
    x0 = np.clip(np.floor(xs).astype(int), 0, w - 1)
    y1 = np.clip(y0 + 1, 0, h - 1)
    x1 = np.clip(x0 + 1, 0, w - 1)
    fy = np.clip(ys - np.floor(ys), 0, 1)[:, None, None]
    fx = np.clip(xs - np.floor(xs), 0, 1)[None, :, None]
    a = img[y0][:, x0]
    b = img[y0][:, x1]
    c = img[y1][:, x0]
    d = img[y1][:, x1]
    # Edge rows/cols where the clamped coordinate fell below 0.
    fy = np.where((ys < 0)[:, None, None], 0, fy)
    fx = np.where((xs < 0)[None, :, None], 0, fx)
    return (a * (1 - fx) + b * fx) * (1 - fy) + (c * (1 - fx) + d * fx) * fy


def run(glsl_text, rgba):
    bl = hooks(glsl_text)
    assert len(bl) == 9, len(bl)
    main = rgba
    feats = [conv3x3(bl[0], main, True)]
    for i in range(1, 7):
        feats.append(conv3x3(bl[i], feats[-1], False))
    last = conv_last(bl[7], feats)
    h, w = last.shape[:2]
    up = np.zeros((2 * h, 2 * w))
    up[0::2, 0::2] = last[:, :, 0]
    up[0::2, 1::2] = last[:, :, 1]
    up[1::2, 0::2] = last[:, :, 2]
    up[1::2, 1::2] = last[:, :, 3]
    base = bilinear_2x(main)
    out = base.copy()
    out[:, :, :3] += up[:, :, None]
    return np.clip(out, 0, 1)


def main():
    glsl, src, gpu = sys.argv[1:4]
    text = open(glsl, encoding="utf-8").read()
    rgba = np.asarray(Image.open(src).convert("RGBA"), dtype=np.float64) / 255.0
    ref = run(text, rgba)
    got = np.asarray(Image.open(gpu).convert("RGBA"), dtype=np.float64) / 255.0
    assert ref.shape == got.shape, (ref.shape, got.shape)
    diff = np.abs(ref[:, :, :3] - got[:, :, :3]) * 255
    print(f"anime4k reference vs GPU: max {diff.max():.2f}, mean {diff.mean():.3f} (0-255)")
    Image.fromarray((ref * 255 + 0.5).astype(np.uint8)).save(gpu.replace(".png", "_reference.png"))
    sys.exit(0 if diff.mean() <= 1.0 else 1)


if __name__ == "__main__":
    main()
