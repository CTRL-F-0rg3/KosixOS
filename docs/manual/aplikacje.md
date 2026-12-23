---
title: Podręcznik developera aplikacji
subtitle: Programy konsolowe i okienkowe na KosixOS w Rust, C i C++: biblioteki systemu, okna, grafika, dźwięk, pliki i pakowanie.
kicker: Podręcznik 1 · Aplikacje
---

# Wprowadzenie

> **Uwaga:** loom, Aurora, stare Vise w Rust, `sys-*`, egui, `libkosix`, `libsys` i aplikacje okienkowe są od wersji 0.4.2 w archiwum (`userspace/archiwe`). Nie ma ich w obrazie systemu, a rozdziały o nich opisują kod archiwalny. Nowy interfejs powstaje w xore: [workshop-gate](workshop-gate.md), Vise, Titanus DE i Diamond.

KosixOS to system z mikrojądrem: jądro daje procesy, pamięć, IPC i kilka szybkich sterowników, a resztę (system plików, sieć, okna, dźwięk) obsługują demony w przestrzeni użytkownika. Aplikacja rozmawia z nimi na dwa sposoby:

- przez **schematy**, czyli ścieżki w stylu `sys:/hostname` albo `audio:volume`, otwierane jak zwykłe pliki,
- przez **protokół wire** kompozytora `loom`, gdy potrzebuje okna.

Biblioteki systemu ukrywają oba mechanizmy. Ten podręcznik pokazuje, z których korzystać i jak zbudować z nich program.

## Którą drogę wybrać

