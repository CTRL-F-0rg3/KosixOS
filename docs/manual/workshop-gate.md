---
title: workshop-gate, warstwa GPU
subtitle: Wspólna warstwa nad GPU w xore. Powierzchnia do rysowania, wyświetlanie, ustawienia w JSON, narzędzie gate, testy i dodawanie backendów.
kicker: Podręcznik 6 · Grafika
---

# Przegląd

**workshop-gate** to jedno wejście do ekranu dla programów w xore. Program dostaje powierzchnię (bufor pikseli), rysuje po niej i pokazuje zmieniony fragment. Nie musi wiedzieć, jaka jest karta graficzna ani czy obraz kopiuje GPU, czy procesor.

```text
Vise, Titanus DE, Diamond, aplikacje w xore
                 |
                 |  gate, surface, settings
                 v
           workshop-gate
            |         |
            v         v
  backend vgpu       backend memory
            |         |
            v         v
  serwer vgpu        bufor w pamięci
            |
            +--> gpu-accel (intel-gen7, intel-gen12) albo procesor --> ekran
```

Kod leży w `userspace/workshop-gate`. To submoduł, osobne repozytorium `workshop-gate`.

| Katalog | Zawartość |
|---|---|
| `lib/workshop_gate/` | biblioteka |
| `tool/` | program `gate` |
| `tests/` | program `gate-test` |
| `config/gate.json` | ustawienia domyślne |
| `docs/backend.md` | jak dodać backend |

## Czego gate nie robi

- Nie rysuje kształtów ani tekstu. To rola Vise.
- Nie składa okien i nie rozdziela wejścia. To rola kompozytora.
- Nie wykonuje shaderów ani poleceń 3D. Sterowniki KosixOS przyspieszają dziś tylko kopiowanie prostokątów.

# Pierwszy program

```xore
use import workshop_gate::gate;
use import workshop_gate::gate::Gate;
use import workshop_gate::settings;
use import workshop_gate::settings::Settings;
use import workshop_gate::surface::{Rect, Surface};

fn main() -> unit ! str {
    let mut error : str = "";
    let chosen : Settings = settings::load(error) ?? { fail error; };
    let mut screen : Gate = gate::open(chosen, error) ?? { fail error; };

    let area : Surface = screen.surface();
    let button : Rect = Rect { x: 100, y: 100, width: 200, height: 60 };
    area.fill(area.bounds(), 0xFF1E1E2E);
    screen.present_all();

    area.fill(button, 0xFF8B5CF6);
    screen.present(button);
    screen.close();
}
```

`xore.toml` ma `emit = ["exe"]` i `target = "x86_64-unknown-kosix"`. Katalog programu dopisz do zmiennej `xore_projects` w `justfile`, a `just xore` zbuduje go i skopiuje do `/usr/bin`.

> **Uwaga:** wywołaj `close` przed końcem programu. Serwer `vgpu` nie dowiaduje się o śmierci klienta, więc bez `close` obraz programu zostaje na ekranie, a jego bufor w pamięci serwera.

# API

## gate

| Element | Znaczenie |
|---|---|
| `gate::open(settings, error) -> Gate?` | próbuje backendów z listy i zwraca pierwszy, który działa; w `error` są powody wszystkich niepowodzeń |
| `screen.surface() -> Surface` | powierzchnia do rysowania, ważna do `close` |
| `screen.present(area) -> bool` | pokazuje prostokąt, przycięty do ekranu; `false`, gdy serwer nie przyjął obrazu |
| `screen.present_all() -> bool` | pokazuje całą powierzchnię |
| `screen.info() -> Info` | `backend`, `width`, `height`, `accelerated` |
| `screen.is_open() -> bool` | czy gate jest otwarty |
| `screen.close()` | zwalnia bufor; powtórne wywołanie nic nie robi |

## surface

Piksel ma 32 bity: `0xAARRGGBB`. Ekran pomija kanał alfa.

| Element | Znaczenie |
|---|---|
| `Rect { x, y, width, height }` | prostokąt w pikselach |
| `area.width`, `area.height`, `area.stride` | rozmiar i odległość między wierszami (w pikselach) |
| `area.bounds()`, `area.clip(rect)` | cały obszar, część prostokąta wewnątrz obszaru |
| `area.pixel(x, y)`, `area.set_pixel(x, y, color)` | jeden piksel; poza obszarem odczyt daje 0, a zapis nic nie robi |
| `area.fill(rect, color)` | wypełnia prostokąt |
| `area.row(y)` | adres wiersza do szybkiego rysowania w `unsafe` |

`row` nie sprawdza zakresu. Do adresu, który zwraca, wolno pisać `width` pikseli.

## settings

| Element | Znaczenie |
|---|---|
| `settings::load(error)` | ustawienia z pliku, a gdy go nie ma, domyślne; `none` przy błędnym JSON |
| `settings::parse(text, error)` | ustawienia z tekstu JSON |
| `settings::defaults()` | wartości domyślne |

