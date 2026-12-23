---
title: Vise, the shader language
subtitle: Shaders in .vise files, the visec compiler, the xore drawing library, interface drawing and editor plugins.
kicker: Manual 7 · Graphics
---

# Overview

**Vise** is a shader language modelled on OpenGL's GLSL, and a library that runs those shaders. A shader is written in a `.vise` file. The `visec` compiler turns it into a xore module, and a program uses that module like any other.

```text
tlo.vise --> visec --> tlo.xro --> xore --> program --> workshop-gate --> screen
```

`uniform` fields and vertex data are ordinary xore structs, so a misspelled name or a wrong type is a compile error rather than a black screen.

| Program | What it does |
|---|---|
| `visec` | compiles `.vise` to `.xro` |
| `vise-background` | example: a full-screen gradient |
| `vise-interface` | example: panels with rounded corners and a shadow |
| `vise-cube` | example: a rotating textured cube |
| `vise-test` | language and drawing tests, needs no screen |

The code is in `userspace/vise` (a submodule); the installed library is in `/usr/lib/xore/vise`.

## What runs the shaders

Today shaders run on the **CPU, on one core**. KosixOS drivers can only copy rectangles and do not run code on the GPU. Programs do not see this: once there is a GPU backend, `.vise` files and xore code will stay the same.

Times from the computer Vise was developed on, 1920x1080 image:

| Drawing | Time |
|---|---|
| full-screen gradient | 24 ms |
| two panels with shadows (360x240 and 260x180) | 11 ms |
| textured cube with depth | 19 ms |

In practice: draw only what changed and present it with `show_area`.

# First program

The shader lives in a `shaders/` directory next to the program. `shaders/tlo.vise`:

```glsl
#version vise 1

uniform vec4 top;
uniform vec4 bottom;

in vec2 position;
in vec2 uv;
varying vec2 v_uv;
out vec4 frag;

void vertex() {
    v_uv = uv;
    vise_position = vec4(position, 0.0, 1.0);
}

void fragment() {
    frag = mix(top, bottom, v_uv.y);
}
```

The program:

```xore
use import vise;
use import vise::context::Context;
use import vise::vector::{vec2, vec4};
use import workshop_gate::gate;
use import workshop_gate::gate::Gate;
use import workshop_gate::settings;
use crate::shaders::tlo;
use crate::shaders::tlo::{Tlo, Vertex};

fn main() -> unit ! str {
    let mut error : str = "";
    let screen : Gate = gate::open(settings::load(error) ?? { fail error; }, error) ?? { fail error; };
    let mut ctx : Context = vise::open(screen);

    let mut shader : Tlo = tlo::shader();
    shader.top = vec4(0.12, 0.12, 0.18, 1.0);
    shader.bottom = vec4(0.55, 0.36, 0.96, 1.0);

    let corners : [Vertex] = [
        Vertex { position: vec2(-1.0, 1.0), uv: vec2(0.0, 0.0) },
        Vertex { position: vec2(1.0, 1.0), uv: vec2(1.0, 0.0) },
        Vertex { position: vec2(1.0, -1.0), uv: vec2(1.0, 1.0) },
        Vertex { position: vec2(-1.0, -1.0), uv: vec2(0.0, 1.0) },
    ];
    shader.draw_indexed(ctx, corners, [0, 1, 2, 0, 2, 3]);
    ctx.show();
    ctx.close();
}
```

## Building

In KosixOS, add the project directory to `xore_projects` in the `justfile`. `just xore` compiles `shaders/*.vise` first, then the program. By hand:

```sh
visec shaders/*.vise
xore build .
```

| Command | Effect |
|---|---|
| `visec file.vise...` | writes `file.xro` next to each file |
| `visec -o result.xro file.vise` | writes to the given path |
| `visec --check file.vise` | only looks for errors |

The file name becomes the module and struct name: `soft_box.vise` is the module `soft_box` with the struct `SoftBox`. Use small letters, digits and `_`. The `.xro` file is overwritten by every compilation, so do not edit it or add it to git.

# Structure of a shader

A file starts with `#version vise 1` and has two functions:

- `void vertex()` runs once per vertex and sets `vise_position`,
- `void fragment()` runs once per pixel and sets the color.

| Declaration | Meaning | Where it works |
|---|---|---|
| `uniform vec4 tint;` | a value from the program, constant during one draw | everywhere |
| `uniform float radius = 8.0;` | the same with a default value | everywhere |
| `in vec2 position;` | vertex data | `vertex()` |
| `varying vec2 v_uv;` | from `vertex()` to `fragment()`, interpolated between vertices | written in `vertex()`, read in `fragment()` |
| `out vec4 frag;` | the pixel color, exactly one per file | `fragment()` |
| `const float PI = 3.14159;` | a constant | everywhere |

| Built-in name | Type | Meaning |
|---|---|---|
| `vise_position` | `vec4` | the result of `vertex()`: the vertex position |
| `vise_resolution` | `vec2` | image size in pixels |
| `vise_frag_coord` | `vec4` | the pixel in `fragment()`: center (`x`, `y`), depth, `1/w` |

