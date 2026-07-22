from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter


ROOT = Path(__file__).resolve().parent
SOURCE = Path("/Applications/SakuraCat.app/Contents/Resources/assets/icon.png")
TARGET = ROOT / "src-tauri" / "icons" / "icon.png"
PREVIEW = ROOT / "icon-preview.png"


def rounded_rectangle(draw, box, radius, fill):
    draw.rounded_rectangle(box, radius=radius, fill=fill)


base = Image.open(SOURCE).convert("RGBA").resize((512, 512), Image.LANCZOS)

shadow = Image.new("RGBA", base.size, (0, 0, 0, 0))
shadow_draw = ImageDraw.Draw(shadow)
rounded_rectangle(shadow_draw, (284, 292, 486, 486), 54, (0, 0, 0, 120))
shadow = shadow.filter(ImageFilter.GaussianBlur(16))

badge = Image.new("RGBA", base.size, (0, 0, 0, 0))
badge_draw = ImageDraw.Draw(badge)
rounded_rectangle(badge_draw, (272, 280, 480, 480), 56, (15, 103, 216, 255))
rounded_rectangle(badge_draw, (286, 294, 466, 466), 42, (38, 139, 255, 255))

# Rule-list glyph.
for y in (334, 376, 418):
    badge_draw.rounded_rectangle((334, y - 7, 430, y + 7), radius=7, fill=(255, 255, 255, 245))
    badge_draw.ellipse((304, y - 9, 322, y + 9), fill=(255, 255, 255, 245))

# Small direct/proxy check mark.
badge_draw.line((354, 434, 374, 452, 420, 402), fill=(255, 255, 255, 255), width=16)

composed = Image.alpha_composite(base, shadow)
composed = Image.alpha_composite(composed, badge)

TARGET.parent.mkdir(parents=True, exist_ok=True)
composed.save(TARGET)
composed.save(PREVIEW)

print(f"wrote {TARGET}")
print(f"wrote {PREVIEW}")
