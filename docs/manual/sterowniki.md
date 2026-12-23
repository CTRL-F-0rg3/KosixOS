---
title: Podręcznik developera sterowników
subtitle: Sterowniki i usługi systemowe KosixOS: demony w przestrzeni użytkownika, schematy, PCI, MMIO, przerwania, DMA oraz sterowniki w jądrze (blok, USB, pakiety).
kicker: Podręcznik 2 · Sterowniki
---

# Model sterowników

KosixOS ma dwa rodzaje sterowników:

| Rodzaj | Gdzie | Przykłady | Kiedy |
|---|---|---|---|
| **demon w przestrzeni użytkownika** | `userspace/<nazwa>`, Rust `no_std` + `rt` | `netd` (e1000, rtl8169), `soundd` (HDA), `i2chidd` (gładzik), `ps2d`, `seriald`, `intel-gen7/9/12`, `intel-arc`, `amd-gpu`, `displayd`, `btd` | domyślnie: awaria nie kładzie systemu, kod jest prostszy do testowania |
| **sterownik w jądrze** | `kernel/src/dev`, C (lub Zig) | xHCI i USB, NVMe, AHCI, SDHCI, `usbnet`, `btusb`, ACPI, PCI | gdy liczy się przepustowość i opóźnienia (dyski, USB) albo urządzenie jest potrzebne przed startem demonów |

Zasada: jeśli sterownik da się napisać jako demon, piszemy go jako demon. Jądro trzyma tylko to, co musi.

## Jak demon widzi sprzęt

Demon dostaje od jądra kilka prymitywów, opakowanych w `rt::hw` i `rt::dev`:

| Prymityw | Funkcja `rt` | Wywołanie systemowe |
|---|---|---|
| lista urządzeń PCI | `hw::pci_devices()` | `SYS_PCI_LIST` |
| przestrzeń konfiguracyjna PCI | `PciDev::read`, `write`, `enable`, `capabilities` | `SYS_PCI_CFG` |
| mapowanie BAR (MMIO) | `PciDev::map(bar)` → `Mmio` | `SYS_DEV_MAP` |
| MMIO spoza PCI (z ACPI) | `hw::map_phys(phys, len)` | `SYS_DEV_MAP` |
| porty I/O | `hw::inb`/`outb`/`inw`/`outw`/`inl`/`outl` | `SYS_PIO` |
| przerwania | `irq_claim`, `irq_claim_msi`, `irq_wait`, `irq_release` | `SYS_IRQ` |
| pamięć DMA | `hw::Dma::alloc(len)` | `SYS_DMA_ALLOC` |
| tabele ACPI | `hw::acpi_table(b"DSDT", 0)` | `SYS_ACPI_TABLE` |
| zdarzenia wejścia | `hw::input_push(kind, code, value)` | `SYS_INPUT_PUSH` |
| urządzenia pakietowe jądra | `hw::pkt_devices`, `pkt_send`, `pkt_recv` | `SYS_PKT_*` |
| lista USB | `hw::usb_devices()` | `SYS_USB_LIST` |

Pełne API: [rt::hw](api:system/rt/hw/index.html) i [rt::dev](api:system/rt/dev/index.html).

## Uprawnienia (capabilities)

Dostęp do sprzętu wymaga uprawnień procesu, nadawanych **tylko przy rozruchu**: proces uruchomiony później z przestrzeni użytkownika (`spawn`, `exec`) ma ich zero, a wątki i dzieci `fork` dziedziczą je po rodzicu.

| Uprawnienie | Słowo w `limine.conf` | Co odblokowuje |
|---|---|---|
| `CAP_DEV` | `dev` | PCI, MMIO, porty I/O, przerwania, DMA, ACPI, pakiety, wejście |
| `CAP_BLK` | `blk` | bezpośredni odczyt i zapis dysków (`fsd`) |
| `CAP_INPUT` | `input` | czytanie surowego wejścia i przełączanie terminali (`loom`, `ttyd`) |
| `CAP_FB` | `fb` | mapowanie bufora ramki (`vgpu`) |
| `CAP_POWER` | `power` | wyłączanie, restart, profile zasilania (`sysd`) |

