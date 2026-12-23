---
title: Jądro
subtitle: Pamięć, procesy, IPC, schematy i sterowniki, które muszą działać przed systemem plików.
kicker: Komponent · Jądro
---

# W skrócie

| | |
|---|---|
| Kod | `kernel/src`, `kernel/include` (C, assembler, jeden plik w Zigu) |
| Wynik | `build/kosixos.elf` |
| Budowanie | `just kernel` |
| Uruchamia | Limine albo [kboot](../bootloader.md) |
| Log | `dmesg` w kosh, port szeregowy COM1 |

Jądro daje programom osiem rzeczy: pamięć, procesy i wątki, wiadomości IPC, schematy (pliki), pamięć współdzieloną, wejście z klawiatury i myszy, dyski oraz dostęp do sprzętu. Cała reszta to zwykłe procesy. Pełną tabelę wywołań systemowych ma [Architektura systemu](../system.md#wywolania-systemowe).

# Start

`kmain` w `kernel/src/kernel.c` wykonuje po kolei:

1. pamięć fizyczną i stronicowanie (`mm/pmm.c`, `mm/vmm.c`),
2. ekran startowy i konsolę na buforze ramki (`fbcon.c`),
3. GDT, przerwania, FPU, wywołania systemowe, ACPI, zegar, zarządzanie energią,
4. dysk w RAM dla trybu live, potem AHCI, NVMe, SD i USB,
5. programy startowe (`spawn_modules`),
6. planistę (`proc_start`), po czym jądro działa już tylko na żądanie.

Listę programów startowych i ich uprawnienia podaje bootloader w `limine.conf` i `limine-live.conf`:

```text
module_path: boot():/boot/vgpu.elf
module_string: caps=fb
```

> **Uwaga:** programy startują prawie jednocześnie i żaden nie czeka na poprzedni. Program, który potrzebuje usługi, sam sprawdza, czy ona już działa.

# Uprawnienia

Uprawnienie (capability) pozwala procesowi na grupę wywołań. Dostaje je przy starcie i nie może go sobie dodać.

| Nazwa | Pozwala na | Kto je ma |
|---|---|---|
| `fb` | bufor ramki | `vgpu` |
| `input` | czytanie wejścia, konsole | `ttyd` |
| `blk` | dyski | `fsd` |
| `power` | wyłączenie i restart | `sysd` |
| `dev` | PCI, porty, przerwania, DMA, ACPI | sterowniki, `sysd` |

Uprawnienia są niezależne od użytkownika. Root bez `blk` nie przeczyta sektora dysku. Program zwykle nie dziedziczy uprawnień rodzica. Rodzic może przekazać tylko te, które sam ma, wywołaniem `SYS_SPAWN_CAPS`. Tak `sysd` uruchamia sterowniki.

# Wiadomości i schematy

Są dwa sposoby rozmowy z usługą:

| | Punkt końcowy (IPC) | Schemat |
|---|---|---|
| Jak wygląda | nazwa i wiadomość z sześcioma liczbami | plik, na przykład `sys:/uptime` |
| Do czego | częste, małe polecenia | dane, które da się czytać i pisać |
| Przykład | `vgpu`, `gpu-accel` | `file:`, `net:`, `auth:` |
| Kod | `proc/ipc.c` | `proc/scheme.c` |
| Kto pyta | numer procesu | numer procesu, użytkownik i grupy |

Duże dane, na przykład obraz, idą przez pamięć współdzieloną (`proc/shm.c`), a w wiadomości jest tylko jej numer.

# Limity

Wszystkie są stałymi w kodzie. Gdy ich zabraknie, wywołanie zwraca błąd.

| Co | Ile | Gdzie |
|---|---|---|
| procesy i wątki razem | 256 | `PROC_MAX`, `include/proc.h` |
| otwarte pliki na proces | 256 | `PROC_FD_MAX` |
| otwarte pliki w systemie | 4096 | `KFILE_MAX`, `proc/scheme.c` |
| schematy | 32, nazwa do 16 znaków | `SCHEME_MAX` |
| żądania do schematów w toku | 256 | `REQ_MAX` |
| punkty końcowe | 32, nazwa do 16 znaków | `EP_MAX`, `proc/ipc.c` |
| wiadomości czekające na jednym punkcie | 64 | `EP_QUEUE` |
| obszary pamięci współdzielonej | 128, każdy do 256 MiB | `SHM_MAX`, `proc/shm.c` |
| obszary współdzielone na proces | 32 | `PROC_SHM_MAX` |
| zdarzenia wejścia na konsolę | 512, potem giną najstarsze | `INPUT_RING`, `dev/input.c` |
| jedno przydzielenie DMA | 4 MiB | `sys_dma_alloc`, `sys.c` |

> **Wskazówka:** przy projektowaniu Diamond i amber-draw najważniejsze są limity pamięci współdzielonej. Jedno okno z dwoma buforami zajmuje dwa obszary, więc proces, który mapuje bufory wszystkich okien, obsłuży najwyżej 16 takich okien.

# Gdzie co zmienić

| Chcę zmienić | Plik |
|---|---|
| wywołanie systemowe | `include/syscall_nr.h`, `src/syscalls.c`, `src/sys.c`, potem `userspace/rt/src/sys.rs` |
| planowanie procesów | `src/sched.c`, `src/fair.c`, `src/runqueue.c` |
| tworzenie procesów, `fork`, `exec` | `src/proc/proc.c` |
| konsole i skróty Alt+F | `src/dev/input.c` |
| okno z opisem awarii | `src/crash.c` |
| stany uśpienia procesora | `src/arch/x86_64/power.c` |
| USB | `src/dev/xhci.c`, `hid.c`, `usbnet.c`, `btusb.c` |
| dyski | `src/dev/ahci.zig`, `nvme.c`, `sdhci.c`, `blk.c` |

# Diagnostyka

- `dmesg` pokazuje log jądra i programów, które piszą przez `println!`.
- Gdy proces zrobi niedozwoloną operację, jądro pokazuje ramkę z przyczyną, adresem i ostatnimi wpisami logu. Funkcję po adresie `rip` znajdziesz poleceniem `addr2line -f -e userspace/target/x86_64-unknown-none/release/<program> <adres>` na komputerze, na którym budujesz.
- `cat sys:/proc` wypisuje procesy z uprawnieniami.

# Ograniczenia

- Nikt nie uruchamia ponownie programu startowego, który się zakończył.
- Pamięć współdzielona nie ma właściciela. Każdy proces może podłączyć dowolny numer od 1 do 128, więc może czytać i zmieniać bufor innego programu.
- Na wiadomość czekającego procesu może odpowiedzieć każdy proces, nie tylko adresat.
- Nazwę punktu końcowego może zająć dowolny program, jeśli zrobi to przed właściwą usługą. Schematy są lepiej chronione: nazwy po usłudze roota nie przejmie zwykły użytkownik, dopóki wpis w tablicy istnieje.

Zanim na tych mechanizmach stanie środowisko graficzne, warto dodać właściciela pamięci współdzielonej i sprawdzanie, kto odpowiada.
