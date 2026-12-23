---
title: Vise, język shaderów
subtitle: Shadery w plikach .vise, kompilator visec, biblioteka do rysowania w xore, rysowanie interfejsu i wtyczki do edytorów.
kicker: Podręcznik 7 · Grafika
---

# Przegląd

**Vise** to język shaderów wzorowany na GLSL z OpenGL i biblioteka, która te shadery uruchamia. Shader pisze się w pliku `.vise`. Kompilator `visec` zamienia go na moduł xore, a program używa tego modułu jak każdego innego.

```text
tlo.vise --> visec --> tlo.xro --> xore --> program --> workshop-gate --> ekran
```

Pola `uniform` i dane wierzchołków są zwykłymi strukturami xore, więc literówka w nazwie albo zły typ to błąd kompilacji, a nie czarny ekran.

| Program | Co robi |
|---|---|
| `visec` | kompiluje `.vise` do `.xro` |
| `vise-background` | przykład: gradient na całym ekranie |
| `vise-interface` | przykład: panele z zaokrąglonymi rogami i cieniem |
| `vise-cube` | przykład: obracający się sześcian z teksturą |
| `vise-test` | testy języka i rysowania, nie potrzebuje ekranu |

Kod leży w `userspace/vise` (submoduł), biblioteka w systemie w `/usr/lib/xore/vise`.

## Co liczy shadery

Shadery wykonuje dziś **procesor, na jednym rdzeniu**. Sterowniki KosixOS potrafią tylko kopiować prostokąty, nie uruchamiają kodu na GPU. Program tego nie widzi: gdy powstanie backend dla GPU, pliki `.vise` i kod w xore zostaną takie same.

Czasy z komputera, na którym powstawał Vise, obraz 1920x1080:

| Rysunek | Czas |
|---|---|
| gradient na całym ekranie | 24 ms |
| dwa panele z cieniem (360x240 i 260x180) | 11 ms |
| sześcian z teksturą i głębią | 19 ms |

Wniosek praktyczny: rysuj tylko to, co się zmieniło, i pokazuj przez `show_area`.

# Pierwszy program

Shader leży w katalogu `shaders/` obok programu. Plik `shaders/tlo.vise`:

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

Program:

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

## Budowanie

W KosixOS wystarczy dopisać katalog projektu do `xore_projects` w `justfile`. `just xore` najpierw kompiluje `shaders/*.vise`, potem program. Ręcznie:

```sh
visec shaders/*.vise
xore build .
```

| Polecenie | Działanie |
|---|---|
| `visec plik.vise...` | zapisuje `plik.xro` obok każdego pliku |
| `visec -o wynik.xro plik.vise` | zapisuje pod podaną ścieżką |
| `visec --check plik.vise` | tylko szuka błędów |

Nazwa pliku zostaje nazwą modułu i struktury: `okno_cien.vise` to moduł `okno_cien` ze strukturą `OknoCien`. Może mieć małe litery, cyfry i `_`. Plik `.xro` jest nadpisywany przy każdej kompilacji, więc nie zmieniaj go i nie dodawaj do gita.

# Budowa shadera

Plik zaczyna się od `#version vise 1` i ma dwie funkcje:

- `void vertex()` działa raz dla każdego wierzchołka i ustawia `vise_position`,
- `void fragment()` działa raz dla każdego piksela i ustawia kolor.

| Zapis | Znaczenie | Gdzie działa |
|---|---|---|
| `uniform vec4 tint;` | wartość z programu, stała dla całego rysowania | wszędzie |
| `uniform float radius = 8.0;` | to samo z wartością domyślną | wszędzie |
| `in vec2 position;` | dane wierzchołka | `vertex()` |
| `varying vec2 v_uv;` | z `vertex()` do `fragment()`, płynnie przechodzi między wierzchołkami | `vertex()` zapisuje, `fragment()` czyta |
| `out vec4 frag;` | kolor piksela, dokładnie jeden w pliku | `fragment()` |
| `const float PI = 3.14159;` | stała | wszędzie |

