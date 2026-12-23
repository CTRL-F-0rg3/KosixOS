# Vise

Biblioteka i język grafiki dla KosixOS, pisane w xore. Poprzednia wersja (Rust) leży w KosixOS
w `userspace/archiwe/vise`.

Etapy: tekst → `lexer` → `parser` → `bytecode` → `exec` → `draw` → `surface` → workshop-gate → ekran.
Pliki etapów już są. Katalogi poniżej to na razie sama struktura: każdy plik ma opis swojej roli,
a kod dopiero powstanie.

## Etapy

### Katalog główny

| plik | rola |
|---|---|
| `vise.xore` | start i połączenie etapów |
| `lexer.xro` | tekst na tokeny |
| `parser.xro` | tokeny na drzewo i makra |
| `bytecode.xro` | kod pośredni |
| `exec.xro` | wykonanie kodu pośredniego |
| `draw.xro` | operacje rysowania |
| `surface.xro` | powierzchnia do rysowania |

## Struktura

### `scene/`

| plik | rola |
|---|---|
| `node.xro` | drzewo elementów opisanych w języku Vise |
| `layout.xro` | wymiary i położenie elementów |
| `style.xro` | właściwości wyglądu i ich dziedziczenie |
| `damage.xro` | co się zmieniło od ostatniej klatki |

### `paint/`

| plik | rola |
|---|---|
| `color.xro` | kolory i mieszanie |
| `gradient.xro` | gradienty liniowe i promieniste |
| `path.xro` | linie, krzywe, wypełnianie kształtów |
| `corner.xro` | zaokrąglone rogi |
| `shadow.xro` | cienie |
| `blur.xro` | rozmycie i szkło |

### `text/`

| plik | rola |
|---|---|
| `font.xro` | wczytywanie czcionek i zapasowe kroje |
| `shape.xro` | układ znaków w wierszu i łamanie wierszy |
| `glyph_cache.xro` | pamięć gotowych znaków |

### `image/`

| plik | rola |
|---|---|
| `decode.xro` | dekodowanie obrazów |
| `scale.xro` | skalowanie i dopasowanie |
| `svg.xro` | rysowanie SVG |

### `target/`

| plik | rola |
|---|---|
| `gate.xro` | jedyne miejsce, które zna workshop-gate |
| `buffer.xro` | rysowanie do bufora w pamięci, np. okna albo testu |

### `settings/`

| plik | rola |
|---|---|
| `settings.xro` | odczyt vise.json |

## workshop-gate

Warstwa GPU to submoduł `workshop-gate`. W KosixOS używane jest `userspace/workshop-gate`, więc
zagnieżdżona kopia jest potrzebna tylko przy pracy nad samym Vise:

```sh
git submodule update --init
KOSIX=/ścieżka/do/KosixOS just build
```

## Zasada

Vise rysuje tylko do powierzchni. O ekranie wie wyłącznie `target/gate.xro`, a czcionki i limity
pochodzą z `config/vise.json`.
