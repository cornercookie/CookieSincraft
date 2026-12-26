"""Test images with known content for the end-to-end run."""
import os

from PIL import Image, ImageDraw


def photo(w, h):
    img = Image.new("RGB", (w, h))
    px = img.load()
    for y in range(h):
        for x in range(w):
            px[x, y] = ((x * 255) // w, (y * 255) // h, ((x ^ y) * 7) & 255)
    d = ImageDraw.Draw(img)
    d.ellipse([w // 4, h // 4, w // 2, h // 2], fill=(250, 230, 40))
    d.rectangle([w // 2, h // 2, w * 3 // 4, h * 3 // 4], outline=(255, 255, 255), width=3)
    return img


def make(root):
    os.makedirs(root, exist_ok=True)
    photo(800, 600).save(f"{root}/photo.jpg", quality=90)
    a = Image.new("RGBA", (300, 200), (0, 0, 0, 0))
    ImageDraw.Draw(a).ellipse([40, 30, 260, 170], fill=(255, 40, 40, 255))
    ImageDraw.Draw(a).rectangle([0, 0, 30, 30], fill=(0, 120, 255, 128))
    a.save(f"{root}/alpha.png")
    photo(640, 480).save(f"{root}/pic.webp", quality=80)
    frames = [Image.new("RGB", (120, 90), c) for c in [(255, 0, 0), (0, 255, 0), (0, 0, 255)]]
    frames[0].save(f"{root}/anim.gif", save_all=True, append_images=frames[1:], duration=200, loop=0)
    # Camera held upright: pixels stored 600x400, EXIF says rotate 90° (display 400x600).
    p = photo(600, 400)
    ImageDraw.Draw(p).rectangle([0, 0, 80, 399], fill=(0, 0, 255))  # blue band on the stored left = top once rotated
    exif = Image.Exif()
    exif[0x0112] = 6
    p.save(f"{root}/portrait.jpg", quality=92, exif=exif.tobytes())
    return {
        "photo.jpg": ("JPEG", (800, 600), False),
        "alpha.png": ("PNG", (300, 200), True),
        "pic.webp": ("WEBP", (640, 480), False),
        "anim.gif": ("GIF", (120, 90), False),
        "portrait.jpg": ("JPEG", (400, 600), False),
    }