| Nazwa wbudowana | Typ | Znaczenie |
|---|---|---|
| `vise_position` | `vec4` | wynik `vertex()`: miejsce wierzchołka |
| `vise_resolution` | `vec2` | rozmiar obrazu w pikselach |
| `vise_frag_coord` | `vec4` | piksel w `fragment()`: środek (`x`, `y`), głębia, `1/w` |

`varying`, `in`, `out`, `vise_position` i `vise_frag_coord` działają tylko wprost w `vertex()` i `fragment()`. Własnej funkcji podaj je jako parametr.

## Współrzędne

`vise_position` ma układ z OpenGL: `x` i `y` od -1 do 1, `y` rośnie **w górę**, a `w` służy perspektywie.

Interfejs wygodniej liczyć w pikselach. `pixels(point)` zamienia piksel, liczony od lewego górnego rogu z `y` **w dół**, na `vise_position`:

```glsl
vise_position = pixels(position);
```

`vise_frag_coord` też liczy od lewego górnego rogu, inaczej niż `gl_FragCoord`, dzięki czemu pasuje do `pixels()`.

# Język

## Typy

| Vise | xore | Uwagi |
|---|---|---|
| `float` | `f32` | |
| `int` | `i32` | |
| `bool` | `bool` | |
| `vec2`, `vec3`, `vec4` | `Vec2`, `Vec3`, `Vec4` | z `vise::vector` |
| `mat2`, `mat3`, `mat4` | `Mat2`, `Mat3`, `Mat4` | zapisane kolumnami: `m[0]` to pierwsza kolumna |
| `sampler2D` | `Texture` | tylko w `uniform` i w parametrze funkcji |
| `struct Light { vec3 color; float power; };` | `struct Light` | nazwa z wielkiej litery |

`int` zamienia się w `float` sam. W drugą stronę trzeba napisać `int(x)`.

Zmienna bez wartości ma zero. Tak samo `uniform` bez wartości domyślnej, więc macierz kamery trzeba ustawić, zanim coś będzie widać.

## Składowe i tworzenie wartości

```glsl
vec4 color = vec4(1.0);              // cztery jedynki
vec4 point = vec4(position, 0.0, 1.0);
vec3 swapped = color.bgr;            // xyzw, rgba albo stpq
color.rgb *= 0.5;                    // zapis do kilku składowych
mat3 turn = mat3(model);             // lewy górny róg większej macierzy
```

## Instrukcje

`if`, `else`, `for`, `while`, `break`, `continue`, `return` i `discard` (piksel nie jest rysowany) działają jak w GLSL. `x++` i `++x` są instrukcjami, nie można ich użyć w środku wyrażenia.

Dzielenie liczb całkowitych przez zero daje 0, a indeks poza wektorem wybiera ostatnią składową, więc shader nie zatrzyma programu. Pętla bez końca zatrzyma program tak samo jak w xore.

## Własne funkcje

```glsl
float wave(vec2 point, float speed) {
    return sin(point.x * speed) * 0.5 + 0.5;
}
```

Kolejność funkcji w pliku nie ma znaczenia. Funkcja nie może wywołać samej siebie, nawet pośrednio.

## Dołączanie plików

```glsl
#include "common/kolory.vise"   // względem tego pliku
#include <ui>                   // z biblioteki Vise
```

Dołączany plik też zaczyna się od `#version vise 1`. Ten sam plik dołącza się tylko raz. Wspólne części trzymaj w podkatalogu, np. `shaders/common/`: `just xore` kompiluje każdy plik leżący wprost w `shaders/`.

## Funkcje wbudowane

| Grupa | Funkcje |
|---|---|
| kąty | `sin` `cos` `tan` `asin` `acos` `atan(x)` `atan(y, x)` `radians` `degrees` |
| potęgi | `pow` `exp` `log` `exp2` `log2` `sqrt` `inversesqrt` |
| liczby | `abs` `sign` `floor` `ceil` `round` `fract` `mod` `min` `max` `clamp` `mix` `step` `smoothstep` |
| wektory | `length` `distance` `dot` `cross` `normalize` `reflect` `refract` |
| macierze | `transpose` `inverse` |
| tekstury | `texture(s, uv)` `textureSize(s)` |
| interfejs | `pixels(point)` |