Bez uprawnienia wywołanie zwraca `K_EPERM`. Usługi, które nie dotykają sprzętu (`authd`, `piped`), dostają `caps=none`.

# Pierwszy sterownik

## Szkielet demona

```rust
#![no_std]
#![no_main]

extern crate alloc;

use rt::hw;
use rt::println;

rt::entry!(main);

const VENDOR: u16 = 0x8086;
const DEVICE: u16 = 0x100e;

fn main() {
    let Some(dev) = hw::pci_devices().into_iter().find(|d| d.vendor == VENDOR && d.device == DEVICE) else {
        println!("[mojd] brak urządzenia");
        return;
    };
    dev.enable(true, false, true);
    let Some(regs) = dev.map(0) else {
        println!("[mojd] nie zmapowano BAR0");
        return;
    };
    println!("[mojd] {} wersja {:#x}", dev.location(), regs.read32(0x08));
}
```

`Cargo.toml`:

```toml
[package]
name = "mojd"
version = "0.1.0"
edition = "2024"
license = "GPL-3.0-only"

[dependencies]
rt = { path = "../rt" }
```

## Rejestracja w systemie

1. Dodaj `"mojd"` do `members` i `default-members` w `userspace/Cargo.toml`.
2. Dopisz `mojd` do zmiennej `drivers` w głównym `justfile` (kopiuje `mojd` do `build/mojd.elf`).
3. Dopisz `mojd` do zmiennej `modules` w `boot/justfile` (trafia na partycję rozruchową).
4. Dodaj moduł w `limine.conf` **i** `limine-live.conf`:

```text
    module_path: boot():/boot/mojd.elf
    module_string: caps=dev
```

5. Opcjonalnie: dopisz klasę urządzenia w aplikacji `driver-manager` (`userspace/archiwe/apps/driver-manager`), aby Menedżer sterowników pokazywał, który demon je obsługuje.

Moduły startują w kolejności z `limine.conf`. Demon, który potrzebuje innego (np. systemu plików), powinien poczekać na jego schemat, a nie zakładać kolejność.

> **Uwaga:** komunikaty z `println!` w demonie trafiają do dziennika jądra i na port szeregowy, nie do terminala. Zaczynaj je od `[nazwa]`, jak reszta systemu.

# Usługa: schemat

Demon udostępnia urządzenie programom przez **schemat**: nazwaną przestrzeń ścieżek (`audio:`, `net:`, `i2c:`), na której programy wołają zwykłe `open`, `read`, `write`, `close`. Jądro przekazuje każde takie wywołanie do demona jako pakiet, a demon odpowiada wynikiem.

## Trait Scheme i Server

Najprościej zaimplementować `rt::scheme::Scheme` i oddać pętlę `Server`:

```rust
use alloc::vec::Vec;
use rt::fs::{Error, Result, Stat, KIND_FILE};
use rt::scheme::{Handles, Scheme, Server};

struct Licznik {
    handles: Handles<Vec<u8>>,
    wartosc: u64,
}

impl Scheme for Licznik {
    fn open(&mut self, path: &str, _flags: usize, _pid: usize) -> Result<usize> {
        match path.trim_matches('/') {
            "wartosc" => Ok(self.handles.insert(alloc::format!("{}\n", self.wartosc).into_bytes())),
            _ => Err(Error::NotFound),
        }
    }

    fn read(&mut self, id: usize, buf: &mut [u8]) -> Result<usize> {
        let data = self.handles.get(id)?;
        let n = buf.len().min(data.len());
        buf[..n].copy_from_slice(&data[..n]);
        data.drain(..n);
        Ok(n)
    }

    fn write(&mut self, _id: usize, data: &[u8]) -> Result<usize> {
        self.wartosc += 1;
        Ok(data.len())
    }

    fn close(&mut self, id: usize) -> Result<()> {
        self.handles.remove(id).map(|_| ())
    }

    fn fstat(&mut self, _id: usize) -> Result<Stat> {
        Ok(Stat { kind: KIND_FILE, mode: 0o644, nlink: 1, ..Stat::default() })
    }
}

fn main() {
    let mut server = Server::default();
    server.register("licznik").expect("schemat licznik jest zajęty");
    let mut scheme = Licznik { handles: Handles::default(), wartosc: 0 };
    server.serve(&mut [("licznik", &mut scheme)]);
}
```

