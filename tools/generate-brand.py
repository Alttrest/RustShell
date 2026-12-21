"""Generate the RustShell Windows icon and preview at high resolution (Pillow)."""
from pathlib import Path
from PIL import Image, ImageDraw

root = Path(__file__).resolve().parents[1] / "assets"
root.mkdir(exist_ok=True)
scale = 4
def box(values):
    return tuple(round(v * scale) for v in values)
def gradient(mask, start, end):
    image = Image.new("RGBA", (1024, 1024))
    pixels = image.load()
    for y in range(1024):
        for x in range(1024):
            t = (x+y)/2046
            pixels[x,y] = tuple(round(a+(b-a)*t) for a,b in zip(start,end))+(255,)
    image.putalpha(mask)
    return image
mask = Image.new("L", (1024,1024))
ImageDraw.Draw(mask).rounded_rectangle(box((12,12,244,244)),radius=54*scale,fill=255)
im = gradient(mask,(23,55,94),(16,28,56))
d = ImageDraw.Draw(im)
d.rounded_rectangle(box((56,51,173,110)),radius=12*scale,fill="#5277a6")
mask = Image.new("L", im.size)
ImageDraw.Draw(mask).rounded_rectangle(box((56,79,200,198)),radius=19*scale,fill=255)
im.alpha_composite(gradient(mask,(103,225,226),(82,136,255)))
d = ImageDraw.Draw(im)
for points in [[(82,111),(104,132),(82,153)],[(118,153),(150,153)]]:
    d.line([box(p) for p in points],fill="#142b4b",width=11*scale,joint="curve")
    for x,y in points:
        d.ellipse(box((x-5.5,y-5.5,x+5.5,y+5.5)),fill="#142b4b")
d.line([box((72,84)),box((184,84))],fill="#b1eff4",width=3*scale)
d.ellipse(box((178,92,186,100)),fill="#e1ffff")
im.resize((256,256),Image.Resampling.LANCZOS).save(root/"rustshell.png")
im.save(root/"rustshell.ico",sizes=[(n,n) for n in (16,20,24,32,40,48,64,128,256)])
