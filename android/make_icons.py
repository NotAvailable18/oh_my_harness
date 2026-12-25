from PIL import Image, ImageDraw
import os

src = Image.open(r"D:\AI\Documents\oh_my_harness\src-tauri\icons\icon.png").convert("RGBA")
res = r"D:\AI\Documents\oh_my_harness\android\app\src\main\res"
dens = {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}
for d, size in dens.items():
    out = os.path.join(res, f"mipmap-{d}")
    os.makedirs(out, exist_ok=True)
    im = src.resize((size, size), Image.LANCZOS)
    im.save(os.path.join(out, "ic_launcher.png"))
    rnd = im.copy()
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).ellipse((0, 0, size - 1, size - 1), fill=255)
    rnd.putalpha(mask)
    rnd.save(os.path.join(out, "ic_launcher_round.png"))
print("ok")