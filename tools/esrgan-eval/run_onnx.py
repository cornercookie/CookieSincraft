# Tiled ONNX Runtime inference (CPU) for each exported model. Tile + overlap pad,
# like realesrgan-ncnn-vulkan, so memory stays bounded for large images.
import sys, glob, os, time, json, numpy as np, onnxruntime as ort
from PIL import Image
mdir, idir, odir = sys.argv[1:4]; os.makedirs(odir, exist_ok=True)
TILE, PAD = 192, 12
def run(sess, img, scale):
    h, w, _ = img.shape; x = img.astype(np.float32).transpose(2, 0, 1)[None] / 255.0
    out = np.zeros((1, 3, h * scale, w * scale), np.float32)
    for ty in range(0, h, TILE):
        for tx in range(0, w, TILE):
            y0, x0, y1, x1 = max(ty - PAD, 0), max(tx - PAD, 0), min(ty + TILE + PAD, h), min(tx + TILE + PAD, w)
            o = sess.run(None, {'input': x[:, :, y0:y1, x0:x1]})[0]
            cy, cx = (ty - y0) * scale, (tx - x0) * scale
            th, tw = (min(ty + TILE, h) - ty) * scale, (min(tx + TILE, w) - tx) * scale
            out[:, :, ty*scale:ty*scale+th, tx*scale:tx*scale+tw] = o[:, :, cy:cy+th, cx:cx+tw]
    return (out[0].transpose(1, 2, 0).clip(0, 1) * 255 + 0.5).astype(np.uint8)
so = ort.SessionOptions(); so.intra_op_num_threads = int(os.environ.get('THREADS', '4'))
times = {}
models = sys.argv[4].split(',')
for m in models:
    sess = ort.InferenceSession(f'{mdir}/{m}.onnx', so, providers=['CPUExecutionProvider'])
    scale = 2 if 'x2' in m else 4
    for f in sorted(glob.glob(f'{idir}/lr_*.png')) + sorted(glob.glob(f'{idir}/real_*.jpg')):
        img = np.array(Image.open(f).convert('RGB')); t = time.time(); o = run(sess, img, scale)
        dt = time.time() - t; name = os.path.splitext(os.path.basename(f))[0]
        if scale == 2:  # bring x2 models to x4 with a second pass so all rows compare at x4
            o = run(sess, o, 2); dt = time.time() - t
        Image.fromarray(o).save(f'{odir}/{name}__{m}.png'); times.setdefault(m, {})[name] = round(dt, 3)
        print(m, name, img.shape[:2], f'{dt:.2f}s', flush=True)
json.dump(times, open(f'{odir}/times_{"_".join(models)}.json', 'w'), indent=1)
