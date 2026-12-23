# PSNR / SSIM against ground truth (higher = closer), plus side-by-side crops.
import sys, glob, os, json, numpy as np
from PIL import Image, ImageDraw
from skimage.metrics import peak_signal_noise_ratio as psnr, structural_similarity as ssim
idir, odirs, rdir = sys.argv[1], sys.argv[2].split(','), sys.argv[3]; os.makedirs(rdir, exist_ok=True)
ALGOS = ['lanczos3', 'fsr', 'nis', 'anime4k', 'realesr-animevideov3', 'realesr-general-x4v3', 'RealESRGAN_x4plus_anime_6B', 'RealESRGAN_x4plus']
def find(name, a):
    for d in odirs:
        p = f'{d}/{name}__{a}.png'
        if os.path.exists(p): return p
rows = []
for gt in sorted(glob.glob(f'{idir}/gt_*.png')):
    base = os.path.basename(gt)[3:-4]; g = np.array(Image.open(gt).convert('RGB'))
    for v in (base, base + '-jpeg'):
        for a in ALGOS:
            p = find('lr_' + v, a)
            if not p: continue
            o = np.array(Image.open(p).convert('RGB'))[:g.shape[0], :g.shape[1]]
            rows.append({'image': v, 'algo': a, 'psnr': round(float(psnr(g, o)), 2),
                         'ssim': round(float(ssim(g, o, channel_axis=2)), 4)})
json.dump(rows, open(f'{rdir}/metrics.json', 'w'), indent=1)
by = {}
for r in rows: by.setdefault(r['algo'], []).append(r)
print('algo'.ljust(28), 'PSNR clean', 'PSNR jpeg', 'SSIM clean', 'SSIM jpeg')
for a in ALGOS:
    rs = by.get(a, []); c = [r for r in rs if not r['image'].endswith('jpeg')]; j = [r for r in rs if r['image'].endswith('jpeg')]
    m = lambda xs, k: np.mean([x[k] for x in xs]) if xs else float('nan')
    print(a.ljust(28), f"{m(c,'psnr'):10.2f} {m(j,'psnr'):9.2f} {m(c,'ssim'):10.4f} {m(j,'ssim'):9.4f}")
# montage: crop of each algorithm side by side
LABEL = {'lanczos3': 'Lanczos3 (現有 CPU)', 'fsr': 'FSR (現有)', 'nis': 'NIS (現有)', 'anime4k': 'Anime4K (現有)',
  'realesr-animevideov3': 'AI animevideov3 2.4MB', 'realesr-general-x4v3': 'AI general-x4v3 4.7MB',
  'RealESRGAN_x4plus_anime_6B': 'AI x4plus_anime 17MB', 'RealESRGAN_x4plus': 'AI x4plus 64MB', 'gt': '原圖 (正確答案)'}
def montage(name, box, out, gtpath=None, algos=ALGOS, zoom=2):
    tiles = []
    if gtpath: tiles.append(('gt', Image.open(gtpath).convert('RGB').crop(box)))
    for a in algos:
        p = find(name, a)
        if p: tiles.append((a, Image.open(p).convert('RGB').crop(box)))
    w, h = (box[2]-box[0])*zoom, (box[3]-box[1])*zoom; cols = 3; rws = (len(tiles)+cols-1)//cols
    try:
        from PIL import ImageFont; font = ImageFont.truetype('/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc', 22)
    except Exception: font = None
    M = Image.new('RGB', (cols*w, rws*(h+34)), (255, 255, 255)); d = ImageDraw.Draw(M)
    for i, (a, t) in enumerate(tiles):
        x, y = (i % cols)*w, (i//cols)*(h+34); M.paste(t.resize((w, h), Image.NEAREST), (x, y+34)); d.text((x+6, y+4), LABEL[a], fill=(0, 0, 0), font=font)
    M.save(f'{rdir}/{out}.png')
montage('lr_anime-jpeg', (230, 230, 480, 380), '比較-動漫線條', f'{idir}/gt_anime.png')
montage('lr_astronaut-jpeg', (150, 60, 350, 260), '比較-照片人像', f'{idir}/gt_astronaut.png')
montage('lr_cat-jpeg', (120, 60, 320, 200), '比較-照片貓毛', f'{idir}/gt_cat.png')
montage('real_anime2', (300, 250, 600, 500), '比較-真實低解析動漫圖', None, zoom=1)
print('montages written')
