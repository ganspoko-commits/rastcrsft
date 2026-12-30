import math
import base

count = int(base.args[0]) if base.args else 60
for i in range(count):
    angle = i * 2.4
    radius = 0.42 * math.sqrt(i)
    base.circle(radius * math.cos(angle), radius * math.sin(angle),
                0, 0, 0.14, 0x54dabb if i % 2 else 0xffb647)
print("Кругов", count)
