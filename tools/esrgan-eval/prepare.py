# Ground truth = images bundled with scikit-image (astronaut/chelsea/coffee: public domain
# or CC0 per skimage docs) + a synthetic anime-style frame. LR = GT shrunk 4x (area),
# also a JPEG q70 version to imitate typical web images.
import sys, io, numpy as np
from PIL import Image, ImageDraw
from skimage import data
out = sys.argv[1]
def save(name, arr):
    im = Image.fromarray(arr).convert('RGB'); w, h = im.size; im = im.crop((0, 0, w - w % 4, h - h % 4))
    im.save(f'{out}/gt_{name}.png')
    lr = im.resize((im.width // 4, im.height // 4), Image.BICUBIC, reducing_gap=None)
    lr.save(f'{out}/lr_{name}.png')
    b = io.BytesIO(); lr.save(b, 'JPEG', quality=70); b.seek(0); Image.open(b).convert('RGB').save(f'{out}/lr_{name}-jpeg.png')
save('astronaut', data.astronaut()); save('cat', data.chelsea()); save('coffee', data.coffee())
# anime-style: flat fills, dark outlines, eye-like shapes, hair strands, text
W, H = 768, 576; im = Image.new('RGB', (W, H), (238, 228, 214)); d = ImageDraw.Draw(im)
d.ellipse((180, 80, 560, 500), fill=(250, 214, 196), outline=(40, 30, 40), width=5)
for i in range(14):
    x = 190 + i * 26; d.line((x, 60, x + 30 - i * 3, 250 + (i % 4) * 18), fill=(60, 40, 90), width=6)
d.polygon([(170, 60), (580, 60), (560, 200), (190, 200)], fill=(110, 80, 150), outline=(40, 30, 40))
for cx in (290, 450):
    d.ellipse((cx - 45, 260, cx + 45, 350), fill=(255, 255, 255), outline=(40, 30, 40), width=4)
    d.ellipse((cx - 25, 270, cx + 25, 345), fill=(70, 120, 200), outline=(20, 20, 40), width=3)
    d.ellipse((cx - 12, 280, cx, 295), fill=(255, 255, 255))
d.arc((320, 380, 420, 440), 20, 160, fill=(150, 40, 60), width=4)
d.rectangle((600, 380, 740, 540), fill=(230, 120, 90), outline=(40, 30, 40), width=4)
d.text((610, 400), 'CookieSincraft 1234', fill=(20, 20, 20)); d.text((20, 520), 'thin text: Real-ESRGAN vs FSR', fill=(30, 30, 30))
save('anime', np.array(im))
print('ok')
