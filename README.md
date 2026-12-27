# wzoom

A configurable screen zoomer for Wayland.

Supports smooth panning/zooming, includes a color picker and flashlight effect.

Heavily inspired by [boomer](https://github.com/tsoding/boomer), [woomer](https://github.com/coffeeispower/woomer) and [coomer](https://github.com/yuzujr/coomer).

## Install

Requires Rust, `wl-copy` for copying colors, Wayland, EGL, Fontconfig and xkbcommon.

Only works on compositors that support layer-shell and virtual pointers, such as Sway.

```sh
cargo install --path .
```

## Usage

wzoom opens a PNG, PPM, JPEG, WebP or GIF (1st frame only) image from stdin or a file:

```sh
# A screenshot from `grim`
grim -t ppm - | wzoom

# Any other image
wzoom image.png

# In a window instead of a fullscreen overlay
wzoom image.png window.mode=window
```

Example keybinding for Sway:

```
bindsym $mod+z exec grim -t ppm - | wzoom
```

## Controls

| Input | Action |
|---|---|
| Scroll | Zoom at the mouse |
| Drag | Move the image |
| `r` | Reset the zoom and position |
| `f` | Turn the flashlight on or off |
| `Ctrl` + scroll | Resize the flashlight |
| `p` | Turn the color picker on or off |
| Click | Copy the color, with the picker on |
| `q`, `Escape` | Quit |

## Configuration

Copy [`config.example.toml`](config.example.toml) to `~/.config/wzoom/config.toml`. It lists all settings with their defaults. Every setting is optional.

Settings passed as `section.setting=value` override the config file:

```sh
grim -t ppm - | wzoom zoom.max=20 flashlight.radius=200
```

`wzoom --help` lists all settings.

## Why another zoomer application?


I took the things I liked from [boomer](https://github.com/tsoding/boomer), [woomer](https://github.com/coffeeispower/woomer) and [coomer](https://github.com/yuzujr/coomer), and put it into one tool :P

Those being: tool configurable from config file/cli options, smooth animations, color picker, flashlight, being able to pipe any image into the tool and usable on Wayland.

## AI Notice

This tool was made with heavy assistance from Claude Opus 5.6.
