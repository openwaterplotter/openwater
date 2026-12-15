# OpenWater logo

The OpenWater Chartplotter logo ("A · Wave", chosen 2026-10-27; Q8): a round mark
with two waves and a north line, and the name in Outfit. For the app and the website
(openwaterplotter.com).

Each file comes in two colourings:
- **`on-dark`**: light marks, for dark backgrounds (the splash screen, a dark site header).
- **`on-light`**: dark marks, for white or light backgrounds.

| File | What |
|------|------|
| `openwater-icon-*.svg` | The mark alone (168 × 168) |
| `openwater-logo-stacked-*.svg` | The mark above the name, centred (the splash design) |
| `openwater-logo-horizontal-*.svg` | The mark with the name to its right |
| `png/openwater-icon-*-{512,192,32}.png` | The mark as PNG, transparent background (32: a favicon) |
| `png/openwater-logo-*-1200.png` | The two layouts as PNG, 1200 px wide, transparent |
| `splash-f10r.svg`, `splash-f10r.png` | The F10R's boot splash: the whole 1280 × 800 screen |

Colours:

| | on-dark | on-light |
|---|---|---|
| Ring, north line, name | `#E8F1F5` | `#0B1D2A` |
| Waves | `#4CC3C7` | `#1C8C91` |
| "CHARTPLOTTER" | `#9FB8C6` | `#4A6474` |
| Splash background | `#0B1D2A` | — |

The lettering is turned into outlines, so the SVGs need no font. The font is
[Outfit](https://github.com/google/fonts/tree/main/ofl/outfit) (`font/`, SIL Open Font
Licence 1.1, `font/OFL.txt`), used only to make these files; it doesn't ship in the app.

## Remaking the files

All the files come from `tools/brand/make-brand.py` (the design is in its code). With Python,
`pip install fonttools uharfbuzz`, and `cargo install resvg` for the PNGs:
```
python tools/brand/make-brand.py --resvg <path to resvg>
```
`splash-f10r.png` is the F10R panel PC's boot logo, used by the tools that build that device's
card image, which aren't in this repository.

## Android

The app's icon is drawn from the mark in `app-android/app/src/main/res/drawable` (`ic_launcher_foreground.xml`,
`ic_launcher_monochrome.xml` for themed icons, and `ic_notification.xml`): change those too if the mark changes.
`store/play/` has the Play Store's pictures.

## App icon

`openwater-app-icon.svg` is the mark on a round navy badge, so it reads on light and dark
backgrounds and is transparent outside the circle (Start menu, taskbar, window corner).
`openwater-app-icon-small.svg` is a simpler drawing (no ring, bolder waves) for 32 px and below.
`tools/brand/make-app-icons.py` draws both (with Edge, or resvg) into `app-icon/` (the `.ico` built
into the Windows exe, and PNGs for the window icon) and `msix/Assets/` (the Store package's logos).