Od teraz `cat licznik:wartosc` w powłoce wypisze wartość, a `echo x > licznik:wartosc` ją zwiększy. Metody, których nie nadpiszesz (`seek`, `unlink`, `mkdir`, `rename`, `truncate`, `call`), zwracają `Error::NoSys`.

| Element | Do czego |
|---|---|
| `Handles<T>` | tablica otwartych uchwytów: `insert`, `get`, `remove`, `iter_mut` |
| `Tree` | gotowy schemat z drzewem plików tekstowych (`set(nazwa, dane)`); dobry na `status`, `log` |
| `caller()` | pid i poświadczenia klienta bieżącego żądania |
| `normalize(path)` | usuwa `.`, `..` i podwójne ukośniki |
| `call(id, req, buf)` | odpowiednik `ioctl`: polecenie `req` z buforem wejścia i wyjścia |
| `AT_OFFSET` | `pread`/`pwrite`: `Server` sam ustawia i przywraca pozycję |

## Pętla z obsługą sprzętu

Sterownik zwykle przeplata żądania klientów z obsługą urządzenia. Służą do tego `serve_once` (bez blokowania) i `serve_within` (z limitem czasu):

```rust
loop {
    while server.serve_once(&mut schemes, true) {}
    device.service();
    server.serve_within(&mut schemes, device.idle_ms());
}
```

Przerwanie MSI zgłoszone przez `irq_claim_msi` budzi też proces czekający na żądanie schematu, więc `serve_within` kończy się zarówno po nadejściu żądania, jak i po przerwaniu urządzenia. Tak działa `netd` (`scheme::recv_timeout`) i `soundd`.

## Żądania odroczone

Gdy odpowiedzi jeszcze nie ma (odczyt z portu szeregowego bez danych), demon może zapamiętać `pkt.id` i odpowiedzieć później przez `scheme::reply(id, wynik, dane)` albo `scheme::deliver`, które zwraca `false`, jeśli klient już nie żyje. Wymaga to własnej pętli na `scheme::recv`, jak w `seriald`.

## Bezpieczeństwo

- Sprawdzaj uprawnienia **przy `open`**: `rt::scheme::caller()` zwraca `Cred` klienta (`is_root()`, `in_group(10)` dla grupy `wheel`). Zamknięcie pliku przychodzi od jądra (pid 0), więc nie sprawdzaj go po pid.
- Pliki sterujące (`ctl`, `scan`) udostępniaj tylko root lub `wheel`, jak `i2chidd`.
- Nie ufaj długościom z pakietu: przycinaj do rozmiaru bufora.

## Konwencje plików schematu

| Plik | Zawartość |
|---|---|
| `status` | jedna linia lub kilka linii `klucz: wartość` do odczytu przez ludzi i skrypty |
| `log` | ostatnie komunikaty sterownika (bufor pierścieniowy) |
| `ctl` | zapis poleceń tekstowych, np. `echo rescan > i2c:ctl` |
| katalog główny | lista plików, jeden na linię |

Komunikaty i nazwy plików piszemy po polsku, tak jak reszta systemu.

# Sprzęt od strony demona

## PCI

`PciDev` ma pola `bus`, `slot`, `func`, `vendor`, `device`, `class`, `subclass`, `prog_if`, `revision`, `irq`, `bar[6]` i `bar_size[6]`.

