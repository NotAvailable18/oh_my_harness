"""Собирает иконку приложения: глиф «AI-чип» поверх фиолетовой подложки, чтобы
не терялся на тёмном и светлом фоне. Источник — assets/glyph-src.png (прозрачный,
чёрный контур), на выходе src-tauri/icons/app-1024.png (1024×1024 RGBA)."""

from PIL import Image, ImageDraw, ImageFilter

S = 1024
PLATE_TOP = (46, 30, 88)
PLATE_BOTTOM = (18, 13, 30)
RING = (167, 139, 250, 190)
RING_INNER = (139, 92, 246, 70)
GLYPH_TOP = (246, 244, 255)
GLYPH_BOTTOM = (172, 145, 250)


def vgrad(size, top, bottom):
    w, h = size
    strip = Image.new("RGBA", (1, h))
    for y in range(h):
        t = y / max(1, h - 1)
        strip.putpixel((0, y), tuple(int(a + (b - a) * t) for a, b in zip(top, bottom)) + (255,))
    return strip.resize((w, h), Image.NEAREST)


def main() -> None:
    glyph = Image.open("assets/glyph-src.png").convert("RGBA")
    alpha = glyph.split()[3]
    glyph = glyph.crop(alpha.getbbox())
    alpha = alpha.crop(alpha.getbbox())

    # подложка: скруглённый квадрат с вертикальным градиентом и кольцом
    plate = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    shape = Image.new("L", (S, S), 0)
    ImageDraw.Draw(shape).rounded_rectangle([16, 16, S - 16, S - 16], radius=210, fill=255)
    plate.paste(vgrad((S, S), PLATE_TOP, PLATE_BOTTOM), (0, 0), shape)
    edge = ImageDraw.Draw(plate)
    edge.rounded_rectangle([16, 16, S - 16, S - 16], radius=210, outline=RING, width=10)
    edge.rounded_rectangle([46, 46, S - 46, S - 46], radius=180, outline=RING_INNER, width=3)

    # глиф: тот же альфа-канал, но залитый светлым фиолетовым градиентом
    tw, th = glyph.size
    span = 620
    scale = span / max(tw, th)
    size = (int(round(tw * scale)), int(round(th * scale)))
    tinted_alpha = alpha.resize(size, Image.LANCZOS)
    tinted = Image.new("RGBA", size, (0, 0, 0, 0))
    tinted.paste(vgrad(size, GLYPH_TOP, GLYPH_BOTTOM), (0, 0), tinted_alpha)

    glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    glow_layer = Image.new("RGBA", size, (139, 92, 246, 255))
    glow_layer.putalpha(tinted_alpha)
    glow.paste(glow_layer, ((S - size[0]) // 2, (S - size[1]) // 2))
    glow = glow.filter(ImageFilter.GaussianBlur(16))
    glow.putalpha(glow.split()[3].point(lambda v: int(v * 0.5)))

    out = Image.alpha_composite(plate, glow)
    out.paste(tinted, ((S - size[0]) // 2, (S - size[1]) // 2), tinted)
    out.save("src-tauri/icons/app-1024.png")

    # маленькие превью, чтобы проверить читаемость на 32 и 48 px
    for n in (48, 32, 16):
        small = out.resize((n, n), Image.LANCZOS)
        canvas = Image.new("RGBA", (n * 4 + 12, n + 8), (0, 0, 0, 0))
        dark = Image.new("RGBA", (n, n), (11, 11, 15, 255))
        light = Image.new("RGBA", (n, n), (240, 240, 245, 255))
        canvas.paste(dark, (4, 4))
        canvas.paste(small, (4, 4), small)
        canvas.paste(light, (n + 8, 4))
        canvas.paste(small, (n + 8, 4), small)
        canvas.save(f"assets/icon-check-{n}.png")
    print("app-1024.png готов")


if __name__ == "__main__":
    main()
