---
title: Biblioteki systemowe xore
subtitle: kosix, json i config. Od nich zaczyna się każdy program systemowy w xore.
kicker: Komponent · Biblioteki
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/xore/lib/` |
| Buduje | `just xore` |
| Używają | [autostart](autostart.md), [workshop-gate](../workshop-gate.md) |
| Język | podręcznik w submodule `Xore-L/docs` |

| Biblioteka | Do czego | Potrzebuje libc |
|---|---|---|
| `kosix` | wywołania jądra, punkty końcowe, pamięć współdzielona | nie |
| `json` | odczyt i zapis JSON | tak, przez `std` |
| `config` | gdzie leżą ustawienia, bezpieczny zapis | tak, przez `std` |

# kosix

| Moduł | Najważniejsze |
|---|---|
| `kosix::ipc` | `connect(nazwa, limit_ms)`, `Channel::call(numer, rejestry)` |
| `kosix::shm` | `create(rozmiar)`, `map(id, rozmiar)`, `unmap` |
| `kosix::vt` | `active()`, `GRAPHICS` |
| `kosix::proc` | `pid`, `now_ns`, `sleep_ns`, `system_info` |
| `kosix::mem` | `map`, `unmap`, zapis i odczyt pod adresem |
| `kosix::io` | `Writer` z buforem; w programach bez `std` |
| `kosix::env` | argumenty; tylko w programach `.elf` bez libc |
| `kosix::sys` | numery wywołań, `call0` do `call5` |

Zapytanie usługi o rozmiar ekranu:

```xore
use import kosix::ipc;
use import kosix::ipc::{Channel, Reply};

fn main() -> unit ! str {
    let gpu : Channel = ipc::connect("vgpu", 1000) ?? { fail "brak vgpu"; };
    let mode : Reply = gpu.call(1, [0; 6]) ?? { fail "vgpu nie odpowiada"; };
    print(f"{mode.registers[0]} x {mode.registers[1]}");
    gpu.close();
}
```

> **Uwaga:** `kosix::ipc` umie wywoływać usługi, ale jeszcze nie umie ich **udostępniać**. Diamond i amber-draw będą potrzebować tworzenia punktu końcowego, odbierania i odpowiadania. W `sys.xro` brakuje numerów `EP_CREATE` (15), `IPC_RECV` (18) i `IPC_REPLY` (20). To pierwsza rzecz do dopisania.

# json

```xore
use import json::reader;
use import json::value;
use import json::value::Value;
use import json::writer;

let mut error : str = "";
let root : Value = reader::parse(text, error) ?? { fail error; };
let limit : i64 = value::integer_or(root, "frame_limit", 60);
let changed : Value = value::with(root, "frame_limit", Value::Integer(120));
let output : str = writer::write(changed);
```

| Funkcja | Zwraca |
|---|---|
| `value::get(obiekt, klucz)` | wartość albo `none` |
| `text_or`, `integer_or`, `bool_or` | wartość albo podaną domyślną |
| `items`, `texts`, `members` | listę, listę napisów, pary obiektu |
| `with(obiekt, klucz, wartość)` | kopię obiektu ze zmianą |

- Błąd składni ma numer linii: `3: tu powinna być wartość, a jest …`.
- Funkcje `_or` zwracają wartość domyślną także przy złym typie, bez ostrzeżenia.
- Kolejność pól w obiekcie jest zachowana. Najgłębsze zagnieżdżenie to 64.

# config

| Funkcja | Działanie |
|---|---|
| `paths::active("x.json")` | plik, który obowiązuje: osobisty, a potem systemowy |
| `paths::user`, `paths::system` | `~/.config/kosix/x.json`, `/etc/sys/x.json` |
| `paths::expand("~/a")` | pełna ścieżka |
| `files::write(ścieżka, tekst)` | zapis obok i zamiana, tworzy brakujące katalogi |

Dzięki `files::write` przerwany zapis nie niszczy starego pliku. Zasady szukania są te same co w `rt::config`, więc programy w Rust i xore widzą ten sam plik.

# Własny program

1. Skopiuj `userspace/xore/json-test`: `main.xore` i `xore.toml`.
2. Zmień nazwę w `xore.toml`.
3. Dopisz katalog do `xore_projects` w `justfile`.
4. `just xore` zbuduje program i doda go do obrazu.

# Testy

| Program | Sprawdza |
|---|---|
| `json-test` | odczyt i zapis JSON na podanym pliku |
| `nproc`, `seq` | `kosix` bez libc |
| `test-xore` | podstawy języka w systemie |

# Ograniczenia

- Numery w `kosix::sys` są przepisane ręcznie z jądra. Po zmianie w jądrze popraw też ten plik.
- `kosix::ipc::Channel` obsługuje jedną rozmowę naraz. Nie używaj jednego kanału z dwóch wątków.
- `writer` skleja napisy, więc duże pliki zapisuje wolno. Do ustawień to wystarcza.