```rust
for dev in hw::pci_devices().iter().filter(|d| d.class == 0x04 && d.subclass == 0x03) {
    dev.enable(true, false, true);
    let caps = dev.capabilities();
    println!("[soundd] HDA {:04x}:{:04x} @ {}, cap {:?}", dev.vendor, dev.device, dev.location(), caps);
}
```

`enable(memory, io, bus_master)` ustawia bity rejestru Command; bez `bus_master` urządzenie nie wykona DMA. Jądro przydziela adresy 64-bitowym BAR-om, których firmware nie ustawiło (tak jest z kontrolerem I²C w laptopach Tiger Lake), więc `bar[i] == 0` po starcie zwykle oznacza BAR nieużywany. Dla urządzeń virtio `virtio_cap(VIRTIO_COMMON_CFG)` znajduje odpowiedni region.

## MMIO i porty I/O

`Mmio` ma `read8/16/32/64` i `write8/16/32/64` z przesunięciem w bajtach; dostęp jest ulotny (volatile). Porty I/O obsługują `hw::inb`…`outl`.

```rust
let regs = dev.map(0).expect("BAR0");
regs.write32(CTRL, regs.read32(CTRL) | CTRL_RESET);
while regs.read32(CTRL) & CTRL_RESET != 0 {
    rt::time::sleep_ms(1);
}
```

Kontrolery opisane tylko w ACPI (bez BAR) mapuje `hw::map_phys(phys, len)`: zakres musi być wyrównany do strony, mieć do 64 KiB i leżeć w oknie `0xFE000000`.

## Przerwania

| Sposób | Wywołanie | Uwagi |
|---|---|---|
| linia ISA/IOAPIC | `irq_claim(irq)` | numer z `PciDev::irq` lub stały (PS/2: 1 i 12, COM: 3 i 4) |
| MSI | `irq_claim_msi(&dev)` → linia 16–31 | preferowane dla PCI; budzi też oczekiwanie na żądanie schematu |
| oczekiwanie | `irq_wait(maska, timeout_ns)` | zwraca maskę linii, które zgłosiły przerwanie (0 = upłynął czas) |
| zwolnienie | `irq_release(irq)` | przy wyjściu demona |

```rust
let line = hw::irq_claim_msi(&dev).expect("MSI");
loop {
    let fired = hw::irq_wait(1 << line, 10_000_000);
    if fired != 0 {
        device.handle_interrupt();
    }
    while server.serve_once(&mut schemes, true) {}
}
```

> **Dobra praktyka:** nie odpytuj sprzętu w pętli bez snu. Jądro jest bezzegarowe (tickless): każde zbędne wybudzenie kosztuje energię na laptopie. Polecenie `power top` pokazuje, które procesy budzą procesor najczęściej.

## DMA

`Dma::alloc(len)` zwraca fizycznie ciągłą, wyzerowaną pamięć. `phys` to adres dla urządzenia, `as_slice`/`as_mut_slice` widok dla programu, a `read32`/`write32`/`read64`/`write64` dostęp do deskryptorów.

```rust
let ring = hw::Dma::alloc(NRX * 16).expect("DMA");
for i in 0..NRX {
    ring.write64(i * 16, bufs.phys + (i * BUF) as u64);
}
regs.write32(RDBAL, ring.phys as u32);
regs.write32(RDBAH, (ring.phys >> 32) as u32);
```

## ACPI

`hw::acpi_table(b"DSDT", 0)` zwraca kopię tabeli (indeks wybiera spośród tabel o tej samej sygnaturze, np. kilku `SSDT`). `i2chidd` szuka w niej urządzeń `PNP0C50` (HID over I²C) i ich zasobów. Interpretera AML jeszcze nie ma, więc metod (`_STA`, `_BIX`) nie da się wykonać; to blokuje m.in. odczyt baterii.

## Wejście: klawiatura, mysz, gładzik

Sterownik wejścia nie rozmawia z kompozytorem bezpośrednio. Wysyła zdarzenia do jądra przez `hw::input_push(rodzaj, kod, wartość)`, a `loom` i `ttyd` czytają je przez `dev::input_read`.

