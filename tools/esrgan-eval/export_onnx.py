# Re-implements Real-ESRGAN's two network shapes (RRDBNet from BasicSR, SRVGGNetCompact
# from Real-ESRGAN, both BSD-3) and exports the official .pth weights to ONNX.
import sys, torch, torch.nn as nn, torch.nn.functional as F

class RDB(nn.Module):
    def __init__(s, nf=64, gc=32):
        super().__init__()
        s.conv1 = nn.Conv2d(nf, gc, 3, 1, 1); s.conv2 = nn.Conv2d(nf+gc, gc, 3, 1, 1)
        s.conv3 = nn.Conv2d(nf+2*gc, gc, 3, 1, 1); s.conv4 = nn.Conv2d(nf+3*gc, gc, 3, 1, 1)
        s.conv5 = nn.Conv2d(nf+4*gc, nf, 3, 1, 1); s.lrelu = nn.LeakyReLU(0.2, True)
    def forward(s, x):
        x1 = s.lrelu(s.conv1(x)); x2 = s.lrelu(s.conv2(torch.cat((x, x1), 1)))
        x3 = s.lrelu(s.conv3(torch.cat((x, x1, x2), 1))); x4 = s.lrelu(s.conv4(torch.cat((x, x1, x2, x3), 1)))
        return s.conv5(torch.cat((x, x1, x2, x3, x4), 1)) * 0.2 + x
class RRDB(nn.Module):
    def __init__(s, nf, gc=32):
        super().__init__(); s.rdb1 = RDB(nf, gc); s.rdb2 = RDB(nf, gc); s.rdb3 = RDB(nf, gc)
    def forward(s, x): return s.rdb3(s.rdb2(s.rdb1(x))) * 0.2 + x
class RRDBNet(nn.Module):
    def __init__(s, scale=4, nf=64, nb=23, gc=32):
        super().__init__(); s.scale = scale; inc = 3 * (16 if scale == 1 else 4 if scale == 2 else 1)
        s.conv_first = nn.Conv2d(inc, nf, 3, 1, 1); s.body = nn.Sequential(*[RRDB(nf, gc) for _ in range(nb)])
        s.conv_body = nn.Conv2d(nf, nf, 3, 1, 1); s.conv_up1 = nn.Conv2d(nf, nf, 3, 1, 1); s.conv_up2 = nn.Conv2d(nf, nf, 3, 1, 1)
        s.conv_hr = nn.Conv2d(nf, nf, 3, 1, 1); s.conv_last = nn.Conv2d(nf, 3, 3, 1, 1); s.lrelu = nn.LeakyReLU(0.2, True)
    def forward(s, x):
        if s.scale == 2: x = F.pixel_unshuffle(x, 2)
        f = s.conv_first(x); f = f + s.conv_body(s.body(f))
        f = s.lrelu(s.conv_up1(F.interpolate(f, scale_factor=2, mode='nearest')))
        f = s.lrelu(s.conv_up2(F.interpolate(f, scale_factor=2, mode='nearest')))
        return s.conv_last(s.lrelu(s.conv_hr(f)))
class SRVGG(nn.Module):
    def __init__(s, nf=64, nc=16, up=4):
        super().__init__(); s.up = up; b = [nn.Conv2d(3, nf, 3, 1, 1), nn.PReLU(nf)]
        for _ in range(nc): b += [nn.Conv2d(nf, nf, 3, 1, 1), nn.PReLU(nf)]
        b += [nn.Conv2d(nf, 3 * up * up, 3, 1, 1)]; s.body = nn.ModuleList(b); s.ups = nn.PixelShuffle(up)
    def forward(s, x):
        o = x
        for m in s.body: o = m(o)
        return s.ups(o) + F.interpolate(x, scale_factor=s.up, mode='nearest')

MODELS = {
  'RealESRGAN_x4plus': lambda: RRDBNet(4, 64, 23), 'RealESRGAN_x2plus': lambda: RRDBNet(2, 64, 23),
  'RealESRGAN_x4plus_anime_6B': lambda: RRDBNet(4, 64, 6),
  'realesr-animevideov3': lambda: SRVGG(64, 16, 4), 'realesr-general-x4v3': lambda: SRVGG(64, 32, 4),
}
src, dst = sys.argv[1], sys.argv[2]
for name, mk in MODELS.items():
    sd = torch.load(f'{src}/{name}.pth', map_location='cpu', weights_only=True)
    sd = sd.get('params_ema', sd.get('params', sd))
    net = mk(); net.load_state_dict(sd, strict=True); net.eval()
    for half in (False, True):
        m = net.half() if half else net.float()
        x = torch.rand(1, 3, 64, 64, dtype=torch.float16 if half else torch.float32)
        out = f'{dst}/{name}{"_fp16" if half else ""}.onnx'
        torch.onnx.export(m, x, out, input_names=['input'], output_names=['output'], opset_version=17,
            dynamic_axes={'input': {2: 'h', 3: 'w'}, 'output': {2: 'H', 3: 'W'}}, dynamo=False)
        print('wrote', out)
