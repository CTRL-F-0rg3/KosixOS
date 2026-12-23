---
title: kboot, bootloader KosixOS
subtitle: Własny bootloader w xore i FASM zgodny z protokołem Limine: BIOS, UEFI x86_64, UEFI ARM64 i UEFI RISC-V, menu startowe, budowanie, instalacja na dysku i testy.
kicker: Podręcznik 5 · Bootloader
---

# Przegląd

**kboot** to bootloader KosixOS napisany w **xore** i **FASM**, w katalogu `boot/kboot`. Mówi tym samym protokołem co [Limine](https://github.com/limine-bootloader/limine) (wersja bazowa 3) i czyta ten sam `limine.conf`, więc jądro KosixOS nie wie, który z nich je uruchomił. Limine zostaje domyślnym bootloaderem obrazu; kboot włącza się zmienną `loader=kboot`.

| Platforma | Firmware | Plik | Stan |
|---|---|---|---|
| x86_64 | UEFI | `EFI/BOOT/BOOTX64.EFI` | działa (QEMU + OVMF), uruchamia pełny KosixOS, SMP |
| x86_64 | BIOS | MBR + `kboot-bios.sys` w partycji „BIOS boot” | działa (QEMU + SeaBIOS), uruchamia pełny KosixOS, SMP |
| ARM64 | UEFI | `EFI/BOOT/BOOTAA64.EFI` | działa (QEMU `virt` + edk2) z jądrem testowym |
| RISC-V 64 | UEFI | `EFI/BOOT/BOOTRISCV64.EFI` | działa (QEMU `virt` + edk2) z jądrem testowym |

Jądro KosixOS jest na razie tylko dla x86_64. Na ARM64 i RISC-V kboot jest sprawdzany małym jądrem testowym (`boot/kboot/test`), które wypisuje odpowiedzi protokołu i rysuje gradient na ekranie.

## Co robi kboot

1. Uruchamia platformę: pod UEFI zapamiętuje tablicę systemową i protokoły, pod BIOS-em czyta mapę pamięci E820 i ustawia własny alokator stron.
2. Szuka w ACPI tablicy **SPCR** i, jeśli jest, wypisuje dziennik na port szeregowy z niej (na x86 bez SPCR: COM1, na RISC-V: konsola SBI).
3. Ustawia tryb graficzny (GOP albo VBE) i rysuje **menu**.
4. Otwiera partycję startową (FAT12/16/32) i czyta konfigurację.
5. Po wyborze pozycji wczytuje jądro ELF64 i moduły, buduje tablice stron, mapę pamięci i odpowiedzi protokołu, zamyka firmware (`ExitBootServices`), uruchamia pozostałe procesory (x86) i skacze do jądra.

# Menu startowe

Ekran menu ma nagłówek z nazwą (`interface_branding` albo „KosixOS”), listę pozycji z numerami i komentarzami (`comment:`), licznik automatycznego startu i podpowiedź klawiszy. W prawym dolnym rogu jest wersja, firmware i procesor, np. `kboot 0.1 · uefi · x86_64`. Tekst jest rysowany własną czcionką bitmapową z polskimi znakami (`lib/kboot/font.xro`, generowana z czcionek `userspace/assets/fonts`).

| Klawisz | Działanie |
|---|---|
| `↑` `↓` | zmiana pozycji (zatrzymuje licznik) |
| `Enter` | uruchom zaznaczoną pozycję |
| `1`–`9` | uruchom pozycję o tym numerze |

Menu rysuje do bufora w RAM-ie i kopiuje na ekran tylko piksele, które się zmieniły, bo bufor ekranu bywa pamięcią bez cache. Licznik odlicza według zegara firmware'u (zdarzenie `EVT_TIMER` pod UEFI, licznik tyknięć spod 0x46C pod BIOS-em), a nie według liczby obrotów pętli. Podczas wczytywania menu pokazuje pasek postępu z nazwą bieżącego pliku. Błąd (brak pliku, zły ELF, brak pamięci) pokazuje osobny ekran z przyczyną; dowolny klawisz wraca do menu.

# Konfiguracja

kboot szuka pliku konfiguracji na partycji startowej w kolejności: `/boot/kboot.conf`, `/boot/limine.conf`, `/boot/limine/limine.conf`, `/limine.conf`, `/EFI/BOOT/limine.conf`. Składnia to podzbiór składni Limine:

```text
timeout: 5
default_entry: 1
interface_branding: KosixOS

/KosixOS
    comment: Pulpit Aurora
    protocol: limine
    path: boot():/boot/kosixos.elf
    cmdline: quiet
    resolution: 1280x800
    module_path: boot():/boot/fsd
    module_string: caps=blk
```

| Klucz | Znaczenie |
|---|---|
| `timeout` | sekundy do automatycznego startu, `no` = czekaj na klawisz (domyślnie 5) |
| `default_entry` | numer pozycji zaznaczonej na starcie, od 1 |
| `interface_branding` | nagłówek menu |
| `/nazwa` | początek pozycji (więcej `/` jest dozwolone, ale kboot nie zagnieżdża pozycji) |
| `protocol` | tylko `limine` |
| `path`, `kernel_path` | plik jądra |
| `cmdline`, `kernel_cmdline` | wiersz poleceń jądra |
| `comment` | opis pod nazwą pozycji |
| `resolution` | preferowany tryb ekranu `SZERxWYS` (głębia jest pomijana) |
| `module_path` | moduł; kolejne `module_path` tworzą kolejne moduły |
| `module_string`, `module_cmdline` | napis ostatniego modułu |

Ścieżki mogą mieć zasób `boot():` albo żaden; inne zasoby (`guid()`, `fslabel()`) nie są obsługiwane i kboot zawsze czyta z partycji, z której wystartował.

# Protokół Limine

kboot odpowiada na te żądania (identyfikatory jak w `limine.h`):

| Żądanie | Odpowiedź |
|---|---|
| bootloader info | nazwa `kboot`, wersja `0.1` |
| firmware type | 0 (BIOS) albo 2 (UEFI 64-bit) |
| HHDM | `0xffff800000000000` (x86_64, RISC-V), `0xffff000000000000` (ARM64) |
| paging mode | 4 poziomy (x86_64 4-level, ARM64 48 bitów, RISC-V Sv48) |
| stack size | stos jądra 64 KiB (więcej, jeśli żąda) |
| entry point | adres wejścia zamiast `e_entry` |
| memory map | regiony z E820 albo `GetMemoryMap`, scalone, z typami Limine |
| framebuffer | jeden bufor ekranu, 32 bity na piksel |
| module | moduły z `module_path`, z napisem i ścieżką |
| executable file, executable cmdline, executable address | plik jądra, wiersz poleceń, adres fizyczny i wirtualny |
| RSDP | adres fizyczny tablicy RSDP |
| EFI system table | adres tablicy systemowej (tylko UEFI) |
| device tree blob | DTB z tablicy konfiguracji UEFI (ARM64, RISC-V) |
| RISC-V BSP hart id | z `RISCV_EFI_BOOT_PROTOCOL` |
| MP | tylko x86_64: wszystkie włączone procesory z MADT (typy 0 i 9) |

## Pamięć przy skoku do jądra

- Jądro ELF64 jest ładowane według nagłówków programu w górną połowę (zwykle `0xffffffff80000000`), segmenty z prawami z `p_flags`.
- HHDM mapuje dolne 4 GiB i każdy blok 1 GiB, w którym jest coś z mapy pamięci. Na ARM64 blok z RAM-em dostaje zwykłą pamięć, blok z samym buforem ekranu osobny AttrIndx („ekran”), a reszta tryb urządzenia (MMIO); na x86_64 i RISC-V o typie pamięci decydują MTRR albo PMA platformy.
- Dolna połowa (mapa tożsamościowa używana przez kboot) jest usuwana przed skokiem: x86_64 przechodzi do aliasu w HHDM i czyści wpisy PML4 0–255, ARM64 ustawia pusty `TTBR0`, RISC-V czyści dolne 256 wpisów korzenia.
- Pamięć kbootu i firmware (w tym tablice stron) jest w mapie jako `BOOTLOADER_RECLAIMABLE`, kod i dane ACPI jako `ACPI_RECLAIMABLE`/`ACPI_NVS`.

| Procesor | Stan przy wejściu do jądra |
|---|---|
| x86_64 | tryb 64-bit, własny GDT kbootu (kod 0x28, dane 0x30), przerwania wyłączone, SSE włączone |
| ARM64 | EL1 (z EL2 kboot schodzi do EL1), MMU i pamięci podręczne włączone, MAIR `0xFF0044FF` |
| RISC-V | tryb S, `satp` = Sv48, `a0`/`a1` bez znaczenia (hart id w odpowiedzi protokołu) |

## Wiele procesorów (x86_64)

Gdy jądro wysyła żądanie MP, kboot czyta MADT, kopiuje trampolinę (FASM) na stronę poniżej 1 MiB i budzi każdy procesor sekwencją INIT–SIPI–SIPI (xAPIC albo x2APIC). Procesor przechodzi z trybu rzeczywistego do 64-bitowego na tych samych tablicach stron co BSP, ustawia własny stos 64 KiB i czeka w pętli na `goto_address` w swojej strukturze `limine_mp_info`. KosixOS uruchomiony przez kboot z `-smp 4` podaje „4 procesorów logicznych (4 uruchomionych)”. Na ARM64 i RISC-V odpowiedź MP nie jest jeszcze wysyłana.

# Budowa kodu

```text
boot/kboot/
  main.xore                wejście: kboot::run()
  lib/kboot/               część wspólna (xore)
    lib.xro                przebieg rozruchu, mapowanie, przekazanie jądru
    menu.xro draw.xro      menu, rysowanie, tekst
    font.xro               czcionka bitmapowa (generowana)
    config.xro             parser limine.conf
    partition.xro fat.xro  GPT/MBR i FAT12/16/32
    elf.xro                ładowanie ELF64
    limine.xro             żądania i odpowiedzi protokołu
    memmap.xro paging.xro  mapa pamięci, tablice stron
    acpi.xro smp.xro       SPCR, MADT, start procesorów
    heap.xro mem.xro text.xro
  platform/uefi/platform/  firmware UEFI (xore)
  platform/bios/platform/  BIOS: E820, int 13h, VBE, klawiatura (xore + FASM)
  cpu/x86_64/cpu/          tablice stron, GDT, skok, trampolina SMP (xore + FASM)
  cpu/aarch64/cpu/         tablice stron, EL2→EL1, PL011 (xore + asembler AArch64)
  cpu/riscv64/cpu/         Sv48, SBI (xore + asembler RISC-V)
  bios/mbr.asm             sektor MBR (FASM)
  bios/stage2.asm          etap 2: tryb rzeczywisty → 64 bity, wywołania BIOS (FASM)
  link/                    skrypty linkera
  tools/                   elf2efi, kboot-install (xore), make_font.py
  test/                    jądro testowe i skrypty QEMU
```

Kod wspólny nie zna firmware ani procesora: woła moduły `platform` i `cpu`, a skrypt budowania wybiera ich wersję przez `XORE_PATH=lib:platform/<firmware>:cpu/<procesor>`. Każda wersja ma te same funkcje publiczne (`allocate_pages`, `read_sectors`, `framebuffer`, `read_key`, `exit_firmware` w `platform`; `leaf_entry`, `table_entry`, `enter`, `halt`, `debug_byte` w `cpu`).

## Wstawki asemblera

xore ma dwa rodzaje wstawek `fasm { }`:

- **w funkcji**: wstawka LLVM z operandami `{zmienna}`; składnia zależy od procesora (Intel na x86_64, GNU na AArch64 i RISC-V). Tak są napisane wywołania UEFI na ARM64/RISC-V, rejestry systemowe i bariery;
- **na poziomie modułu**: prawdziwy FASM składany do osobnego obiektu ELF64 (tylko x86_64). Tak są napisane trampolina SMP, `kboot_enter` i przejście do wywołań BIOS.

Sektor MBR i etap 2 BIOS-u są osobnymi plikami FASM w `bios/`.

Na x86-64 kompilator xore nie używa w programach bez systemu „red zone” (128 bajtów pod RSP). kboot pod UEFI działa na stosie firmware'u z włączonymi przerwaniami, a każde przerwanie zegara odkłada ramkę pod RSP; zmienne w red zone byłyby losowo nadpisywane.

## Ścieżka UEFI

xore kompiluje kboot do ELF-a PIE zlinkowanego od adresu 0 (`link/uefi.ld`, `link/ld-pie.sh`). Narzędzie `tools/elf2efi.xore` zamienia segmenty `PT_LOAD` na sekcje PE32+, a relokacje `R_*_RELATIVE` na tabelę `.reloc` (typ DIR64), więc firmware może załadować obraz pod dowolny adres. Podsystem to aplikacja EFI (10), maszyna x64 (0x8664), AA64 (0xAA64) albo RISCV64 (0x5064).

## Ścieżka BIOS

```text
sektor 0      mbr.asm (440 B)  → czyta etap 2 przez int 13h AH=42h pod 0x8000
0x8000        stage2.asm       → A20, GDT, tablice stron 4 GiB, SSE, tryb 64-bit
0x10000       rdzeń kboot      → ten sam kod co pod UEFI, platforma „bios”
```

- `stage2.asm` mapuje dolne 4 GiB stronami 2 MiB (tablice pod 0x1000–0x6FFF), włącza tryb długi i woła rdzeń przez adres zapisany na jego początku (`link/bios.ld`: nagłówek `QUAD(_start) QUAD(__kboot_end)`). Stos jest pod 0x90000.
- Etap 2 udostępnia pod 0x8008 adres funkcji `bios_call`: rdzeń wpisuje rejestry do bloku pod 0x600, a `bios_call` schodzi do trybu zgodności, wyłącza stronicowanie, przechodzi przez 16-bitowy tryb chroniony do rzeczywistego, wykonuje `int N` i wraca tą samą drogą. Dzięki temu dysk (int 13h), ekran (VBE int 10h), klawiatura (int 16h), czas (int 15h) i mapa pamięci (E820) są pisane w xore.
- Odczyty z dysku idą przez bufor pod 0x70000, bo BIOS widzi tylko pierwszy 1 MiB.
- Tryb ekranu: kboot przegląda listę trybów VBE (32 bity, liniowy bufor) i wybiera najpierw `resolution` z pozycji, potem 1280×800, 1280×720, 1024×768, 800×600, a na końcu największy nie większy niż 1920×1080.
- `kboot-bios.sys` to etap 2 dopełniony do 32 KiB plus rdzeń; całość musi mieścić się poniżej 0x78000.

## Instalacja na dysku (BIOS)

```sh
boot/kboot/build/kboot-install dysk.img \
    boot/kboot/build/bios-x86_64/kboot-mbr.bin boot/kboot/build/bios-x86_64/kboot-bios.sys
```

`kboot-install` zapisuje etap 2 w partycji GPT typu „BIOS boot” (`21686148-6449-6E6F-744E-656564454649`), a na dysku MBR w sektorach od 1 do początku pierwszej partycji. Do sektora 0 kopiuje 440 bajtów kodu MBR (tablica partycji zostaje), wpisuje LBA etapu 2 (offset 0x1A0, 8 bajtów) i liczbę sektorów (0x1A8, 2 bajty) i ustawia sygnaturę 0x55AA. Na koniec wypisuje „kboot: etap 2 w sektorach A..B”. Obraz z `just img` ma partycję „BIOS boot” od 1 MiB do 2 MiB i ESP od 2 MiB.

# Budowanie i uruchamianie

Potrzebny jest kompilator xore z submodułu (`Xore-L/selfhost/build/xore`), `ld.lld`, `llvm-objcopy`, `fasm`, a do testów QEMU z edk2 dla trzech procesorów i SeaBIOS.

```sh
just kboot                 # narzędzia + wszystkie cztery warianty → boot/kboot/build
just kboot-test            # jądro testowe na każdej platformie w QEMU
just img-kboot             # obraz KosixOS z kbootem zamiast Limine (UEFI i BIOS)
just run-kboot             # ten obraz pod OVMF
just run-kboot bios        # ten obraz pod SeaBIOS
```

Ręcznie, z katalogu `boot/kboot`:

```sh
./build.sh tools           # build/elf2efi, build/kboot-install
./build.sh uefi x86_64     # build/uefi-x86_64/BOOTX64.EFI
./build.sh uefi aarch64    # build/uefi-aarch64/BOOTAA64.EFI
./build.sh uefi riscv64    # build/uefi-riscv64/BOOTRISCV64.EFI
./build.sh bios x86_64     # build/bios-x86_64/kboot-mbr.bin, kboot-bios.sys
```

W `boot/justfile` zmienna `loader` wybiera bootloader obrazu: `just loader=kboot img` kopiuje `BOOTX64.EFI` kbootu do ESP i instaluje jego etap BIOS przez `kboot-install` zamiast `limine bios-install`. `limine.conf` jest ten sam.

## Jądro testowe

`boot/kboot/test` zawiera jądro w xore z żądaniami Limine w C (`requests.c`). Wypisuje na port szeregowy każdą odpowiedź (COM1, PL011 pod HHDM+0x09000000 albo konsola SBI), rysuje gradient na ekranie i kończy napisem `kboot-test: OK`.

```sh
test/build.sh aarch64      # jądro dla procesora
test/make-disk.sh aarch64  # dysk GPT z ESP, jądrem, modułem hello.txt i limine.conf
test/run.sh aarch64 20     # QEMU; serial-aarch64.txt i screen-aarch64.ppm w build/test-aarch64
test/all.sh                # wszystko na wszystkich czterech platformach
```

| Wariant | Maszyna QEMU | Wynik |
|---|---|---|
| `x86_64` | q35, OVMF | `kboot-test: OK` |
| `bios` | q35, SeaBIOS | `kboot-test: OK` |
| `aarch64` | virt, cortex-a72, edk2, ramfb, virtio-blk | `kboot-test: OK`, ekran 800×600 |
| `riscv64` | virt, edk2 (pflash), ramfb, virtio-blk | `kboot-test: OK` |

Pełny KosixOS z kbootem był uruchamiany z obrazu `build/kboot.img`: pod SeaBIOS (ekran 1280×800, 4 procesory, ekran logowania) i pod OVMF (pulpit, 4 procesory).

# Ograniczenia

- Brak obrazu ISO (El Torito); kboot startuje z dysku albo pendrive z GPT/MBR.
- Tylko partycja startowa w FAT; brak ext2, KosixFS i zasobów `guid()`/`fslabel()`.
- Tylko protokół `limine`; brak `linux`, `multiboot` i łańcuchowego ładowania (`efi_chainload`).
- Start dodatkowych procesorów tylko na x86_64.
- ARM64 i RISC-V potrzebują ekranu GOP z liniowym buforem (np. `ramfb` albo VGA); `virtio-gpu` pod edk2 nie daje takiego bufora.
- RISC-V wymaga Sv48 (`satp` tryb 9); maszyny tylko z Sv39 nie są obsługiwane.
- Pod BIOS-em jądro i moduły muszą zmieścić się w największym wolnym obszarze RAM między 1 MiB a 4 GiB.
- Edytor wpisów w menu (jak `e` w Limine) jeszcze nie istnieje.
