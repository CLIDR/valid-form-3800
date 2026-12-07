"""Genera assets/app.ico: monitor con un check sobre un cuadrado redondeado azul.
Uso: python tools/icono.py  (requiere Pillow). Se dibuja a 1024 px y se reduce para que quede suave."""
from PIL import Image, ImageDraw

N = 1024
im = Image.new("RGBA", (N, N), (0, 0, 0, 0))
d = ImageDraw.Draw(im)
d.rounded_rectangle((40, 40, N - 40, N - 40), radius=220, fill="#1d4ed8")

blanco = "white"
t = 56  # grosor de trazo
# Pantalla
d.rounded_rectangle((210, 250, 814, 660), radius=60, outline=blanco, width=t)
# Pie y base
d.rectangle((N // 2 - t // 2, 660, N // 2 + t // 2, 770), fill=blanco)
d.rounded_rectangle((350, 750, 674, 750 + t), radius=t // 2, fill=blanco)
# Check dentro de la pantalla
d.line([(390, 460), (480, 550), (640, 380)], fill=blanco, width=t, joint="curve")
for x, y in [(390, 460), (640, 380)]:
    d.ellipse((x - t // 2, y - t // 2, x + t // 2, y + t // 2), fill=blanco)

im.save("assets/app.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
