import sys
from PIL import Image, ImageOps, ImageDraw, ImageFont
R, D = sys.argv[1], sys.argv[2]
font = ImageFont.truetype("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 22)
bgc = (170, 210, 240, 255)
def on_bg(im):
    bg = Image.new("RGBA", im.size, bgc); bg.alpha_composite(im.convert("RGBA")); return bg.convert("RGB")
src = Image.open(f"{R}/fix/disc_rgba.png")
ref = src.resize((256, 256), Image.LANCZOS)  # PIL premultiplies alpha
ours = Image.open(f"{R}/out/disc_cpu_lanczos3.png")
box = (20, 20, 84, 84)
tiles = [("正確做法（參考）", ref), ("目前 CPU Lanczos3", ours), ("目前 AI 動漫", Image.open(f"{R}/out/disc_ai_realesrgan-anime.png"))]
c = Image.new("RGB", (3 * 330 + 10, 380), (255, 255, 255)); d = ImageDraw.Draw(c)
for i, (t, im) in enumerate(tiles):
    c.paste(on_bg(im).crop(box).resize((320, 320), Image.NEAREST), (10 + i * 330, 50)); d.text((10 + i * 330, 10), t, fill=(0, 0, 0), font=font)
c.save(f"{D}/01-透明邊緣變黑.png")
o = ImageOps.exif_transpose(Image.open(f"{R}/fix/exif_rot6.jpg")).resize((160, 240), Image.NEAREST)
r = Image.open(f"{R}/out/exif_rot6_x2.jpg").resize((240, 160), Image.NEAREST)
c = Image.new("RGB", (640, 320), (255, 255, 255)); c.paste(o, (10, 60)); c.paste(r, (330, 60)); d = ImageDraw.Draw(c)
d.text((10, 10), "相機照片（應該是直的）", fill=(0, 0, 0), font=font); d.text((330, 10), "放大後：變成橫的", fill=(0, 0, 0), font=font)
c.save(f"{D}/02-照片方向錯誤.png")