`varying`, `in`, `out`, `vise_position` and `vise_frag_coord` work only directly in `vertex()` and `fragment()`. Pass them to your own functions as parameters.

## Coordinates

`vise_position` follows OpenGL: `x` and `y` go from -1 to 1, `y` points **up**, and `w` is for perspective.

Interfaces are easier in pixels. `pixels(point)` turns a pixel, counted from the top left corner with `y` pointing **down**, into a `vise_position`:

```glsl
vise_position = pixels(position);
```

`vise_frag_coord` also counts from the top left corner, unlike `gl_FragCoord`, so it matches `pixels()`.

# Language

## Types

| Vise | xore | Notes |
|---|---|---|
| `float` | `f32` | |
| `int` | `i32` | |
| `bool` | `bool` | |
| `vec2`, `vec3`, `vec4` | `Vec2`, `Vec3`, `Vec4` | from `vise::vector` |
| `mat2`, `mat3`, `mat4` | `Mat2`, `Mat3`, `Mat4` | stored by columns: `m[0]` is the first column |
| `sampler2D` | `Texture` | only in `uniform` and function parameters |
| `struct Light { vec3 color; float power; };` | `struct Light` | the name starts with a capital letter |

`int` converts to `float` by itself. The other way needs `int(x)`.

A variable without a value is zero. So is a `uniform` without a default, which means a camera matrix must be set before anything is visible.

## Components and constructors

```glsl
vec4 color = vec4(1.0);              // four ones
vec4 point = vec4(position, 0.0, 1.0);
vec3 swapped = color.bgr;            // xyzw, rgba or stpq
color.rgb *= 0.5;                    // writes several components
mat3 turn = mat3(model);             // top left corner of a larger matrix
```

## Statements

`if`, `else`, `for`, `while`, `break`, `continue`, `return` and `discard` (the pixel is not drawn) work as in GLSL. `x++` and `++x` are statements and cannot be used inside an expression.

Integer division by zero gives 0, and an index outside a vector picks the last component, so a shader cannot stop the program. An endless loop hangs the program, just as in xore.

## Your own functions

```glsl
float wave(vec2 point, float speed) {
    return sin(point.x * speed) * 0.5 + 0.5;
}
```

The order of functions in the file does not matter. A function cannot call itself, even indirectly.

## Including files

```glsl
#include "common/colors.vise"   // relative to this file
#include <ui>                   // from the Vise library
```

An included file also starts with `#version vise 1`. The same file is included only once. Keep shared parts in a subdirectory such as `shaders/common/`: `just xore` compiles every file directly in `shaders/`.

## Built-in functions

| Group | Functions |
|---|---|
| angles | `sin` `cos` `tan` `asin` `acos` `atan(x)` `atan(y, x)` `radians` `degrees` |
| powers | `pow` `exp` `log` `exp2` `log2` `sqrt` `inversesqrt` |
| numbers | `abs` `sign` `floor` `ceil` `round` `fract` `mod` `min` `max` `clamp` `mix` `step` `smoothstep` |
| vectors | `length` `distance` `dot` `cross` `normalize` `reflect` `refract` |
| matrices | `transpose` `inverse` |
| textures | `texture(s, uv)` `textureSize(s)` |
| interface | `pixels(point)` |

Functions of the first three groups work on numbers and on every component of a vector. A number can stand next to a vector: `max(v, 0.0)`.

## Not in version 1

Arrays, `do`, `switch`, `out` and `inout` parameters, function overloading, `#define`, integer vectors, the `dFdx` derivatives and mipmapped textures.

# Drawing from xore

## The shader module

| Item | Effect |
|---|---|
| `tlo::shader()` | a struct with the `uniform` fields |
| `tlo::Vertex` | the data of one vertex |
| `shader.draw(ctx, vertices)` | every three vertices are a triangle |
| `shader.draw_indexed(ctx, vertices, indices)` | triangles from vertex numbers |
| `shader.quad(ctx, x, y, width, height)` | a rectangle |

`quad` exists only when the vertex data is just `in vec2 position` and optionally `in vec2 uv`. `position` receives the given numbers unchanged, so with `pixels()` they are pixels. `uv` goes from 0 at `(x, y)` to 1 at the opposite corner.

The shader draws, rather than `ctx.draw(shader, ...)`, because xore has no generics yet and one method cannot take different shaders.

## The context

A `Context` is the image and the whole drawing state. The state is set through ordinary fields and lives nowhere else.

| Field | Values |
|---|---|
| `ctx.blend` | `Blend::Off` (default), `Alpha`, `Premultiplied`, `Add` |
| `ctx.depth` | `Depth::Off` (default), `Less`, `ReadOnly` |
| `ctx.cull` | `Cull::Off` (default), `Back` |