| Rodzaj | Kod | Wartość |
|---|---|---|
| `INPUT_KEY` | kod użycia HID klawiatury | 1 wciśnięty, 0 puszczony |
| `INPUT_REL` | oś (0 X, 1 Y, 2 kółko, `AXIS_HWHEEL`) | przesunięcie |
| `INPUT_ABS` | oś | pozycja bezwzględna (tablet, ekran dotykowy) |
| `INPUT_BTN` | przycisk | 1/0 |
| `INPUT_GESTURE` | `GESTURE_SWIPE_*` | liczba palców |

Gładziki precyzyjne korzystają ze wspólnego crate'a [gesture](api:system/gesture/index.html): sterownik podaje kolejne ramki z pozycjami palców w jednostkach urządzenia, a biblioteka rozpoznaje stuknięcia, przewijanie dwoma palcami i gesty trzema palcami. Używają jej `i2chidd` (HID over I²C) i `ps2d` (Synaptics, Elantech).

## Grafika

Sterowniki GPU (`intel-gen7`, `intel-gen9`, `intel-gen12`, `intel-arc`, `amd-gpu`) korzystają z crate'a [display](api:system/display/index.html) (EDID, DisplayID, CEA-861, DisplayPort, HDMI, InfoFrame) do wyboru trybów. Serwer `vgpu` udostępnia bufor ramki przez punkt końcowy `vgpu` (`rt::gpu::GpuClient`), a sterownik z akceleracją może zarejestrować punkt końcowy `gpu-accel` i obsługiwać `OP_ACCEL_BLIT`: kopiowanie prostokąta z bufora współdzielonego na wszystkie aktywne wyjścia.

### Ładowanie na żądanie

Sterowniki sprzętowe nie są modułami Limine. Leżą w `/usr/lib/drivers/`, a `sysd` po zamontowaniu systemu plików czyta `/etc/sys/drivers.conf` i uruchamia tylko te, dla których jest urządzenie PCI. Wiersz reguły to `nazwa uprawnienia wzorce…`; wzorzec `vvvv:dddd` (`?` to dowolna cyfra, `*` dowolny ID) może mieć klasę `/cc` lub `/ccss`, a `always` uruchamia sterownik zawsze. Sterownik dostaje dopasowane urządzenia jako argumenty `bb:ss.f` i tylko podane uprawnienia (`rt::proc::spawn_with_caps`). Stan: `cat sys:/drivers`.

Karty Intela obsługują osobne projekty w `userspace/intel/`: `gen7` (Ironlake – Haswell, Bay Trail; blitter BCS na Sandy/Ivy Bridge i Haswell), `gen9` (Broadwell – Ice Lake), `gen12` (Tiger – Raptor Lake, blitter z execlistami) i `arc` (DG1, Arc A, Arc B). Wspólny kod (tabela platform, GMBUS, AUX, płaszczyzny, serwer raportu) jest w `intel/gfx`.

## Dyski i urządzenia pakietowe z jądra

Niektóre urządzenia obsługuje jądro, a demon dostaje gotowe dane:

- **dyski**: `dev::blk_count`, `blk_info`, `blk_read`, `blk_write`, `blk_flush` (wymaga `CAP_BLK`; używa ich tylko `fsd`). Sektory mają zawsze 512 bajtów, maksymalnie 128 sektorów na wywołanie.
- **pakiety**: karty sieciowe USB (CDC-ECM, RNDIS) i adaptery Bluetooth. `hw::pkt_devices()` zwraca listę (także odłączonych, z `present() == false`), `pkt_send(handle, typ, dane)` wysyła, a `pkt_recv(handle, bufor)` odbiera jeden pakiet. `netd` dodaje interfejsy `usb0`, `usb1`… w locie, `btd` czyta pakiety HCI.

# Sterowniki w jądrze

