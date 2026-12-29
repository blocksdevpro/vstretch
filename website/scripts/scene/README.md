# The pictures of the yard

An old stone yard and one opponent, built in Blender for this site. It is not a map, character or asset from any game.

Python 3.13 with `bpy`, `numpy`, `pillow` and `openexr`, plus `ffmpeg` with libaom:

```
cd scripts/scene
python fetch.py assets                                             # about 450 MB, not in git
python retint.py assets/rb/Police_Male_02 assets/operator
python yard.py light wide 3840 420 full-light-wide.exr             # and dark wide
python yard.py light tall 2600 420 full-light-tall.exr             # and dark tall
python yard.py light close 8448 300 full-light-close.exr           # and dark close: the opponent up close
python yard.py light empty 2560 300 full-light-empty.exr           # and dark empty: nobody there, for the 404 page
python wallpaper.py light 1600 160 full-light-wall.exr             # and dark: the desktop's background
python encode.py ../../public/scene                                # encodes the ones it finds
```

`yard.py` prints where the opponent stands and how wide they are. `components/stage/stage.module.css` uses those numbers as `--feet` and `--body`.

## What it is made of

- The opponent: `Police_Male_02` from [Microsoft Rocketbox](https://github.com/microsoft/Microsoft-Rocketbox), Copyright (c) 2020 Microsoft, MIT License. Recoloured, lettering removed and posed here.
- Props, surfaces and sky: [Poly Haven](https://polyhaven.com), CC0.
- The rifle, the buildings and the big crates: modelled in these scripts.

## Microsoft Rocketbox license

MIT License

Copyright (c) 2020 Microsoft

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