| Method | Effect |
|---|---|
| `vise::open(screen)` | a context on a workshop-gate screen |
| `vise::open_buffer(w, h)` | a context in memory, e.g. a window or a picture |
| `ctx.clear(0xFF1E1E2E)` | fills the image, or the `clip` rectangle, with `0xAARRGGBB` and clears the depth |
| `ctx.clip(x, y, w, h)`, `ctx.unclip()` | draw only inside a rectangle |
| `ctx.show()`, `ctx.show_area(x, y, w, h)` | presents the image or a part of it |
| `ctx.pixel(x, y)` | reads a pixel |
| `ctx.width()`, `ctx.height()` | size |
| `ctx.close()` | gives back the screen and the memory |

`Premultiplied` is for colors already multiplied by alpha. `ReadOnly` tests the depth but does not write it: use it for transparent things at the end of a scene.

## Textures

```xore
let mut skin : Texture = texture::from_pixels(2, 2, [0xFFF5A3C7, 0xFF8B5CF6, 0xFF8B5CF6, 0xFFF5A3C7]) ?? { fail "out of memory"; };
skin.filter = Filter::Nearest;
skin.wrap = Wrap::Repeat;
shader.skin = skin;
```

| Field | Values |
|---|---|
| `filter` | `Filter::Linear` (default, smooth), `Nearest` (sharp pixels) |
| `wrap` | `Wrap::Clamp` (default, repeats the edge), `Repeat` (repeats the picture) |

`(0, 0)` is the top left corner of the picture. Set the fields **before** assigning the texture to a shader, because the shader gets a copy of the handle. All copies share the pixels, and `skin.close()` frees them; do not use any copy after that.

`texture::over(ctx.buffer())` makes a texture from another context's image, e.g. a window drawn in memory.

## 3D scenes

`vise::transform` makes matrices: `perspective`, `look_at`, `move_by`, `scale_by`, `turn_x`, `turn_y`, `turn_z`. Combine them with `mul_mat4(a, b)` from `vise::vector`; the right one applies first. Angles are in radians. Full example: `userspace/vise/examples/cube`.

Set `ctx.depth = Depth::Less`. `Cull::Back` skips triangles facing away; the front has its vertices in counterclockwise order.

# Interfaces

`#include <ui>` provides shapes as distances from an edge in pixels, negative inside the shape.

| Function | Result |
|---|---|
| `rounded_box(point, center, half_size, radius)` | distance from a rounded rectangle |
| `circle(point, center, radius)` | distance from a circle |
| `coverage(distance)` | how much of the pixel the shape covers: a smooth edge |
| `border(distance, width)` | how much of the pixel the border alone covers |
| `shadow(distance, softness)` | strength of a soft shadow |
| `over(top, bottom)` | one color laid over another |
| `fade(color, amount)` | the color with its alpha multiplied by `amount` |

```glsl
float edge = rounded_box(v_point, center, half_size, 16.0);
frag = fade(tint, coverage(edge));
```

A panel with a gradient, border and shadow: `userspace/vise/examples/interface`. The rectangle given to `quad` must be larger than the panel by the reach of the shadow, or the shadow is cut off. Remember `ctx.blend = Blend::Alpha`.

Vise does not draw text or image files yet.

# Errors

```text
error[V0400]: expected `vec4`, found `vec3`
  --> shaders/tlo.vise:17:12
   |
17 |     frag = vec3(1.0);
   |            ^^^^^^^^^
```

| Code | Meaning |
|---|---|
| `V0100` | syntax |
| `V0200` | `#include` |
| `V0300` | a name: unknown, taken or reserved |
| `V0400` | a type |
| `V0500` | something used in the wrong stage, or a missing `vertex()`, `fragment()` or `out` |

A `uniform` or `in` field cannot be named like a xore word such as `type` or `match`, because programs could not use it. Names starting with `vise_` and `Vise` belong to the language.

# Editor plugins

```sh
userspace/vise/editors/install.sh              # installs
userspace/vise/editors/install.sh --uninstall  # removes
```

| Editor | What it adds |
|---|---|
| VS Code, VSCodium, Code - OSS | colors, indentation, the `shader`, `fn` and `for` snippets, a vise icon next to files, `visec` errors through `$vise` |
| vim, Neovim, LazyVim | colors, indentation, comments, `:make` with an error list |

After installing in VS Code use "Developer: Reload Window". The file icon shows when the icon theme has none of its own. In a terminal an icon has to be a font character and Nerd Font has no vise, so LazyVim shows two jaws pressing together.

# Working on Vise

| Goal | Where |
|---|---|
| add a built-in function | a row in `builtins.xro`, the typed versions in `lib/vise/builtin.xro`, colors in `editors/` |
| add an interface shape | `lib/vise/include/ui.vise` |
| change what a shader may do | `check.xro`, `check/` |
| change the generated xore code | `generate.xro`, `generate/` |
| add a blending mode | `lib/vise/context.xro` |

`just test` in `userspace/vise` checks the language, the error messages and drawing without a screen. An error test is a file in `tests/errors/` with the expected message in its first line.
