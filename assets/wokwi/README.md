# Wokwi LED artwork

Source: https://github.com/wokwi/wokwi-elements/blob/5178c0cc1b455719fdf562169293797e29d73dac/src/led-element.ts

License: MIT; see LICENSE. The SVG geometry is extracted from renderSVG(), with the Lit template expressions replaced by fixed red on/off values. PNG previews are rasterized at 4× resolution for GPUI image rendering. Simulation and pin mapping are implemented separately in this app.

## Push button

Source: https://github.com/wokwi/wokwi-elements/blob/5178c0cc1b455719fdf562169293797e29d73dac/src/pushbutton-element.ts

MIT licensed under the same LICENSE. Extracted renderSVG() geometry, removed the optional x-ray overlay and CSS-only active circle, resolved gradient IDs, and substituted red released/pressed colors. PNG variants are rasterized from these SVGs.

## Resistor

Source: https://github.com/wokwi/wokwi-elements/blob/5178c0cc1b455719fdf562169293797e29d73dac/src/resistor-element.ts

MIT licensed; extracted SVG with fixed red/red/brown bands for 220 ohms. PNG rasterized from the SVG.
