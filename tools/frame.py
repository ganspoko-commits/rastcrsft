"""Check actual 3D colors away from the top and bottom controls."""
from PIL import Image
import sys
frame=Image.open(sys.argv[1]).convert("RGB")
frame.thumbnail((400,400))
w,h=frame.size
ore=actor=0
for y in range(h//6,4*h//5):
    for x in range(w//5,4*w//5):
        r,g,b=frame.getpixel((x,y))
        ore+=r>55 and r>1.3*g and g>1.1*b
        actor+=g>75 and g>1.5*r and b>1.4*r and g>b
print("FRAME", frame.size, "ore",ore,"actor",actor)
if ore<10 or actor<4: raise SystemExit("Scene colors missing in captured frame")