Pola `Settings` są publiczne, więc program może je zmienić przed `open`.

# Ustawienia

Obowiązuje `~/.config/kosix/gate.json`, a gdy go nie ma, `/etc/sys/gate.json`. Plik osobisty zastępuje systemowy w całości. Brakujące pola mają wartości domyślne.

```json
{
  "backends": ["vgpu"],
  "console": "active",
  "connect_timeout_ms": 2000,
  "vgpu": {
    "display_endpoint": "vgpu",
    "accel_endpoint": "gpu-accel"
  },
  "memory": { "width": 1280, "height": 720 }
}
```

| Pole | Znaczenie |
|---|---|
| `backends` | backendy w kolejności prób: `vgpu`, `memory` |
| `console` | numer konsoli, na której widać obraz; `"active"` to konsola widoczna przy otwarciu |
| `connect_timeout_ms` | jak długo czekać na serwer obrazu |
| `vgpu.display_endpoint` | nazwa punktu końcowego serwera obrazu |
| `vgpu.accel_endpoint` | nazwa punktu końcowego sterownika z akceleracją |
| `memory.width`, `memory.height` | rozmiar bufora backendu `memory` |

# Jak to działa

Backend `vgpu` rozmawia z serwerem `vgpu` wiadomościami IPC:

| Operacja | Numer | Rejestry | Odpowiedź |
|---|---|---|---|
| tryb | 1 | brak | szerokość, wysokość |
| podłączenie | 2 | id bufora, maska konsol | 0 albo błąd |
| wyświetlenie | 3 | x, y, szerokość, wysokość | 0 |
| odłączenie | 4 | brak | 0 albo błąd |

1. `open` pyta o rozmiar ekranu, tworzy bufor w pamięci współdzielonej i podłącza go do serwera.
2. `present` wysyła tylko współrzędne. Piksele są już w pamięci wspólnej, więc nie są kopiowane do wiadomości.
3. Serwer kopiuje prostokąt na ekran. Gdy sterownik udostępnia `gpu-accel`, robi to GPU. Serwer porównuje wybrane piksele i przy błędach wraca do procesora.
4. `close` wysyła odłączenie. Serwer zapomina bufor i pokazuje znowu to, co na tej konsoli mają pozostali klienci, na przykład terminal.

Obraz widać tylko wtedy, gdy aktywna jest konsola z maski klienta. `present` na niewidocznej konsoli nie jest błędem.

Biblioteki, z których korzysta gate, leżą w `userspace/xore/lib`: `kosix::ipc`, `kosix::shm` i `kosix::vt` (wywołania systemowe), `json` (czytanie JSON) i `config` (ścieżki ustawień).

# Narzędzie gate

```sh
gate info         # backend, rozmiar ekranu, akceleracja
gate test 5000    # pasy kolorów i pasek postępu przez 5 sekund, potem pomiar
```

„Klatki na sekundę” to liczba wyświetleń samego paska (1/12 ekranu), a nie całego ekranu. Porównuj ten wynik tylko z innymi wynikami `gate test`.

# Nowy backend

1. Utwórz `lib/workshop_gate/backend/<nazwa>.xro` ze strukturą `Session` (pole `surface`) i funkcjami `open`, `present`, `close`.
2. W `gate.xro` dodaj wariant do `enum Backend` i nazwę w `open_backend`. Kompilator wskaże `match`, w których brakuje nowego wariantu.
3. Własne ustawienia dodaj w `settings.xro` i `config/gate.json`.
4. Wpisz nazwę do `backends`. Programy nie wymagają zmian.

xore nie ma jeszcze traitów, dlatego backend wybiera `enum` i `match`.

# Ograniczenia

- Jeden proces ma jedno połączenie z `vgpu`. Drugie `open` w tym samym procesie zastąpi bufor pierwszego.
- Rozmiar ekranu jest czytany przy otwarciu. Zmiana trybu w trakcie pracy nie jest obsługiwana.
- `present` nie czeka na synchronizację pionową, więc szybka animacja może się rwać.
- Gdy na jednej konsoli rysuje kilku klientów, widać tego, który wyświetlał ostatni. Składanie okien to zadanie kompozytora.

# Testy

`gate-test` sprawdza ustawienia, wybór backendu, przycinanie, piksele i zamykanie. Używa backendu `memory`, więc działa też na komputerze, na którym budujesz:

```sh
export XORE_LIB=$PWD/Xore-L/lib
export XORE_PATH=$PWD/userspace/workshop-gate/lib:$PWD/userspace/xore/lib
Xore-L/selfhost/build/xore run userspace/workshop-gate/tests/main.xore
```

W QEMU (1280×800, bez akceleracji) sprawdzone są `gate-test`, `gate info`, `gate test` i powrót terminala po zamknięciu. Droga przez akcelerację Intela na prawdziwym sprzęcie nie była jeszcze sprawdzana.
