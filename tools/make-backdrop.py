"""Generate the original abstract backdrop used in the documentation demo."""
import numpy as np
from PIL import Image
from pathlib import Path

w, h = 1920, 1080
x, y = np.meshgrid(np.linspace(0, 1, w), np.linspace(0, 1, h))
base = np.zeros((h, w, 3), dtype=np.float64)
base[:] = [12, 21, 39]
def glow(cx, cy, sx, sy, color, strength):
    global base
    a = np.exp(-((x-cx)/sx)**2 - ((y-cy)/sy)**2) * strength
    base = base*(1-a[...,None]) + np.array(color)*a[...,None]
glow(.22,.23,.65,.72,[42,83,119],.85)
glow(.89,.85,.48,.58,[57,49,105],.85)
glow(.65,.04,.39,.42,[38,103,126],.55)
# Layered curved surfaces with directional highlights and soft shadows.
for center, width, phase, tint in [
    (.82,.23,.3,[43,83,134]),
    (1.06,.21,1.0,[74,81,143]),
    (1.28,.19,1.8,[99,91,163]),
]:
    curve = center - .46*x + .16*np.sin(4.2*x+phase)
    d = (y-curve)/width
    shadow = np.exp(-((d-1.05)/.22)**2)*.32
    base *= (1-shadow[...,None])
    mask = np.clip((1.0-np.abs(d))*32,0,1)
    shade = .30 + .50*np.exp(-((d+.40)/.62)**2)
    edge = np.exp(-((d+.94)/.045)**2)*.33
    surface = np.array(tint)[None,None,:]*(shade[...,None]+.35)
    surface += np.array([84,115,136])*edge[...,None]
    base = base*(1-mask[...,None])+surface*mask[...,None]
vignette = np.clip(1-.20*((x-.5)**2+(y-.5)**2),.7,1)
base *= vignette[...,None]
noise = np.random.default_rng(7).normal(0,.38,(h,w,1))
image = Image.fromarray(np.uint8(np.clip(base+noise,0,255)), "RGB")
image.save(Path(__file__).resolve().parents[1]/"docs"/"demo-backdrop.jpg", quality=95, subsampling=0)
