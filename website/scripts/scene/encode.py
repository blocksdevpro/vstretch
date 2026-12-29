"""Renders (full-<light|dark>-<wide|tall>.exr in the current folder) to the AVIFs in public/scene.
Usage: python encode.py <public/scene> [prefix]. Needs numpy, pillow, openexr and ffmpeg with libaom."""
import sys, os, subprocess, numpy as np
from PIL import Image
from grade import grade
out = sys.argv[1]; pre = sys.argv[2] if len(sys.argv) > 2 else "full"
def fit(a, w):
    h0, w0 = a.shape[:2]; h = round(h0*w/w0/2)*2
    if (w, h) == (w0, h0): return a
    return np.stack([np.asarray(Image.fromarray(a[..., c].astype("float32"), "F").resize((w, h), Image.LANCZOS)) for c in range(3)], -1).clip(0, 1)
def save(a, w, name, crf):
    a = fit(a, w); h = a.shape[0]; f = f"{out}/{name}-{w}.avif"
    a = np.clip(a+np.random.default_rng(3).normal(0, .0012, a.shape[:2])[..., None], 0, 1)      # keeps the night wall free of bands
    p = subprocess.run(["ffmpeg","-y","-v","error","-f","rawvideo","-pix_fmt","rgb48le","-s",f"{w}x{h}","-i","-","-vf","scale=out_color_matrix=bt709:out_range=full,format=yuv420p10le","-c:v","libaom-av1","-still-picture","1","-cpu-used","3","-crf",str(crf),"-aom-params","tune=ssim","-color_range","pc","-colorspace","bt709","-color_primaries","bt709","-color_trc","iec61966-2-1",f], input=(a*65535).round().astype("<u2").tobytes(), capture_output=True)
    if p.returncode: print(p.stderr.decode()[-400:]); sys.exit(1)
    print(os.path.basename(f), (w, h), os.path.getsize(f)//1024, "KB")
# The other pictures: the opponent up close, the yard with nobody in it, and the wallpaper.
for m in ("light", "dark"):
    for name, ws, q, k in (("close", (1026, 640), 24, {}), ("empty", (2560, 1600), 24, {}), ("wall", (1600, 800), 6, {"ev": 1.35} if m == "light" else {"ev": 1.0})):
        if os.path.exists(f := f"{pre}-{m}-{name}.exr"):
            a = grade(f, m, **k)
            for s in ws: save(a, s, f"{name}-{m}", q)
for m in ("light", "dark"):
    if not os.path.exists(f"{pre}-{m}-wide.exr"): continue
    q = {"light": 22, "dark": 19}[m]
    w, t = grade(f"{pre}-{m}-wide.exr", m), grade(f"{pre}-{m}-tall.exr", m)
    H = t.shape[0]; pw = round(H*.75); x = (t.shape[1]-pw)//2; p = t[:, x:x+pw]
    for name, a, ws in (("wide", w, (3840, 2960)), ("mid", t, (2600, 1300)), ("tall", p, (1560, 1080))):
        for s in ws: save(a, s, f"{name}-{m}", q)
    Image.fromarray((fit(w, 2560)*255).round().astype("uint8")).save(f"{out}/wide-{m}.webp", quality=74, method=6)
    print(f"wide-{m}.webp", os.path.getsize(f"{out}/wide-{m}.webp")//1024, "KB")