Kod jądra jest w C (`kernel/src/dev`, nagłówki `kernel/include/dev`), z fragmentami w Zig (`ahci.zig`). Wszystko kompiluje `just kernel`: każdy plik `.c`, `.S` i `.zig` z `kernel/src` trafia do obrazu automatycznie.

> **Uwaga:** jądro działa bez FPU i SSE (`-mgeneral-regs-only`, `-mno-red-zone`). Nie używaj liczb zmiennoprzecinkowych ani dużych tablic na stosie.

## Kolejność startu

`kmain` w `kernel/src/kernel.c` inicjalizuje kolejno: ACPI, zegar i zasilanie, `devio_init` (PCI i dostęp do urządzeń dla demonów), procesy, dyski (`ahci_init`, `nvme_init`, `sdhci_init`), USB (`usb_init`), a na końcu `spawn_modules` uruchamia moduły z `limine.conf`. Wywołanie inicjalizacji nowego sterownika jądra dopisuje się w tym samym miejscu.

## Sterownik blokowy

Dysk rejestruje się w warstwie blokowej (`dev/blk.h`) i od tej chwili widzi go `fsd`, instalator oraz `SYS_BLK_*`:

```c
static int32_t mydisk_read(void *ctx, uint64_t lba, uint32_t count, uint64_t phys)
{
        struct mydisk *d = ctx;
        return mydisk_transfer(d, lba, count, phys, false);
}

static const struct blk_ops mydisk_ops = {
        .read = mydisk_read,
        .write = mydisk_write,
        .flush = mydisk_flush,
};

uint32_t mydisk_init(void)
{
        struct mydisk *d = mydisk_probe();
        if (!d)
                return 0;
        blk_register(BLK_NVME, d->model, 4096, d->blocks, 256, 0, &mydisk_ops, d);
        return 1;
}
```

`lba` i `count` są w natywnych blokach urządzenia; `blk.c` przelicza z 512-bajtowych sektorów, które widzi przestrzeń użytkownika. Bufor `phys` jest fizycznie ciągły i wyrównany do 4 KiB. Flagi: `BLK_F_READONLY`, `BLK_F_REMOVABLE`, a `blk_set_gone` oznacza dysk wyjęty (każde żądanie kończy się błędem).

## Sterownik funkcji USB

Na sterowniku xHCI działa warstwa `usbfn` (`dev/usbfn.h`) dla urządzeń, które zajmuje jądro: sieć USB (`usbnet.c`) i Bluetooth (`btusb.c`).

```c
static bool probe(struct usb_dev *d, const struct usb_info *info, const struct usbfn_configs *cfgs);
static void complete(void *ctx, unsigned ep, uint64_t tag, int status, uint32_t len);
static void gone(void *ctx);

const struct usbfn_driver mydev_driver = {
        .name = "mydev",
        .kind = USB_DRIVER_NET,
        .probe = probe,
        .complete = complete,
        .gone = gone,
};
```

| Krok | Funkcja |
|---|---|
| wybór konfiguracji i interfejsu | `usbfn_interfaces(cfg, len, out, max)`, `usbfn_set_config(d, wartość)` |
| ep0 (żądania sterujące) | `usbfn_control(d, type, request, value, index, data, len)` |
| deskryptory tekstowe | `usbfn_string(d, indeks, bufor, rozmiar)` |
| podpięcie punktów końcowych | `usbfn_bind(d, &driver, ctx, eps, n)` |
| transfer asynchroniczny | `usbfn_submit(d, ep, phys, len, tag)`; wynik w `complete` |
| bufory | `usbfn_alloc(&phys, strony)`, `usbfn_free` |

Sterownik dopisuje się do tablicy `g_fn_drivers` w `kernel/src/dev/xhci.c`. `probe` zwraca `true`, gdy bierze urządzenie; `complete` przychodzi z wątku USB; po `gone` nic już do sterownika nie trafia. Wszystko działa pod wielką blokadą jądra. Bufor transferu nie może przekraczać granicy 64 KiB.

## Urządzenia pakietowe

