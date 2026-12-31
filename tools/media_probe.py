"""Generate disposable Android test inputs in CI only."""
from pathlib import Path
from PIL import Image
import soundfile as sf

root = Path("app/src/debug/assets/probe")
for ext in ("png", "jpg", "jpeg", "webp"):
    Image.new("RGB", (7, 5), (255, 0, 0)).save(root / ("tile." + ext))
(root / "tile.png.import").write_text('[remap]\nuid="uid://b123"\npath="res://.godot/imported/missing.ctex"\n')
for ext in ("wav", "mp3", "ogg"):
    sf.write(root / ("silence." + ext), [0.0] * 22050, 44100)
