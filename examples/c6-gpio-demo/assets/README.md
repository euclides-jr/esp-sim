# OLED demo image

`mountains.svg` is the editable 128×64 monochrome source created for this demo.
`mountains.ssd1306.bin` contains 1024 bytes: eight pages, 128 columns per page,
with each byte encoding eight vertical pixels (bit 0 is the top pixel).

Regenerate after editing the SVG:

```sh
python3 examples/c6-gpio-demo/tools/build-image.py
```

The converter requires ImageMagick (`magick`). Rebuild and package the firmware
using the commands in PLAN.md. The bitmap is embedded in flash via `include_bytes!`.