Funkcje z pierwszych trzech grup działają na liczbach i na każdej składowej wektora. Liczbę można podać obok wektora: `max(v, 0.0)`.

## Czego nie ma w wersji 1

Tablic, `do`, `switch`, parametrów `out` i `inout`, przeciążania funkcji, `#define`, wektorów liczb całkowitych, pochodnych `dFdx` i tekstur z mniejszymi kopiami (mipmap).

# Rysowanie z xore

## Moduł shadera

| Element | Działanie |
|---|---|
| `tlo::shader()` | struktura z polami `uniform` |
| `tlo::Vertex` | dane jednego wierzchołka |
| `shader.draw(ctx, vertices)` | każde trzy wierzchołki to trójkąt |
| `shader.draw_indexed(ctx, vertices, indices)` | trójkąty z numerów wierzchołków |
| `shader.quad(ctx, x, y, width, height)` | prostokąt |

`quad` powstaje tylko wtedy, gdy jedyne dane wierzchołka to `in vec2 position` i ewentualnie `in vec2 uv`. `position` dostaje podane liczby wprost, więc z `pixels()` są to piksele. `uv` biegnie od 0 w punkcie `(x, y)` do 1 w przeciwnym rogu.

Rysuje shader, a nie `ctx.draw(shader, ...)`, bo xore nie ma jeszcze generyków i jedna metoda nie przyjmie różnych shaderów.

## Kontekst

`Context` to obraz i cały stan rysowania. Stan ustawia się zwykłymi polami i nie ma go nigdzie indziej.

| Pole | Wartości |
|---|---|
| `ctx.blend` | `Blend::Off` (domyślnie), `Alpha`, `Premultiplied`, `Add` |
| `ctx.depth` | `Depth::Off` (domyślnie), `Less`, `ReadOnly` |
| `ctx.cull` | `Cull::Off` (domyślnie), `Back` |

| Metoda | Działanie |
|---|---|
| `vise::open(screen)` | kontekst na ekranie z workshop-gate |
| `vise::open_buffer(w, h)` | kontekst w pamięci, np. okno albo obrazek |
| `ctx.clear(0xFF1E1E2E)` | wypełnia obraz albo prostokąt z `clip` kolorem `0xAARRGGBB` i czyści głębię |
| `ctx.clip(x, y, w, h)`, `ctx.unclip()` | rysowanie tylko w prostokącie |
| `ctx.show()`, `ctx.show_area(x, y, w, h)` | pokazuje obraz albo jego część |
| `ctx.pixel(x, y)` | odczyt piksela |
| `ctx.width()`, `ctx.height()` | rozmiar |
| `ctx.close()` | oddaje ekran i pamięć |

`Premultiplied` jest dla kolorów już pomnożonych przez alfę. `ReadOnly` sprawdza głębię, ale jej nie zapisuje: rysuj tak przezroczyste rzeczy na końcu sceny.

## Tekstury

```xore
let mut skin : Texture = texture::from_pixels(2, 2, [0xFFF5A3C7, 0xFF8B5CF6, 0xFF8B5CF6, 0xFFF5A3C7]) ?? { fail "brak pamięci"; };
skin.filter = Filter::Nearest;
skin.wrap = Wrap::Repeat;
shader.skin = skin;
```

| Pole | Wartości |
|---|---|
| `filter` | `Filter::Linear` (domyślnie, gładko), `Nearest` (ostre piksele) |
| `wrap` | `Wrap::Clamp` (domyślnie, powtarza brzeg), `Repeat` (powtarza obraz) |

`(0, 0)` to lewy górny róg obrazu. Ustaw pola **przed** przypisaniem do shadera, bo shader dostaje kopię uchwytu. Piksele są wspólne dla wszystkich kopii i oddaje je `skin.close()`; po nim nie używaj żadnej z nich.

