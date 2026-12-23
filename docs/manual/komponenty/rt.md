---
title: rt, podstawa programów w Rust
subtitle: Biblioteka, na której stoją wszystkie demony i sterowniki. Mapa modułów i wzory gotowe do skopiowania.
kicker: Komponent · Biblioteki
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/rt`, licencja MIT |
| Używają | wszystkie programy w `userspace/` |
| Odpowiednik w xore | biblioteka [kosix](biblioteki-xore.md) |
| Pełny opis funkcji | [API rt](api:system/rt/index.html) |

`rt` nie ma zależności. Daje start programu, pamięć (`alloc`), wywołania jądra i wygodne typy na ich wierzchu.

# Moduły

| Moduł | Do czego |
|---|---|
| `sys` | numery i surowe wywołania systemowe |
| `fs` | pliki i schematy: `File`, `read`, `write`, `stat`, `read_dir` |
| `io` | wejście i wyjście, tryb terminala, makra `out!` i `err!` |
| `proc` | uruchamianie, czekanie, kończenie, priorytety |
| `env` | argumenty i zmienne |
| `time` | zegar, usypianie, data |
| `config` | pliki ustawień: osobisty przed systemowym |
| `cred` | użytkownik i grupy procesu |
| `scheme` | własny schemat: `Scheme`, `Server`, `Handles`, `Tree` |
| `ipc` | punkty końcowe i pamięć współdzielona |
| `gpu` | klient [vgpu](vgpu.md) |
| `dev` | wejście, dyski, zasilanie, lista procesów |
| `hw` | PCI, rejestry, DMA, przerwania, USB |
| `i18n` | tłumaczenia interfejsu |

`println!` pisze do logu jądra (`dmesg`), a `out!` na standardowe wyjście. Demony używają pierwszego, programy dla użytkownika drugiego.

# Najmniejszy program

```rust
#![no_std]
#![no_main]

extern crate alloc;

rt::entry!(main);

fn main() {
    rt::out!("Działam jako {}\n", rt::sys::pid());
}
```

# Najmniejszy schemat

`Tree` podaje gotowe teksty jako pliki tylko do odczytu:

```rust
use rt::scheme::{Server, Tree};

fn main() {
    let mut tree = Tree::default();
    tree.set("stan", "gotowy\n");
    let mut server = Server::default();
    server.register("moj").expect("schemat zajęty");
    server.serve(&mut [("moj", &mut tree)]);
}
```

Teraz działa `cat moj:/stan`. Gdy treść ma się zmieniać albo przyjmować zapis, zaimplementuj cechę `Scheme`. Obowiązkowe są `open` i `fstat`, pozostałe operacje domyślnie zwracają błąd. Dobry wzór to `userspace/i2chidd/src/debug.rs`.

Kto pyta, sprawdza `rt::scheme::caller()`:

```rust
let (_pid, cred) = rt::scheme::caller();
if !cred.is_root() {
    return Err(Error::Denied);
}
```

> **Uwaga:** jądro nie pilnuje praw do plików schematu. Jeśli zapis coś zmienia, sprawdź użytkownika w `open`.

# Pętla demona

| Funkcja | Kiedy |
|---|---|
| `serve` | demon tylko odpowiada na żądania |
| `serve_within(…, ms)` | demon ma też własną pracę co pewien czas |
| `serve_once(…, true)` | sprawdź, czy ktoś pyta, i wróć |

Podawaj najdłuższy możliwy czas czekania. Częste budzenie zużywa procesor i baterię, a `power` pokazuje, kto to robi.

# Punkty końcowe i pamięć współdzielona

Schemat wybierz do plików i tekstu, punkt końcowy do krótkich, częstych wiadomości:

```rust
let ep = Endpoint::create("moja-usluga").unwrap();
loop {
    let msg = ep.recv().unwrap();
    rt::ipc::reply(&msg.reply_to(0, &[msg.regs[0] + 1]));
}
```

Większe dane, na przykład obraz, idą przez `Shm`. Jedna strona tworzy obszar i wysyła `id`, druga wywołuje `Shm::map`.

> **Uwaga:** `Shm::map(id, len)` nie sprawdza, czy obszar ma `len` bajtów. Sięgnięcie poza niego kończy program. Tak działa błąd opisany na stronie [vgpu](vgpu.md).

# Programy ze std

Program w `userspace/std` włącza cechę `hosted`. `rt` nie ustawia wtedy alokatora ani obsługi paniki, bo robi to std:

```toml
rt = { path = "../../rt", features = ["hosted"] }
```

# Ograniczenia

- `rt` jest napisane dla x86_64.
- `println!` zapisuje całą linię naraz tylko do 512 bajtów. Dłuższe mogą się przepleść z logiem innego programu.
- Program bez std, który spanikuje, kończy się kodem 101. Treść jest w `dmesg`.
- Stałe w `sys.rs` trzeba zmieniać razem z `kernel/include/syscall_nr.h` i `userspace/xore/lib/kosix/sys.xro`.
