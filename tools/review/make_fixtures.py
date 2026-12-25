"""Generate review fixtures. Usage: python3 -I make_fixtures.py <out_dir> <photo_png>"""
import io, os, struct, sys
from PIL import Image, ImageDraw, ImageCms
out, photo_src = sys.argv[1], sys.argv[2]
os.makedirs(out, exist_ok=True)
# 1. EXIF orientation 6 (camera held portrait): stored 60x40, should display 40x60
img = Image.new("RGB", (60, 40), (200, 50, 50)); d = ImageDraw.Draw(img); d.rectangle([0, 0, 15, 39], fill=(20, 20, 220))
exif = Image.Exif(); exif[0x0112] = 6; exif[0x010F] = "ReviewCam"
img.save(f"{out}/exif_rot6.jpg", quality=95, exif=exif.tobytes())
# 2. ICC profile (sRGB built by PIL; presence check only) + DPI
srgb = ImageCms.ImageCmsProfile(ImageCms.createProfile("sRGB")).tobytes()
Image.new("RGB", (64, 48), (10, 120, 200)).save(f"{out}/icc.png", icc_profile=srgb, dpi=(300, 300))
Image.new("RGB", (64, 48), (10, 120, 200)).save(f"{out}/icc.jpg", icc_profile=srgb, quality=95, dpi=(300, 300))
# 3. animated GIF / WebP (3 frames)
frames = [Image.new("RGB", (40, 30), c) for c in [(255, 0, 0), (0, 255, 0), (0, 0, 255)]]
frames[0].save(f"{out}/anim.gif", save_all=True, append_images=frames[1:], duration=200, loop=0)
frames[0].save(f"{out}/anim.webp", save_all=True, append_images=frames[1:], duration=200, loop=0)
# 4. transparent edge: opaque red disc on fully transparent BLACK background
t = Image.new("RGBA", (64, 64), (0, 0, 0, 0)); ImageDraw.Draw(t).ellipse([8, 8, 56, 56], fill=(255, 0, 0, 255))
t.save(f"{out}/disc_rgba.png")
# 5. 16-bit PNG gradient
import array
w, h = 64, 16
g = Image.new("I;16", (w, h)); g.putdata([int(x / (w - 1) * 65535) for y in range(h) for x in range(w)])
g.save(f"{out}/gray16.png")
# 6. CMYK JPEG
Image.new("CMYK", (40, 30), (0, 200, 200, 0)).save(f"{out}/cmyk.jpg", quality=95)
# 7. photo-like JPEG (from report screenshot) at q90 and big versions
p = Image.open(photo_src).convert("RGB")
p.save(f"{out}/photo.jpg", quality=90)
big = p.resize((6000, int(6000 * p.height / p.width)), Image.LANCZOS)
big.save(f"{out}/big_6000.jpg", quality=90)
mid = p.resize((1920, int(1920 * p.height / p.width)), Image.LANCZOS)
os.makedirs(f"{out}/batch200", exist_ok=True)
for i in range(200):
    mid.save(f"{out}/batch200/img_{i:03}.jpg", quality=88)
# 8. name collisions across subfolders + unicode
for sub in ["a", "b"]:
    os.makedirs(f"{out}/collide/{sub}", exist_ok=True)
    Image.new("RGB", (20, 20), (1, 2, 3)).save(f"{out}/collide/{sub}/same.png")
os.makedirs(f"{out}/中文 資料夾 #1", exist_ok=True)
p.resize((256, int(256 * p.height / p.width))).save(f"{out}/中文 資料夾 #1/圖片 (測試)＆😀.png")
# 9. PIL reference for JPEG size comparison
print("photo size", p.size)