`texture::over(ctx.buffer())` daje teksturę z obrazu innego kontekstu, np. okno narysowane w pamięci.

## Sceny 3D

`vise::transform` tworzy macierze: `perspective`, `look_at`, `move_by`, `scale_by`, `turn_x`, `turn_y`, `turn_z`. Łączy je `mul_mat4(a, b)` z `vise::vector`, a najpierw działa prawa. Kąty są w radianach. Cały przykład: `userspace/vise/examples/cube`.

Włącz `ctx.depth = Depth::Less`. `Cull::Back` pomija trójkąty odwrócone tyłem; przód to wierzchołki podane przeciwnie do ruchu wskazówek zegara.

# Interfejs

`#include <ui>` daje kształty liczone jako odległość od krawędzi w pikselach, ujemną w środku kształtu.

| Funkcja | Wynik |
|---|---|
| `rounded_box(point, center, half_size, radius)` | odległość od zaokrąglonego prostokąta |
| `circle(point, center, radius)` | odległość od koła |
| `coverage(distance)` | ile piksela zajmuje kształt: gładka krawędź |
| `border(distance, width)` | ile piksela zajmuje sama ramka |
| `shadow(distance, softness)` | siła miękkiego cienia |
| `over(top, bottom)` | kolor położony na kolorze |
| `fade(color, amount)` | kolor z alfą pomnożoną przez `amount` |

```glsl
float edge = rounded_box(v_point, center, half_size, 16.0);
frag = fade(tint, coverage(edge));
```

Panel z gradientem, ramką i cieniem: `userspace/vise/examples/interface`. Prostokąt podany do `quad` musi być większy od panelu o zasięg cienia, inaczej cień zostanie ucięty. Pamiętaj o `ctx.blend = Blend::Alpha`.

Tekstu i obrazów z plików Vise jeszcze nie rysuje.

# Błędy

```text
error[V0400]: expected `vec4`, found `vec3`
  --> shaders/tlo.vise:17:12
   |
17 |     frag = vec3(1.0);
   |            ^^^^^^^^^
```

| Kod | Znaczenie |
|---|---|
| `V0100` | składnia |
| `V0200` | `#include` |
| `V0300` | nazwa: nieznana, zajęta albo zastrzeżona |
| `V0400` | typ |
| `V0500` | coś użyte nie w tym etapie, brak `vertex()`, `fragment()` albo `out` |

Pole `uniform` ani `in` nie może nazywać się jak słowo xore, np. `type` albo `match`, bo program nie mógłby go użyć. Nazwy od `vise_` i `Vise` należą do języka.

# Wtyczki do edytorów

```sh
userspace/vise/editors/install.sh              # instaluje
userspace/vise/editors/install.sh --uninstall  # usuwa
```

| Edytor | Co daje |
|---|---|
| VS Code, VSCodium, Code - OSS | kolory, wcięcia, szablony `shader`, `fn`, `for`, ikona imadła przy plikach, błędy `visec` przez `$vise` |
| vim, Neovim, LazyVim | kolory, wcięcia, komentarze, `:make` z listą błędów |

Po instalacji w VS Code użyj „Developer: Reload Window”. Ikonę pliku widać, gdy motyw ikon nie ma własnej. W terminalu ikona musi być znakiem czcionki, a Nerd Font nie ma imadła, więc LazyVim pokazuje dwie dociskające się szczęki.

# Rozwijanie Vise

| Chcę | Gdzie |
|---|---|
| dodać funkcję wbudowaną | wiersz w `builtins.xro`, wersje dla typów w `lib/vise/builtin.xro`, kolory w `editors/` |
| dodać kształt interfejsu | `lib/vise/include/ui.vise` |
| zmienić to, co wolno w shaderze | `check.xro`, `check/` |
| zmienić powstający kod xore | `generate.xro`, `generate/` |
| dodać tryb mieszania | `lib/vise/context.xro` |

`just test` w `userspace/vise` sprawdza język, komunikaty błędów i rysowanie bez ekranu. Test błędu to plik w `tests/errors/` z oczekiwanym komunikatem w pierwszej linii.