| Droga | Język i biblioteki | Kiedy |
|---|---|---|
| Rust **std** | `std` + `egui`/`eframe`, opcjonalnie `rt`, `vise`, `sys-*` | Nowe aplikacje i biblioteki wyższego poziomu. Domyślny wybór. |
| Rust **no_std** | `rt`, `sys-app`, `sys-widgets`, `vise`, `wire` | Aplikacje systemowe uruchamiane bardzo wcześnie, małe narzędzia, kod współdzielony z demonami. |
| **C** | musl + `libkosix` (`kosix/ui.h`, `kosix/draw.h`) | Proste programy okienkowe, gry, porty istniejącego kodu C. Kompiluje się też w samym systemie (`cc`). |
| **C++** | `libsys` (`sys/ui.hpp`) lub `kosix/ui.hpp` | Programy z antyaliasingiem, motywem i widżetami systemu. |
| **xore** | `core`, `std`, `kosix` (submoduł `Xore-L`) | Małe narzędzia systemowe bez biblioteki C (same wywołania systemowe) i programy z `std`. Patrz [Programy w xore](#programy-w-xore). |
| Inne | Java (OpenJDK 27 zbudowany ze źródeł dla KosixOS), Lua, programy przez SDL3 | Patrz [Podręcznik portowania](porty.md). |

> **Wskazówka:** nowe programy w Rust pisz na **std** (workspace `userspace/std`, własny target `x86_64-unknown-kosix` z `target_os = "kosix"`). `no_std` zostaw dla demonów, sterowników i modułów rozruchowych.

## Gdzie co leży

| Ścieżka w repozytorium | Zawartość |
|---|---|
| `userspace/rt` | runtime Rust: wywołania systemowe, pliki, procesy, IPC, schematy |
| `userspace/archiwe/wire`, `userspace/archiwe/loom` | protokół okien i kompozytor |
| `userspace/archiwe/vise` | grafika 2D i makro `vise!` |
| `userspace/archiwe/sys/*` | biblioteki pulpitu: motyw, widżety, szkielet aplikacji, tapety, powłoka |
| `userspace/archiwe/apps/*` | aplikacje systemu (no_std): Ustawienia, Pliki, Muzyka, Obrazy… |
| `userspace/std/*` | workspace z Rust std: `egui`, `eframe`, `hello`, `egui-demo`, `cube-app-meneger` |
| `userspace/xore/*` | programy w xore (`nproc`, `seq`, `test-xore`) i biblioteka `kosix` (`userspace/xore/lib/kosix`) |
| `Xore-L/` | submoduł git: kompilator `xore` i biblioteki `core`/`std` |
| `userspace/archiwe/c/libkosix` | biblioteka C `libkosix` |
| `userspace/archiwe/sys/cpp` | biblioteka C++ `libsys` |
| `rootfs/` | pliki kopiowane do obrazu (konfiguracja, `.app`, strony man) |

W gotowym systemie źródła bibliotek Rust są w `/usr/src/kosix`, nagłówki C w `/usr/include/kosix` i `/usr/include/sys`, a biblioteki statyczne w `/usr/lib`.

# Środowisko pracy

## Budowanie na komputerze

Wszystko buduje `just` z katalogu głównego repozytorium:

```sh
just user        # demony, sterowniki i aplikacje no_std (userspace/)
just std         # workspace std (userspace/std), wymaga toolchainu z portów i toolchainu Rust „kosix”
just xore        # programy w xore (userspace/xore) i biblioteki xore do /usr/lib/xore
just img         # obraz dysku build/kosixos.img
just run         # obraz + QEMU
just iso         # obraz live na pendrive: build/kosixos-live.iso
just docs        # ta dokumentacja i dokumentacja API
```

Pierwsze `just std` buduje musl i cross-toolchain (`just ports-toolchain`), więc trwa dłużej. Toolchain ląduje w `build/toolchain/bin` (`x86_64-kosix-gcc`, `x86_64-kosix-g++`, `x86_64-kosix-dynamic-gcc`).

> **Uwaga:** `just img` nie przebudowuje binarek. Po zmianie kodu uruchom najpierw `just user` lub `just std` (albo od razu `just run`, które zależy od wszystkiego).

## Budowanie w samym KosixOS

System zawiera kompilatory C `cc` (tcc) i `clang`/`clang++` (port `llvm`), kompilator `xore` (port `xore`), `rustc` i `cargo` (port oficjalnych binarek musl) oraz `python3` (RustPython). Program okienkowy w C skompilujesz bez komputera-hosta:

```sh
cc witaj.c -lkosix -o witaj
./witaj
```

Projekt Rust z `eframe` buduje się zwykłym `cargo build --release`; pierwsze budowanie potrzebuje sieci, bo `vise` pobiera `ab_glyph` i `libm` z crates.io.

## Testowanie w QEMU

`just run` uruchamia QEMU z konsolą szeregową na standardowym wyjściu, więc wszystko, co program wypisze przez `rt::println!` (albo `eprintln!` w std), widać w terminalu hosta. Sprawdzaj aplikacje okienkowe także w rozdzielczości innej niż domyślne 1280×800 (`resolution:` w `limine.conf`).

# Pierwszy program

## Rust std

Programy z workspace'u `userspace/std` budują się na własnym targecie KosixOS, `x86_64-unknown-kosix`. Kompilator widzi `target_os = "kosix"`, `target_family = "unix"` i `target_env = "musl"` (to biblioteka C systemu). To nie jest Linux: `std` dla KosixOS korzysta wyłącznie z funkcji biblioteki C (POSIX), nigdy z numerów wywołań systemowych Linuksa. Działają `std::fs`, `std::process`, `std::env`, `std::time`, `std::net` i wątki.

Toolchain dostarcza port `rust-kosix` (rozdział „Rust” w [Podręczniku portowania](porty.md#rust)): rustup ma po nim toolchain `kosix`, a `userspace/std/rust-toolchain.toml` wybiera go sam. `just std` buduje go przy pierwszym uruchomieniu i po każdej zmianie portu.

```rust
use std::fs;
use std::process::Command;

fn main() -> std::io::Result<()> {
    println!("host: {}", fs::read_to_string("sys:/hostname")?.trim());
    for entry in fs::read_dir("/usr/bin")? {
        println!("  {}", entry?.file_name().to_string_lossy());
    }
    let status = Command::new("hello").arg("z-rusta").status()?;
    println!("hello zakończył się: {status}");
    Ok(())
}
```

Crate'y z crates.io, które działają na Linuksie, kompilują się bez zmian, jeśli nie sprawdzają `target_os = "linux"`. Crate, który wybiera kod według systemu, trzeba nauczyć `target_os = "kosix"` (zwykle tak samo jak innego systemu unix bez specjalnych wywołań). `libc` jest już przygotowane: workspace podmienia je w `[patch.crates-io]` na wersję z `build/rust-kosix/crates/libc`.

Aby dodać program do obrazu:

1. utwórz `userspace/std/<nazwa>` z `Cargo.toml` (pole `license` jest wymagane, patrz [Licencje](#licencje)),
2. dopisz `<nazwa>` do `members` w `userspace/std/Cargo.toml`,
3. dopisz nazwę binarki do pętli kopiującej w przepisie `std` w `justfile`.

Gdy program std korzysta z `rt` (np. `rt::config` albo `rt::i18n`), włącz cechę `hosted`, inaczej alokator i `panic_handler` z `rt` gryzą się z std, i przekaż zmienne środowiska do `rt`:

```toml
[dependencies]
rt = { path = "../../rt", features = ["hosted"] }
```

```rust
fn main() {
    for (key, value) in std::env::vars() {
        rt::env::set_var(&key, &value);
    }
    let theme = rt::config::read("theme.conf");
}
```

## Rust no_std

Programy w `userspace/` (target `x86_64-unknown-none`) nie mają std. Punkt wejścia daje makro `rt::entry!`, alokator i obsługę paniki dostarcza `rt`, a kolekcje pochodzą z `alloc`.

```rust
#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;

rt::entry!(main);

fn main() {
    let host = rt::fs::read_to_string("sys:/hostname").unwrap_or_else(|_| String::from("?"));
    rt::println!("Witaj z {}! argumenty: {:?}", host.trim(), rt::env::args());
}
```

`Cargo.toml`:

```toml
[package]
name = "witaj"
version = "0.1.0"
edition = "2024"
license = "MIT"

[dependencies]
rt = { path = "../../rt" }
```

Katalog dodaj do `members` (i zwykle `default-members`) w `userspace/Cargo.toml`. Aplikacje z `userspace/archiwe/apps/*` `just user` kopiuje do `/usr/bin` automatycznie, pod nazwą z pola `name`.

## C

```c
#include <stdio.h>
#include <kosix/sys.h>

int main(void)
{
        printf("pid %ld, czas %llu ms\n", kx_pid(), (unsigned long long)kx_time_ms());
        return 0;
}
```

```sh
x86_64-kosix-gcc witaj.c -lkosix -o witaj   # na komputerze
cc witaj.c -lkosix -o witaj                 # w KosixOS
```

Lista procesów i stan systemu bez parsowania tekstu z `sys:/proc`:

```c
struct kx_proc_info p;
for (long cursor = 0; (cursor = kx_proc_info(cursor, &p)) > 0;)
        printf("%llu %s, CPU %llu ms\n", (unsigned long long)p.pid, p.name, (unsigned long long)(p.cpu_ns / 1000000));
struct kx_sysinfo s;
kx_sysinfo(&s);   /* mem_total, mem_free, uptime_ns, procs, cpus, version */
```

`kx_proc_info` zwraca następny kursor albo 0 na końcu listy. `cpu_ns` to czas CPU wszystkich wątków procesu, `started_ns` czas startu od uruchomienia systemu, `state` to `KX_PROC_READY`, `RUNNING`, `WAITING` albo `ZOMBIE`.

Biblioteka C to musl z warstwą KosixOS: działają pliki, `fork`/`exec`, `posix_spawn`, wątki (`pthread`), potoki, gniazda TCP/UDP i Unix (`socketpair`), `dlopen`. Szczegóły i ograniczenia opisuje [Podręcznik portowania](porty.md).

# Biblioteka rt

`rt` to warstwa pod wszystkim: każdy program Rust w systemie, także std, prędzej czy później woła jej funkcje. Pełne API: [rt](api:system/rt/index.html).

| Moduł | Do czego |
|---|---|
| `rt::fs` | pliki i katalogi: `File`, `read`, `write`, `read_dir`, `stat`, `rename`, `copy`, `chmod` |
| `rt::io` | deskryptory, `STDIN`/`STDOUT`, termios, rozmiar terminala |
| `rt::proc` | `spawn`, `wait`, `kill`, priorytety (`sched_set`, `nice`) |
| `rt::env` | argumenty i zmienne środowiska |
| `rt::time` | zegar monotoniczny, `sleep_ms`, czas UNIX, `DateTime` |
| `rt::config` | pliki konfiguracji: osobiste (`~/.config/kosix`) przed systemowymi (`/etc/sys`) |
| `rt::i18n` | język systemu, tłumaczenia `tr`/`trf`, nazwy dni i miesięcy |
| `rt::cred` | użytkownik i grupy bieżącego procesu |
| `rt::ipc` | punkty końcowe IPC i pamięć współdzielona |
| `rt::scheme` | pisanie własnych usług (schematów), patrz [Podręcznik sterowników](sterowniki.md) |
| `rt::dev`, `rt::hw` | dostęp do sprzętu, tylko dla sterowników |
| `rt::sys` | surowe wywołania systemowe |

## Pliki i schematy

Ścieżka może zaczynać się nazwą schematu: `nazwa:ścieżka`. Bez prefiksu chodzi o `file:`, czyli główny system plików. `rt::fs::schemes()` zwraca listę zarejestrowanych schematów.

```rust
use rt::fs::{self, File, O_CREATE, O_WRITE, O_APPEND};

let text = fs::read_to_string("/etc/sys/theme.conf")?;
fs::write("/tmp/notatka.txt", b"pierwsza linia\n")?;

let mut log = File::open("/tmp/log.txt", O_WRITE | O_CREATE | O_APPEND)?;
log.write_all(b"kolejny wpis\n")?;

for entry in fs::read_dir("/home/kosix")? {
    rt::println!("{}", entry.name);
}
```

Błędy to `rt::fs::Error` (`NotFound`, `Denied`, `Exists`…); `message()` daje opis po polsku. Uprawnienia sprawdza demon `fsd` według właściciela i trybu pliku (rwx, sticky, setgid).

### Schematy przydatne aplikacjom

| Schemat | Demon | Co daje |
|---|---|---|
| `file:` | `fsd` | system plików KosixFS (domyślny) |
| `boot:` | `fsd` | partycja rozruchowa FAT, tylko do odczytu |
| `sys:` | `sysd` | `version`, `uptime`, `memory`, `proc`, `devices`, `usb`, `schemes`, `power`, `hostname`, `null`, `zero`, `random` |
| `net:` | `netd` | gniazda `net:tcp`, `net:udp`, `net:/interfaces` |
| `audio:` | `soundd` | `pcm` (odtwarzanie), `volume`, `mute`, `status` |
| `bt:` | `btd` | `status`, `devices`, `ctl` |
| `i2c:` | `i2chidd` | stan gładzika i urządzeń HID over I²C |
| `display:` | `displayd` | wyjścia obrazu i tryby |
| `serial:` | `seriald` | porty szeregowe `ttyS1`… |
| `pipe:` | `piped` | potoki i gniazda Unix (używa ich musl) |
| `auth:` | `authd` | logowanie i zarządzanie kontami |

Większość plików usług to zwykły tekst, który można obejrzeć poleceniem `cat` w powłoce.

## Procesy

```rust
let image = rt::fs::read("/usr/bin/obrazy")?;
let pid = rt::proc::spawn(&image, &["obrazy", "/home/kosix/foto.png"], &[], None)?;
if let Ok(Some(exit)) = rt::proc::wait(Some(pid), false) {
    rt::println!("kod wyjścia {}", exit.code);
}
```

`spawn` przyjmuje obraz ELF w pamięci; dla programów dynamicznych `rt::proc::interpreter` mówi, którego loadera użyć. W std po prostu użyj `std::process::Command`.

## Konfiguracja

Ustawienia użytkownika leżą w `~/.config/kosix/<nazwa>` i mają pierwszeństwo nad systemowymi w `/etc/sys/<nazwa>`. Aplikacja zapisuje tylko plik osobisty, więc nie potrzebuje uprawnień administratora.

```rust
let text = rt::config::read("muzyka.conf").unwrap_or_default();
rt::config::write_user("muzyka.conf", b"glosnosc = 70\n")?;
if let Some((path, mtime)) = rt::config::active("theme.conf") {
    // porównuj mtime, aby wykryć zmianę ustawień
}
```

Format `klucz = wartość` czyta `sys_theme::pairs`. Aplikacje systemowe sprawdzają mtime co około 2 sekundy i odświeżają wygląd bez restartu.

## Tłumaczenia

`rt::i18n` wybiera język z `LANG` albo `/etc/sys/locale.conf` (polski, angielski, japoński). Teksty w kodzie pisze się po polsku, a `tr` podmienia je według katalogu `rootfs/usr/share/locale/<kod>.txt`:

```rust
use rt::i18n::{tr, trf};

ui.label(r, tr("Zapisano"));
ui.label(r, &trf("Skopiowano {} plików", &[&n.to_string()]));
```

Katalog to bloki z dwiema liniami: tekst polski i tłumaczenie, rozdzielone pustą linią. Dla języka japońskiego `vise` sam dociąga czcionkę CJK.

## Użytkownicy

`rt::cred::current()` zwraca `uid`, `gid` i grupy procesu, `rt::cred::is_root()` sprawdza administratora. Grupa `wheel` (10) to administratorzy. Programy nie mają setuid: o podniesienie uprawnień prosi się demona `authd` (tak działa `sudo`).

# Aplikacje okienkowe w Rust (sys-app)

`sys-app` to szkielet aplikacji systemu: otwiera okno, wczytuje czcionki i motyw, obsługuje wejście, dekoracje i przezroczystość, a ty dostarczasz tylko `draw`. Używają go Ustawienia, Pliki, Muzyka i Obrazy. API: sys_app.

## Minimalna aplikacja

```rust
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use sys_app::sys_widgets::{Column, Ui};
use sys_app::vise::Rect;
use sys_app::{App, Control, Frame};

rt::entry!(main);

struct Licznik {
    klik: u32,
}

impl App for Licznik {
    fn title(&self) -> String {
        String::from("Licznik")
    }

    fn draw(&mut self, ui: &mut Ui, area: Rect, _frame: &Frame) -> Control {
        let mut col = Column::new(area.inset(20), 8);
        ui.heading(col.next(32), "Witaj, KosixOS!");
        if ui.button(col.next(36).with_w(160), "Kliknij") {
            self.klik += 1;
        }
        ui.label(col.next(22), &alloc::format!("Kliknięcia: {}", self.klik));
        Control::Continue
    }
}

fn main() {
    sys_app::run(&mut Licznik { klik: 0 }, 480, 320);
}
```

`Cargo.toml` potrzebuje `rt` i `sys-app`; `sys-app` reeksportuje `vise`, `wire`, `sys_theme` i `sys_widgets`, więc nie trzeba ich dodawać osobno.

## Cykl życia

| Metoda `App` | Kiedy |
|---|---|
| `title()` | tytuł okna i nazwa w doku |
| `draw(ui, area, frame)` | każda klatka; `area` to obszar treści, `frame` daje wciśnięte klawisze, czas i rozmiary |
| `tick(now_ms)` | praca w tle między klatkami; `Control::Redraw` prosi o nową klatkę |
| `idle_ms()` | najdłuższy sen bez zdarzeń (domyślnie 1000 ms) |
| `raw_pixels(canvas, area)` | rysowanie bezpośrednio po pikselach (wideo, podgląd obrazu) |
| `style()` | dekoracja i przezroczystość, o które prosi okno |

`draw` i `tick` zwracają `Control`: `Continue`, `Redraw`, `Quit` albo `Window(WindowRequest)` (`Move`, `Minimize`, `Maximize`, `Close`) dla aplikacji z własnym paskiem tytułu.

## Widżety

`Ui` z `sys_widgets` działa w trybie natychmiastowym: każda klatka rysuje cały interfejs, a funkcja widżetu od razu zwraca, czy użytkownik coś zmienił.

| Widżet | Wywołanie |
|---|---|
| tekst | `label`, `dim`, `heading`, `text(rect, s, size, weight, color, align)` |
| przyciski | `button`, `primary`, `icon_button(id, rect, Icon::Settings)` |
| przełączniki | `switch(rect, etykieta, &mut bool)`, `checkbox`, `toggle` |
| wartości | `slider(id, rect, &mut i32, min, max)`, `progress(rect, v, max)` |
| pola tekstowe | `text_field(id, rect, &mut String, placeholder)`, `secret_field` |
| listy | `list(id, rect, &items, &mut selected, &mut scroll)` |
| tło | `panel(rect)`, `glass(rect, radius)`, `separator(rect)` |
| podpowiedzi | `tooltip(anchor, s, above)`, `bubble`, `badge` |

Układ ustala się prostokątami: `Column::new(area, gap).next(h)`, `Row::new(area, gap).next(w)`, `layout::split_columns(area, n, gap)`, a także `Rect::inset`, `split_top`, `split_left`, `with_w`. Ikony systemowe to `sys_widgets::Icon` (te same w Rust, C++ i KosixOS Studio).

## Wygląd okna

```rust
use sys_app::wire::{Decoration, WindowStyle};

fn style(&self) -> WindowStyle {
    WindowStyle { decoration: Decoration::Client, ..WindowStyle::default() }
}

fn draw(&mut self, ui: &mut Ui, area: Rect, frame: &Frame) -> Control {
    let (bar, body) = area.split_top(sys_app::TITLE_BAR_H);
    if let Some(request) = sys_app::title_bar(ui, bar, "Moja aplikacja") {
        return Control::Window(request);
    }
    // treść w body
    Control::Continue
}
```

Kompozytor `loom` tylko rysuje okna. O dekoracji (`System`, `Client`, `None`) i krycie decyduje środowisko według `windows.conf` (patrz `man okna`); `style()` jest prośbą, którą reguły użytkownika mogą nadpisać.

## Ikona w menu i doku

Plik `/usr/share/apps/<id>.app` (w repozytorium `rootfs/usr/share/apps/`) rejestruje aplikację w launcherze:

```text
name = Obrazy
exec = /usr/bin/obrazy
icon = image
image = /usr/share/icons/apps/obrazy.svg
color = #f59e0b
pinned = false
```

`icon` to nazwa ikony systemowej (zapasowa), `image` własny obraz SVG, PNG, JPEG albo QOI, `pinned` przypina do doku, `name` przechodzi przez `tr`. Okno może też samo ustawić ikonę przez `wire::Conn::set_icon`.

# Grafika: vise

`vise` to biblioteka rysowania używana przez kompozytor, pulpit i aplikacje: płótno ARGB z zaokrąglonymi prostokątami, gradientami, szkłem (rozmycie tła), cieniami, tekstem, ścieżkami wektorowymi, SVG i obrazami. Działa bez FPU w jądrze i bez systemu okien. API: vise.

## Płótno

```rust
use vise::{Canvas, Color, Rect, Weight};

let mut canvas = Canvas::new(&mut pixels, width, height);
canvas.fill_rounded(Rect::new(20, 20, 200, 120), 16, Color::rgb(0x1e, 0x1b, 0x2e));
canvas.shadow(Rect::new(20, 20, 200, 120), 16, 24, Color::BLACK.with_alpha(110), 0, 8);
canvas.text(36, 60, "Witaj", 18, Weight::Bold, Color::WHITE);
canvas.clipped(Rect::new(0, 0, 100, 100), |c| c.fill_circle(50, 50, 80, Color::rgb(0x8b, 0x5c, 0xf6)));
```

Najważniejsze metody `Canvas`: `fill_rect`, `fill_rounded`, `stroke_rounded`, `fill_circle`, `line`, `shadow`, `fill_path`, `blit`, `draw_image`, `text`, `text_aligned`, a do zakresów `clipped` (przycięcie) i `faded` (wspólna przezroczystość). `vise::svg::render(tekst, rozmiar)` zamienia SVG na `Image`.

## Makro vise!

Opis wyglądu w stylu CSS, sprawdzany w czasie kompilacji:

```rust
use vise::{vise, Canvas, Color, Rect};

fn karta(c: &mut Canvas, r: Rect, tytul: &str, aktywna: bool) {
    vise! { c =>
        shadow(r) { radius: 16px; blur: 24; color: Color::BLACK.with_alpha(110); offset: 0, 8; }
        glass(r) { radius: 16px; tint: "#1b1035"; border: 1, #ffffff30; }
        if aktywna {
            rect(r.inset(6)) { radius: 12px; gradient: #8b5cf6, #3b82f6; opacity: 60%; }
        }
        text(tytul) { inside: r; align: center; size: 15; weight: bold; color: #ffffff; }
    }
}
```

Węzły: `shadow`, `rect`, `glass`, `circle`, `line`, `text`, `image`, `mask`, a zakresy `clip(r) { … }` i `layer() { opacity: …; … }`. W środku działają `if`, `for`, `let` i zwykłe bloki Rusta. Kolory zapisuje się jako `#rgb`, `#rrggbb`, `#rrggbbaa` lub napis. Pełny opis: `man vise`.

# egui i eframe (Rust std)

`egui` na KosixOS to przebudowa egui 0.29 na `vise`, z motywem systemu. Kod pisany pod egui w większości kompiluje się bez zmian. API: egui, eframe.

```toml
[dependencies]
eframe = { path = "../eframe" }      # w repozytorium (userspace/std/<nazwa>)
# eframe = { path = "/usr/src/kosix/eframe" }   # w samym KosixOS
```

```rust
use eframe::egui;

struct Licznik {
    n: u32,
}

impl eframe::App for Licznik {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            if ui.button("Dodaj").clicked() {
                self.n += 1;
            }
            ui.label(format!("{}", self.n));
        });
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::ViewportBuilder::default().with_inner_size([400.0, 300.0]).with_title("Licznik"),
        ..Default::default()
    };
    eframe::run_native("licznik", options, Box::new(|_cc| Ok(Box::new(Licznik { n: 0 }))))
}
```

## Różnice względem egui

| Obszar | Na KosixOS |
|---|---|
| rysowanie | kształty rysuje `vise`, bez teselacji i GPU; `pixels_per_point` = 1 |
| motyw | `Visuals::kosix(&Theme)`; eframe śledzi zmiany motywu na żywo |
| czcionki | systemowe Noto Sans i Noto Sans Mono; brak kursywy |
| ikony | `egui::Icon`, `ui.icon(...)`, `ui.icon_button(...)`, `Button::icon_and_text` |
| Storage | `~/.config/kosix/eframe-<nazwa>.conf`, wartości przez `FromStr`/`Display`, bez serde |
| dodatki | `App::tick` i `tick_interval` do pracy w tle, `ctx.load_vise_texture` dla często zmienianych klatek |
| brak | wielu okien (viewports), wgpu/glow, egui_extras, AccessKit, serde |

Pełna lista: `man egui`.

# Programy w C i C++

## Okno w C (libkosix)

```c
#include <kosix/draw.h>
#include <kosix/ui.h>

int main(void)
{
        struct kx_window w;
        if (!kx_ui_connect() || !kx_window_open(&w, 360, 200, "Witaj"))
                return 1;
        for (;;) {
                struct kx_canvas *c = &w.canvas;
                kx_fill_rect(c, 0, 0, c->width, c->height, 0xFF1E1B2E);
                kx_fill_circle(c, 60, 100, 30, 0xFF8B5CF6);
                kx_text(c, 110, 90, "Witaj, KosixOS!", 0xFFFFFFFF, 2);
                kx_window_present(&w);

                struct kx_event ev;
                if (kx_ui_next_event(&w, &ev, 1000) && ev.type == KX_EVENT_CLOSE)
                        break;
        }
        kx_window_close(&w);
        return 0;
}
```

Kolory mają postać `0xAARRGGBB` (makra `KX_RGB`, `KX_RGBA`).

### API libkosix

| Nagłówek | Funkcje |
|---|---|
| `kosix/ui.h` | `kx_ui_connect`, `kx_ui_screen_width/height`, `kx_window_open/close`, `kx_window_set_title`, `kx_window_present`, `kx_window_present_rect`, `kx_window_grab`, `kx_window_set_icon`, `kx_window_set_icon_pixels`, `kx_ui_next_event` |
| `kosix/draw.h` | `kx_clear`, `kx_pixel`, `kx_fill_rect`, `kx_rect`, `kx_line`, `kx_vline`, `kx_fill_circle`, `kx_blit`, `kx_text`, `kx_text_width`, `kx_blend`, `kx_shade` |
| `kosix/ipc.h` | `kx_endpoint_create/lookup/wait/destroy`, `kx_send`, `kx_call`, `kx_recv`, `kx_try_recv`, `kx_reply`, `kx_shm_create/map/unmap` |
| `kosix/sys.h` | `kx_syscall`, `kx_time_ms`, `kx_sleep_ms`, `kx_pid`, `kx_tid` |
| `kosix/ui.hpp` | klasy C++ `kx::Window`, `kx::Canvas` nad tym samym API |

Zdarzenia `struct kx_event`: `KX_EVENT_RESIZE` (nowe `width`, `height`, płótno zmienia rozmiar), `KX_EVENT_KEY` (`key` to kod HID, `text` znak Unicode, `mods`), `KX_EVENT_POINTER_MOVE/DOWN/UP`, `KX_EVENT_SCROLL`, `KX_EVENT_CLOSE` oraz `KX_EVENT_POINTER_RELATIVE` przy `KX_GRAB_RELATIVE` (gry: ukryty kursor, surowy ruch, klawisz Super oddaje mysz).

Ikona okna w doku: `kx_window_set_icon(&w, "/ścieżka/ikona.png")` (ścieżka do 40 bajtów) albo `kx_window_set_icon_pixels(&w, argb, szer, wys)`.

## C++ (libsys)

`libsys` (`userspace/archiwe/sys/cpp`, przestrzeń nazw `sys`) to odpowiednik bibliotek pulpitu w C++: płótno z antyaliasingiem, własny rasteryzer TrueType, ikony systemowe, motyw i widżety. Przykładem jest `sysgallery`.

```sh
x86_64-kosix-g++ prog.cpp -lsys -lkosix -lm -o prog
```

Programy C++ kompiluje się z `-std=c++20 -fno-exceptions -fno-rtti -fno-threadsafe-statics`; pełny libstdc++ nie jest jeszcze dostępny.

## SDL3 i OpenGL

Programy z SDL3 mogą użyć `/usr/lib/minecraft/libSDL3.so` z backendem wideo `kosix` (OpenGL przez EGL, `SDL_SetWindowIcon` działa). Tak działa port Minecrafta.

# Programy w xore

[xore](https://github.com/CTRL-F-0rg3/Xore-L) to kompilowany język (LLVM) z własnością jak w Rust, ręcznym zarządzaniem pamięcią, wstawkami asemblera `fasm { }` i makrami. Kompilator jest napisany w samym xore i leży w submodule `Xore-L` (pełny opis języka: `Xore-L/docs/xore-manual.pdf`). KosixOS używa go na dwa sposoby:

| Rodzaj programu | Plik wynikowy | Biblioteki | Do czego |
|---|---|---|---|
| bez biblioteki C | `.elf` (`emit = ["elf"]`) | `core` + `kosix` | części systemu: małe, statyczne programy, które rozmawiają z jądrem wyłącznie wywołaniami systemowymi |
| z biblioteką C | program (`emit = ["exe"]`) | `core` + `std` (przez musl) | zwykłe programy: listy, napisy `f"..."`, pliki, argumenty, zmienne środowiska |

W xore (razem z FASM) jest napisany także bootloader KosixOS [kboot](bootloader.md).

## Platforma `x86_64-unknown-kosix`

Kompilator xore zna KosixOS jako osobną platformę. Wystarczy `--target x86_64-unknown-kosix` (albo `target = "x86_64-unknown-kosix"` w `xore.toml`):

- **Program bez biblioteki C** dostaje własny `_start` dla KosixOS. Ten `_start` zapamiętuje stos startowy, na którym jądro kładzie `argc`, `argv` i `envp`. Potem woła `main`, a jego wynik przekazuje do wywołania systemowego `exit` (numer 0). Do tego kompilator dokłada dwie funkcje pomocnicze: `xore_kosix_stack()` zwraca stos startowy, a `xore_kosix_address(text)` adres bajtów napisu (xore nie ma operatora adresu). Linkuje `ld.lld`.
- **Program z biblioteką C** linkuje kompilator C KosixOS. Na komputerze jest to `x86_64-kosix-gcc` z `build/toolchain/bin` (musi być w `PATH`), w samym systemie `clang`. Zwykłe `cc` w KosixOS to tcc i go nie używamy, bo nie zna wszystkich relokacji LLVM.
- Wstawki `fasm` znają rejestry zmieniane niejawnie przez instrukcje: `syscall` (`rax`, `rcx`, `r11`), `cpuid`, `rdtsc`, `rdtscp`, `rdmsr`. Dzięki temu wywołanie systemowe we wstawce nie psuje zmiennych trzymanych w rejestrach.

Biblioteki spoza `lib/` programu wskazuje zmienna `XORE_PATH`: katalogi rozdzielone `:`, przeszukiwane przed `core`/`std`. W samym KosixOS kompilator szuka `core` i `std` w `/usr/lib/xore`, gdzie `just xore` kopiuje też bibliotekę `kosix`.

## Biblioteka kosix

`userspace/xore/lib/kosix` to wywołania systemowe KosixOS dla programów bez biblioteki C. Numery wywołań są te same co w `userspace/rt/src/sys.rs`.

| Moduł | Zawartość |
|---|---|
| `kosix::sys` | stałe `EXIT`, `WRITE`, `VM_MAP`, `SYSINFO`… i `call0` … `call5`: wstawka `fasm` z instrukcją `syscall` (numer w `rax`, argumenty w `rdi`, `rsi`, `rdx`, `r10`, `r8`, wynik w `rax`, ujemny to błąd) |
| `kosix::mem` | `map(długość)` / `unmap`: strony pamięci od jądra (`SYS_VM_MAP`, odczyt i zapis), `read_u64`, `read_byte`, `write_byte` |
| `kosix::io` | `write`, `write_str`, `Bytes` (adres + długość), `Writer`: bufor 4 KiB z `byte`, `text`, `bytes`, `line`, `unsigned`, `signed`, `flush`, `close` |
| `kosix::env` | `arg_count()`, `arg(i)`: argumenty ze stosu startowego jako `io::Bytes` |
| `kosix::proc` | `pid`, `parent_pid`, `now_ns`, `sleep_ns`, `system_info()` (pamięć, czas pracy, procesy, procesory) |
| `kosix::ipc` | `connect(nazwa, ms)` i `Channel::call`: wywołania usług przez punkty końcowe |
| `kosix::shm` | `create`, `map`, `unmap`: pamięć współdzielona |
| `kosix::vt` | `active()`: widoczna konsola |

Obok leżą biblioteki dla programów z `std`: `json` (`json::reader::parse`, `json::value`, `json::writer::write`) i `config` (`config::paths`: plik osobisty przed systemowym, `config::files::write`: bezpieczny zapis). Ekran daje [workshop-gate](workshop-gate.md).

```xore
// nproc — liczba procesorów, które widzi jądro
use import kosix::io;
use import kosix::proc;

fn main() -> i32 {
    let mut out : io::Writer = io::writer(io::STDOUT);
    out.unsigned(proc::system_info().cpus);
    out.byte('\n' as u8);
    out.close();
    0
}
```

## Nowy program

1. Utwórz `userspace/xore/<nazwa>/main.xore` i `xore.toml`:

```toml
[package]
name = "<nazwa>"
version = "0.1.0"
main = "main.xore"

[build]
emit = ["elf"]                  # albo ["exe"] dla programu z std
opt-level = 2
target = "x86_64-unknown-kosix"
```

2. `just xore` buduje każdy katalog z `xore.toml` i kopiuje wynik do `/usr/bin/<nazwa>` w obrazie. Ręcznie: `XORE_PATH=userspace/xore/lib PATH=build/toolchain/bin:$PATH Xore-L/selfhost/build/xore build userspace/xore/<nazwa>`.

Kompilator na komputerze buduje się z ziarna (`Xore-L/bootstrap.sh`, potrzebne clang i LLVM). `just xore` robi to sam, gdy go brakuje.

W samym KosixOS (porty `llvm` i `xore`) wystarczy `xore run program.xore` albo `xore build katalog-z-xore.toml`. Kompilator jest tam programem z biblioteką C, linkowanym z `libLLVM.so`, a programy linkuje przez `clang`. Szczegóły: [Podręcznik portowania](porty.md#natywny-kompilator-xore-port-xore).

## Ograniczenia

- Program bez biblioteki C nie ma sterty, list ani `print`. Pamięć bierze z `kosix::mem`, a tekst składa w `io::Writer`.
- Biblioteka `kosix` obejmuje na razie wypisywanie, argumenty, pamięć, czas i informacje o systemie. Pliki, schematy i IPC trzeba dopisać (wzorem `rt`).
- Platforma KosixOS jest tylko dla x86_64.

## Testy

`nproc`, `seq` (bez biblioteki C) i `test-xore` (z `std`: listy, napisy, liczby zmiennoprzecinkowe, argumenty, zmienne środowiska, pliki) były uruchamiane w QEMU: `nproc` podaje liczbę procesorów maszyny, `seq 10 -3 1` wypisuje 10 7 4 1, a `test-xore` kończy się „all ok”. W repozytorium Xore-L przypadek `build-kosix` (`tests/run.sh`) sprawdza `_start` dla KosixOS i to, że `syscall` we wstawce zgłasza `rcx` i `r11` jako zmieniane.

# Dźwięk

Biblioteka `sound` dekoduje WAV i MP3, przelicza częstotliwość próbkowania i wysyła próbki do `audio:pcm` (sterownik `soundd`, Intel HDA). API: [sound](api:system/sound/index.html).

```rust
use sound::{Output, Track};

let mut track = Track::open("/home/kosix/Muzyka/utwor.mp3")?;
let mut out = Output::open()?;
while out.pump(&mut track) {
    rt::time::sleep_ms(20);
}
```

`Output` ma też `pause`, `resume`, `restart` i `write(&[i16])` dla własnych próbek, a funkcje `sound::volume`, `set_volume`, `mute`, `set_mute` sterują głośnością systemu. Z konsoli: `play plik.mp3`, `volume 60`.

# Niższy poziom: protokół wire

`sys-app`, `eframe` i `libkosix` stoją na `wire`, protokole kompozytora `loom`. Bezpośrednio przydaje się przy pisaniu powłok, paneli i nietypowych okien. API: wire.

```rust
use wire::{Conn, ROLE_TOPLEVEL};

let conn = Conn::connect(false).expect("brak kompozytora");
let surface = conn.create(ROLE_TOPLEVEL, 640, 480, (320, 240)).unwrap();
conn.set_title(&surface, "Surowe okno");
// rysuj w surface (pamięć współdzielona), potem:
conn.commit(&surface, 0, 0, 640, 480);
```

| Pojęcie | Znaczenie |
|---|---|
| `Conn` | połączenie z punktem końcowym `wire`; `connect(true)` to klient-powłoka |
| `Surface` | bufor pikseli w pamięci współdzielonej; `commit` pokazuje zmieniony prostokąt |
| role | `ROLE_TOPLEVEL` (okno), `ROLE_BACKGROUND` (pulpit), `ROLE_OVERLAY` (panele, menu) |
| zdarzenia | `EV_CONFIGURE` (rozmiar, fokus, maksymalizacja), `EV_POINTER`, `EV_KEY`, `EV_CLOSE` |
| powłoki | `RQ_WINDOWS`/`EV_WINDOWS` (lista okien), `RQ_BIND` (skróty), `WM_DECORATION`, `WM_OPACITY` |

> **Uwaga:** `loom` kopiuje zatwierdzoną klatkę do prywatnego bufora i komponuje tylko z niego. Rysuj zawsze pełną klatkę przed `commit`, inaczej okno migocze.

# Pakowanie i dystrybucja

## Do obrazu systemu

| Rodzaj | Gdzie w repozytorium | Jak trafia do obrazu |
|---|---|---|
| program w xore | `userspace/xore/<nazwa>` albo submoduł | zmienna `xore_projects` w `justfile`, `just xore` |
| program no_std | `userspace/<nazwa>` | zmienna `bin_programs` albo `usr_bin_programs` w `justfile`, `just user` |
| program std | `userspace/std/<nazwa>` | zmienna `std_programs` w `justfile`, `just std` |
| program C/C++ | `userspace/c/...` + przepis `ports/<nazwa>/recipe.sh` | `just ports <nazwa>` |
| autostart | `rootfs/etc/sys/autostart.json` | lista programów uruchamianych po zalogowaniu |
| pliki danych | `rootfs/...` | kopiowane do obrazu bez zmian |

Po zmianach: `just run` (QEMU) albo `just iso` (pendrive).

## Licencje

Każdy crate musi mieć pole `license` w `Cargo.toml` (`MIT`, `Apache-2.0` lub `GPL-3.0-only`) i wpis w `userspace/LICENSE.md`. Biblioteki runtime i pulpitu na MIT/Apache-2.0 można linkować z programami na dowolnej licencji. Wyjątek przestrzeni użytkownika w `README.md` mówi, że osobne programy korzystające z systemu tylko przez wywołania systemowe i udokumentowane protokoły nie są utworami zależnymi od KosixOS, więc mogą mieć dowolną licencję, także zamkniętą.

# Debugowanie

- `rt::println!` (no_std) i `eprintln!`/`println!` (std w terminalu) to najprostszy ślad; komunikaty z demonów i sterowników trafiają do dziennika jądra, który wypisuje `rt::sys::klog()` albo widać go na porcie szeregowym w QEMU.
- Panika w programie no_std wypisuje `[panic] pid N: …` i kończy proces kodem 101.
- `power top` pokazuje procesy, które najczęściej budzą procesor, a `rt::dev::processes()` listę procesów.
- Interfejs graficzny sprawdzaj w kilku rozdzielczościach i z motywem jasnym oraz ciemnym.
- W QEMU kliknięcia automatyzuje QMP (`input-send-event` na `usb-tablet`).

## Dalsza lektura

- [Podręcznik developera sterowników](sterowniki.md): schematy, sprzęt, przerwania, DMA.
- [Architektura systemu](system.md): jądro, wywołania systemowe, IPC, rozruch.
- [Podręcznik portowania](porty.md): toolchain, musl, przepisy portów.
- Strony man: [programowanie](man:programowanie), [vise](man:vise), [egui](man:egui), [okna](man:okna), [wyglad](man:wyglad).