Sterownik, który przenosi całe pakiety (ramki Ethernet, pakiety HCI), oddaje je demonowi przez `dev/pktdev.h`:

```c
static bool mydev_send(void *ctx, uint8_t type, const uint8_t *data, uint32_t len);
static const struct pkt_ops mydev_ops = { .send = mydev_send };

int dev = pkt_register(PKT_ETHERNET, "mydev", model, vendor, product, &mydev_ops, ctx);
pkt_set_addr(dev, mac);
pkt_set_link(dev, true);
pkt_deliver(dev, 0, frame, len);
pkt_unregister(dev);
```

Demon widzi urządzenie w `hw::pkt_devices()`. Odłączone urządzenia zostają na liście jako nieobecne, a numer generacji odróżnia ponowne podłączenie.

## PCI i MSI w jądrze

`dev/pci.h` daje `pci_enumerate(visit, ctx)`, `pci_read32`/`pci_write32`, `pci_bar`, `pci_enable_bus_master` i `pci_msi_attach(dev, fn, ctx)`, który podpina funkcję jądra pod przerwanie MSI urządzenia (tak działa xHCI).

## Nowe wywołanie systemowe

Gdy demon potrzebuje czegoś, czego jądro jeszcze nie daje:

1. dopisz numer na końcu enuma w `kernel/include/syscall_nr.h` (przed `SYS_COUNT`; numerów nie wolno przesuwać),
2. zaimplementuj `kret_t sys_nazwa(ARGS)` w `kernel/src/sys.c`, sprawdzając uprawnienie (`has_cap(CAP_DEV)`) i wskaźniki z przestrzeni użytkownika (`user_ok`),
3. zarejestruj ją w `kernel/src/syscalls.c` (`SYSCALL(...)` i wpis w tablicy),
4. dodaj stałą i opakowanie w `userspace/rt/src/sys.rs` oraz `rt::hw` lub `rt::dev`,
5. jeśli potrzebują jej programy C, także w nakładce musl `ports/musl/overlay/src/kosix`.

Konwencję wywołań (rejestry, kody błędów) opisuje [Architektura systemu](system.md#wywolania-systemowe).

# Testowanie i diagnostyka

| Narzędzie | Do czego |
|---|---|
| `just run` | QEMU z konsolą szeregową na terminalu hosta |
| `cat sys:/devices`, `cat sys:/usb` | urządzenia PCI i USB oraz sterowniki, które je zajęły |
| `cat <schemat>:status`, `<schemat>:log` | stan i dziennik sterownika |
| `power top`, `power watch` | wybudzenia procesora i przerwania |
| Menedżer sterowników | lista urządzeń z informacją o obsłudze |
| `touchpad report` | pełny raport gładzika (`i2chidd`) |

Urządzenia emulowane przez QEMU przydatne przy testach:

```sh
-device qemu-xhci,id=xhci -device usb-kbd,bus=xhci.0 -device usb-tablet,bus=xhci.0
-nic none -netdev user,id=u -device usb-net,netdev=u,bus=xhci.0      # sieć USB (ECM/RNDIS)
-audiodev wav,path=out.wav -device intel-hda -device hda-duplex,audiodev=...  # dźwięk do pliku
```

Sprzętu, którego QEMU nie emuluje (I²C LPSS, Bluetooth, większość Wi-Fi), nie da się sprawdzić w maszynie wirtualnej: przygotuj w sterowniku plik `status` lub `log` z pełnym raportem, który użytkownik może sfotografować z prawdziwego komputera (partycja `boot:` jest tylko do odczytu).

## Lista kontrolna sterownika

- działa, gdy urządzenia nie ma (wypisuje jedną linię i kończy się albo czeka),
- nie odpytuje sprzętu bez snu, używa MSI, gdy urządzenie je ma,
- sprawdza uprawnienia klienta przy `open` plików sterujących,
- ma `status` czytelny dla człowieka,
- przeżywa odłączenie urządzenia (USB) i ponowne podłączenie,
- ma pole `license` i wpis w `userspace/LICENSE.md`.
