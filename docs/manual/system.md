---
title: Architektura systemu
subtitle: Jak działa KosixOS: rozruch, mikrojądro, procesy i pamięć, wywołania systemowe, IPC i schematy, użytkownicy, grafika, wejście, sieć i dźwięk.
kicker: Podręcznik 3 · System
---

# Przegląd

KosixOS jest systemem z **mikrojądrem** dla x86_64 (UEFI i BIOS), z planowanym wsparciem ARM64 i RISC-V. Jądro (C, Zig, asembler) zarządza pamięcią, procesami, przerwaniami i IPC oraz zawiera kilka sterowników, w których liczy się wydajność: USB (xHCI), dyski (NVMe, AHCI, SD) i część sieci USB. Wszystko inne, czyli system plików, sieć TCP/IP, grafika, dźwięk, logowanie, to procesy w przestrzeni użytkownika pisane głównie w Rust.

```text
  aplikacje:   kterm  Pliki  Ustawienia  plasma-fox  programy C/Java/std
      │  open/read/write na schematach         │  protokół wire
      ▼                                        ▼
  usługi:  fsd  sysd  netd  soundd  authd  piped  ttyd     loom (kompozytor)
           btd  i2chidd  ps2d  seriald  displayd           vgpu  intel-*  amd-gpu
      │  wywołania systemowe (syscall)
      ▼
  jądro:   pamięć · procesy i wątki · planista · IPC · schematy · uprawnienia
           xHCI/USB · NVMe · AHCI · SDHCI · usbnet · btusb · ACPI · PCI
```

## Języki w systemie

| Warstwa | Język |
|---|---|
| jądro | C (`kernel/src`), Zig (`ahci.zig`), asembler x86_64 |
| demony, sterowniki, biblioteki pulpitu | Rust `no_std` (`userspace/`) |
| nowe aplikacje | Rust std (`userspace/std`), C/C++ (musl, `libkosix`, `libsys`) |
| porty | C, C++, Java, Lua, Rust (patrz [Podręcznik portowania](porty.md)) |
| narzędzia hosta | Python (KosixOS Studio, dokumentacja), `just` |

# Rozruch

1. **Limine** (UEFI lub BIOS) wczytuje `kosixos.elf` i moduły wymienione w `limine.conf` (obraz dysku) lub `limine-live.conf` (pendrive).
2. `kmain` ustawia GDT, IDT, FPU, wywołania systemowe, ACPI, zegar (niezmiennik TSC), zarządzanie energią i PCI, potem sterowniki dysków i USB.
3. `spawn_modules` uruchamia moduły w kolejności z pliku konfiguracji, każdy z uprawnieniami z `module_string: caps=…`.
4. `fsd` montuje KosixFS (`file:`) i partycję FAT (`boot:`); w trybie live korzeniem jest ramdysk.
5. `greeter` prowadzi sesję: uruchamia `login-screen`, a po zalogowaniu `kterm` jako użytkownik; `kterm` startuje programy z `/etc/sys/session` (np. środowisko Aurora).

Zamiast Limine obraz może startować własnym bootloaderem **kboot** (xore i FASM, ten sam protokół i ten sam `limine.conf`): `just img-kboot`, `just run-kboot`. Opis: [kboot, bootloader KosixOS](bootloader.md).

| Moduł | Uprawnienia | Rola |
|---|---|---|
| `fsd` | `blk` | systemy plików `file:`, `boot:`, `install:` |
| `sysd` | `power,dev` | `sys:` (informacje, zasilanie, nazwa hosta, USB) |
| `authd` | brak | `auth:` (hasła, konta, podnoszenie uprawnień) |
| `piped` | brak | `pipe:` (potoki, gniazda Unix) |
| `ps2d`, `seriald` | `dev` | klawiatura/mysz PS/2, porty COM |
| `displayd` | `dev` | wyjścia obrazu |
| `intel-gen7`, `intel-gen9`, `intel-gen12`, `intel-arc`, `amd-gpu`, `soundd`, `i2chidd` | `dev` | uruchamiane przez `sysd` tylko przy obecnym sprzęcie (`/etc/sys/drivers.conf`, stan w `sys:/drivers`) |
| `netd`, `btd` | `dev` | sieć, Bluetooth |
| `vgpu` | `fb` | bufor ramki dla kompozytora |
| `loom` | `input` | kompozytor okien |
| `greeter`, `ttyd` | brak / `input` | sesja i terminale tekstowe |

# Jądro

## Pamięć

- Pamięć fizyczną przydziela alokator stron (`pmm`), wirtualną tablice stron per proces.
- Pamięć anonimowa jest **leniwa** (`PTE_LAZY`): strona powstaje przy pierwszym dostępie, więc programy mogą rezerwować duże obszary (np. 64 GiB dla JVM). `PROT_NONE` jest prawdziwą ochroną.
- `fork` kopiuje strony od razu (bez copy-on-write); `exec` podmienia obraz procesu.
- Pamięć współdzielona (`SYS_SHM_*`) służy do buforów okien i dużych transferów między procesami.

## Procesy i wątki

Proces jest grupą wątków ze wspólną przestrzenią adresową, deskryptorami i poświadczeniami (`struct cred`: uid, gid, grupy). Wątki tworzy `SYS_THREAD_CREATE`, synchronizują się przez futeksy (`SYS_FUTEX_WAIT`/`WAKE`). Limit to 256 procesów.

Planista (`fair.c`) przydziela czas sprawiedliwie, z politykami `SCHED_NORMAL`, `SCHED_BATCH`, `SCHED_IDLE` oraz czasu rzeczywistego `SCHED_FIFO` i `SCHED_RR` (`rt::proc::sched_set`, `nice`). Jądro obsługuje wiele rdzeni (SMP).

Planista liczy czas CPU każdego wątku (`se.sum_exec`), bez podziału na czas użytkownika i jądra. `SYS_SCHED_GET` zwraca go dla dowolnego wątku (`runtime_ns`), a `SYS_PROC_INFO` w polu `cpu_ns` podaje sumę wszystkich wątków procesu razem z wątkami już zakończonymi (`exited_exec`). Nakładka musl udostępnia to przez `clock_gettime(CLOCK_THREAD_CPUTIME_ID)`, `CLOCK_PROCESS_CPUTIME_ID`, `pthread_getcpuclockid`, `clock_getcpuclockid` i `getrusage` (`RUSAGE_SELF`, `RUSAGE_THREAD`; cały czas trafia do `ru_utime`). Test: `test-cputime`.

Nazwa procesu (16 znaków, widoczna w `ps` i `sys:/proc`) pochodzi z `argv[0]`. Program dynamiczny musl uruchamia jako `ld-musl-x86_64.so.1 <program> <argumenty>`, więc w takim przypadku jądro bierze nazwę z drugiego argumentu: proces Javy nazywa się `java`, a nie `ld-musl-x86_64`.

## Sygnały i wyjątki

Wyjątki procesora (błąd strony, dzielenie przez zero) jądro dostarcza do dyspozytora w przestrzeni użytkownika (`SYS_FAULT_ENTRY`/`SYS_FAULT_RETURN`), który w musl zamienia je na sygnały synchroniczne (`SIGSEGV`, `SIGFPE`). Asynchroniczne sygnały między wątkami (`kill`, `tkill`) są jeszcze ignorowane.

## Zarządzanie energią

Jądro jest **bezzegarowe** (tickless): bezczynne rdzenie zatrzymują zegar LAPIC, a rdzeń startowy ustawia jednorazowy alarm na najbliższy termin. Bezczynność korzysta z `MWAIT` (stany C), a wydajność z HWP i EPB; RAPL i temperatura są raportowane przez `SYS_POWER` (`rt::dev::power_info`). W QEMU bezczynny system budzi się około 18 razy na sekundę.

# Wywołania systemowe

## Konwencja

| Architektura | Instrukcja | Numer | Argumenty | Wynik |
|---|---|---|---|---|
| x86_64 | `syscall` | `rax` | `rdi`, `rsi`, `rdx`, `r10`, `r8`, `r9` | `rax` |
| aarch64 | `svc #0` | `x8` | `x0`–`x5` | `x0` |
| riscv64 | `ecall` | `a7` | `a0`–`a5` | `a0` |

Wynik nieujemny oznacza sukces, ujemny to kod błędu. Na x86_64 `syscall` niszczy `rcx` i `r11`. Funkcje `rt::sys::call0`…`call6` i `kx_syscall` z `kosix/sys.h` opakowują tę konwencję.

## Kody błędów

| Kod | Jądro | `rt::fs::Error` | Znaczenie |
|---|---|---|---|
| −1 | `K_EINVAL` | `Invalid` | zły argument |
| −2 | `K_ENOSYS` | `NoSys` | brak operacji |
| −3 | `K_ENOMEM` | `NoMemory` | brak pamięci |
| −4 | `K_EPERM` | `Denied` | brak uprawnień |
| −5 | `K_EBADCAP` | `NoScheme` | zły uchwyt lub brak schematu |
| −6 | `K_EAGAIN` | `Busy` | spróbuj ponownie |
| −7 | `K_EDEAD` | `Dead` | druga strona nie żyje |
| −8 | `K_EFAULT` | `Fault` | zły wskaźnik |
| −9 | `K_ETIMEDOUT` | | upłynął czas |
| −10 | `K_EEXIST` | `Exists` | już istnieje |
| −11 | `K_E2BIG` | | za duże dane |
| −20…−29 | | `NotFound`, `NotDir`, `IsDir`, `NotEmpty`, `NoSpace`, `Io`, `ReadOnly`, `NameTooLong`, `BadHandle`, `BrokenPipe` | błędy plików zgłaszane przez usługi |

## Tabela wywołań

Numery są stabilne: nowe wywołania dopisuje się tylko na końcu `kernel/include/syscall_nr.h`.

| Nr | Nazwa | Nr | Nazwa | Nr | Nazwa |
|---|---|---|---|---|---|
| 0 | `EXIT` | 33 | `FB_INFO` | 66 | `DEV_MAP` |
| 1 | `YIELD` | 34 | `FB_MAP` | 67 | `PIO` |
| 2 | `DEBUG_WRITE` | 35 | `INPUT_READ` | 68 | `IRQ` |
| 3 | `GETPID` | 36 | `BLK_INFO` | 69 | `INPUT_PUSH` |
| 4 | `GETTID` | 37 | `BLK_READ` | 70 | `SCHED_SET` |
| 5 | `SLEEP_NS` | 38 | `CLOCK_REALTIME` | 71 | `SCHED_GET` |
| 6 | `TIME_NS` | 39 | `SYSINFO` | 72 | `DMA_ALLOC` |
| 7 | `VM_MAP` | 40 | `BLK_WRITE` | 73 | `BLK_COUNT` |
| 8 | `VM_UNMAP` | 41 | `BLK_FLUSH` | 74 | `ACPI_TABLE` |
| 9 | `VM_PROTECT` | 42 | `POWER` | 75 | `SHM_PHYS` |
| 10 | `PROC_SPAWN` | 43 | `PROC_INFO` | 76 | `KLOG` |
| 11 | `PROC_WAIT` | 44 | `SCHEME_CREATE` | 77 | `FUTEX_WAIT` |
| 12 | `PROC_KILL` | 45 | `SCHEME_RECV` | 78 | `FUTEX_WAKE` |
| 13 | `THREAD_CREATE` | 46 | `SCHEME_REPLY` | 79 | `THREAD_CLEAR_TID` |
| 14 | `THREAD_EXIT` | 47 | `SCHEME_LIST` | 80 | `FORK` |
| 15 | `EP_CREATE` | 48 | `OPEN` | 81 | `EXEC` |
| 16 | `EP_DESTROY` | 49 | `READ` | 82 | `VM_QUERY` |
| 17 | `IPC_SEND` | 50 | `WRITE` | 83 | `FAULT_ENTRY` |
| 18 | `IPC_RECV` | 51 | `SEEK` | 84 | `FAULT_RETURN` |
| 19 | `IPC_CALL` | 52 | `CLOSE` | 85 | `PREAD` |
| 20 | `IPC_REPLY` | 53 | `FSTAT` | 86 | `PWRITE` |
| 21 | `IPC_REPLY_RECV` | 54 | `FSYNC` | 87 | `CRED_GET` |
| 22 | `NOTIFY_CREATE` | 55 | `UNLINK` | 88 | `CRED_SET` |
| 23 | `NOTIFY_SIGNAL` | 56 | `MKDIR` | 89 | `GETPPID` |
| 24 | `NOTIFY_WAIT` | 57 | `RENAME` | 90 | `FOREIGN_ENTRY` |
| 25 | `NOTIFY_POLL` | 58 | `DUP` | 91 | `BLK_UNLOCK` |
| 26 | `SHM_CREATE` | 59 | `SCHEME_FD` | 92 | `USB_LIST` |
| 27 | `SHM_MAP` | 60 | `FCALL` | 93 | `PKT_LIST` |
| 28 | `SHM_UNMAP` | 61 | `FTRUNCATE` | 94 | `PKT_SEND` |
| 29 | `CAP_DUP` | 62 | `FS_BASE` | 95 | `PKT_RECV` |
| 30 | `CAP_DROP` | 63 | `VT` | 96 | `FD_PASS` |
| 31 | `CAP_TRANSFER` | 64 | `PCI_LIST` | 97 | `GS_BASE` |
| 32 | `EP_LOOKUP` | 65 | `PCI_CFG` | | |

Część wywołań wymaga uprawnień z rozruchu (patrz [Podręcznik sterowników](sterowniki.md#uprawnienia-capabilities)):

| Uprawnienie | Wywołania |
|---|---|
| `CAP_FB` | 33 `FB_INFO`, 34 `FB_MAP` |
| `CAP_INPUT` | 35 `INPUT_READ`, 63 `VT` |
| `CAP_BLK` | 36 `BLK_INFO`, 37 `BLK_READ`, 40 `BLK_WRITE`, 41 `BLK_FLUSH`, 73 `BLK_COUNT`, 91 `BLK_UNLOCK` |
| `CAP_POWER` | 42 `POWER` (wyłączenie i restart; profile może zmieniać też root) |
| `CAP_DEV` | 64 `PCI_LIST`, 65 `PCI_CFG`, 66 `DEV_MAP`, 67 `PIO`, 68 `IRQ`, 69 `INPUT_PUSH`, 72 `DMA_ALLOC`, 74 `ACPI_TABLE`, 75 `SHM_PHYS`, 93–95 `PKT_*` |

# IPC: punkty końcowe

Najprostsza forma komunikacji to wiadomości przez nazwane **punkty końcowe**. Wiadomość ma etykietę (`label`) i sześć rejestrów (`regs`); większe dane przekazuje się w pamięci współdzielonej.

| Operacja | Rust (`rt::ipc`) | C (`kosix/ipc.h`) |
|---|---|---|
| utworzenie | `Endpoint::create("nazwa")` | `kx_endpoint_create` |
| wyszukanie | `Endpoint::lookup`, `wait_for` | `kx_endpoint_lookup`, `kx_endpoint_wait` |
| wysłanie | `send(&Msg)` | `kx_send` |
| żądanie z odpowiedzią | `call(&Msg)` | `kx_call` |
| odbiór | `recv`, `try_recv`, `recv_timeout` | `kx_recv`, `kx_try_recv` |
| odpowiedź | `rt::ipc::reply(&msg.reply_to(…))` | `kx_reply` |
| pamięć współdzielona | `Shm::create`, `Shm::map` | `kx_shm_create`, `kx_shm_map` |

```rust
use rt::ipc::{Endpoint, Msg};

let server = Endpoint::create("echo").unwrap();
loop {
    let Ok(msg) = server.recv() else { continue };
    rt::ipc::reply(&msg.reply_to(0, &[msg.regs[0] + 1]));
}
```

```rust
let echo = Endpoint::wait_for("echo");
let answer = echo.call(&Msg::new(1, &[41])).unwrap();
assert_eq!(answer.regs[0], 42);
```

Na punktach końcowych działają kompozytor (`wire`), serwer bufora ramki (`vgpu`) i akceleracja GPU (`gpu-accel`).

# Schematy i pliki

Wszystko, co wygląda jak plik, przechodzi przez **schematy**. Ścieżka `nazwa:reszta` trafia do procesu, który zarejestrował schemat `nazwa` (`SYS_SCHEME_CREATE`); ścieżka bez prefiksu należy do `file:`. Jądro zamienia każde `open`, `read`, `write`, `seek`, `fstat`, `close`, `unlink`, `mkdir`, `rename`, `ftruncate`, `fsync` i `fcall` (odpowiednik `ioctl`) na pakiet dla usługi i czeka na odpowiedź.

```text
 program                 jądro                         usługa (np. soundd)
 open("audio:volume") ─▶ pakiet OP_OPEN, cred klienta ─▶ Scheme::open → uchwyt 3
 read(fd, buf)        ─▶ pakiet OP_READ, handle 3     ─▶ Scheme::read → "70\n"
 ◀────────────────────── odpowiedź: wynik + dane ◀─────
```

Pakiet (`rt::scheme::Packet`) niesie identyfikator żądania, operację, pid, uchwyt, dwa argumenty, długość danych oraz uid, gid i grupy klienta, więc usługa sama sprawdza uprawnienia. Jeden `fcall` przenosi do 1 MiB danych.

Dodatkowe mechanizmy:

- `SYS_SCHEME_FD` zamienia uchwyt usługi w deskryptor procesu (np. `piped` tworzy końce potoku),
- `SYS_FD_PASS` parkuje deskryptor i oddaje go innemu procesowi za żetonem (przekazywanie deskryptorów przez gniazda Unix),
- odpowiedź `K_EDEAD` dostaje klient, gdy usługa padła; usługa wie, że klient nie żyje, gdy `scheme::deliver` zwraca `false`.

## Mapa schematów

| Schemat | Usługa | Zawartość |
|---|---|---|
| `file:` | `fsd` | KosixFS: katalogi domowe, `/usr`, `/etc` |
| `boot:` | `fsd` | partycja FAT z jądrem i modułami (tylko odczyt) |
| `install:` | `fsd` | instalator (tylko w trybie live): `disks`, `status`, `start` |
| `sys:` | `sysd` | `version`, `uptime`, `memory`, `proc`, `devices`, `usb`, `schemes`, `power`, `hostname`, `null`, `zero`, `random` |
| `auth:` | `authd` | logowanie, `useradd`, `userdel`, `setadmin`, `setpass`, `lang` |
| `pipe:` | `piped` | potoki i gniazda Unix dla musl |
| `net:` | `netd` | `tcp`, `udp`, `interfaces`; DHCP, DNS z `/etc/resolv.conf` |
| `audio:` | `soundd` | `pcm`, `volume`, `mute`, `status` |
| `bt:` | `btd` | `status`, `devices`, `ctl` |
| `i2c:` | `i2chidd` | `status`, `log`, `devices`, `hid`, `events`, `ctl`… |
| `display:` | `displayd` | wyjścia obrazu |
| `serial:` | `seriald` | `ttyS1`–`ttyS3`, `status` |
| `intelgpu:`, `intelarc:`, `amdgpu:` | sterowniki GPU | stan i diagnostyka |

## Systemy plików

**KosixFS** (`userspace/kosixfs`) ma bloki po 4 KiB, właściciela (uid, gid) i tryb rwx z bitami sticky i setgid. `fsd` egzekwuje uprawnienia przy każdej operacji; `chmod` i `chown` to wywołania `fcall` 0x4b01 i 0x4b02. Partycja rozruchowa to FAT (`userspace/kfat`). Obraz dysku ma układ GPT: partycja BIOS boot, ESP (FAT32 z Limine, jądrem i modułami) oraz KosixFS na resztę dysku.

## Konfiguracja

| Plik | Znaczenie |
|---|---|
| `/etc/sys/theme.conf` | motyw, akcent, szkło (`man wyglad`) |
| `/etc/sys/windows.conf` | dekoracje i przezroczystość okien (`man okna`) |
| `/etc/sys/wallpaper.conf` | tapeta (`man tapeta`) |
| `/etc/sys/locale.conf` | język systemu |
| `/etc/sys/session` | programy uruchamiane w sesji |
| `/etc/sys/greeter.conf` | automatyczne logowanie |
| `/etc/passwd`, `/etc/group`, `/etc/shadow` | konta (hasła PBKDF2-SHA256) |
| `/etc/hostname`, `/etc/resolv.conf` | nazwa hosta, serwery DNS |
| `/usr/share/apps/*.app` | aplikacje w launcherze |

Plik w `~/.config/kosix/` ma pierwszeństwo nad tym samym plikiem w `/etc/sys/` (`rt::config`).

# Użytkownicy i bezpieczeństwo

Każdy proces ma poświadczenia (uid, gid, do 16 grup), dziedziczone przy `spawn` i `fork`. Konto `root` (uid 0) i członkowie grupy `wheel` (gid 10) są administratorami. Domyślne konta w obrazie: `root`/`root` i `kosix`/`kosix`.

System nie ma plików setuid. Zmiana tożsamości przechodzi przez `authd`: program (`login`, `su`, `sudo`, `passwd`) otwiera `auth:`, przekazuje hasło, a `authd` po weryfikacji zmienia poświadczenia czekającego klienta (`SYS_CRED_SET`). Tylko procesy z uprawnieniami rozruchu albo root mogą zmieniać cudze poświadczenia.

Uprawnienia sprzętowe (`CAP_*`) są osobne od użytkowników: ma je tylko proces uruchomiony przez jądro jako moduł, niezależnie od uid.

# Grafika i okna

```text
  aplikacja ──wire──▶ loom ──vgpu──▶ bufor ramki / intel-gen7/gen12 (gpu-accel) ──▶ ekran
   (Surface w shm)     kompozycja,     displayd: tryby, EDID, wyjścia
                       dekoracje, szkło
```

- **`vgpu`** udostępnia bufor ramki (`CAP_FB`), a sterownik GPU może przyspieszać kopiowanie (`gpu-accel`).
- **`loom`** to kompozytor: trzyma powierzchnie okien w pamięci współdzielonej, rysuje dekoracje, cienie, rozmycie tła i przezroczystość, rozdziela wejście.
- **Środowisko** (np. Aurora generowana przez KosixOS Studio na `sys-studio` i `sys-shell`) jest zwykłym klientem z rolą powłoki: rysuje tapetę, panel i dok, a reguły z `windows.conf` stosuje przez `WM_DECORATION`/`WM_OPACITY`. Zasada: kompozytor tylko rysuje, o wyglądzie decyduje środowisko.
- Aplikacje używają `sys-app`, `eframe`, `libkosix` albo bezpośrednio `wire` (patrz [Podręcznik aplikacji](aplikacje.md)).

# Wejście

Sterowniki (`ps2d`, `i2chidd`, HID przez USB w jądrze) zamieniają sygnały urządzeń na zdarzenia `INPUT_KEY`, `INPUT_REL`, `INPUT_ABS`, `INPUT_BTN` i `INPUT_GESTURE` w jądrze. Kolejkę czytają `loom` (tryb graficzny, terminal wirtualny 7) i `ttyd` (terminale tekstowe 1–6). Kompozytor tłumaczy kody HID na znaki według układu klawiatury (polski z AltGr), obsługuje powtarzanie klawiszy i wysyła `EV_KEY`/`EV_POINTER` do okna z fokusem.

# Sieć

`netd` (smoltcp) obsługuje karty PCI (e1000, rtl8169) i sieć USB z jądra (`usbnet`: CDC-ECM, RNDIS, tethering z telefonu). Daje DHCP, DNS i gniazda TCP/UDP pod `net:tcp` i `net:udp`; musl zamienia na nie gniazda BSD, więc działają `connect`, `send`, `recv`, `getaddrinfo`. Brakuje jeszcze `listen`/`accept`, IPv6, TLS i Wi-Fi.

`net:/interfaces` opisuje interfejsy, po jednym w wierszu, z polami oddzielonymi dwiema spacjami: nazwa, sterownik, model, MAC, stan łącza, adres IPv4 (albo `brak IP`) i długość prefiksu. Czytają go Ustawienia, polecenie `ip` w kosh i `java.net.NetworkInterface`. Nowe pola dopisuje się tylko na końcu wiersza. `btd` obsługuje adaptery Bluetooth przez HCI (na razie wyszukiwanie urządzeń).

# Dźwięk

`soundd` steruje kontrolerem Intel HDA: konfiguruje kodek, strumień i bufor DMA, a programy piszą próbki 16-bitowe do `audio:pcm`. Głośność i wyciszenie to pliki `audio:volume` i `audio:mute`. Biblioteka `sound` dekoduje WAV i MP3; polecenia `play` i `volume` oraz aplikacja Muzyka są na niej zbudowane.

# Struktura repozytorium

| Katalog | Zawartość |
|---|---|
| `kernel/` | jądro: `src/` (C, Zig, asembler), `include/` (nagłówki, numery wywołań) |
| `userspace/` | workspace Rust `no_std`: `rt`, demony, sterowniki, biblioteki, aplikacje |
| `userspace/std/` | workspace Rust std: `egui`, `eframe`, programy std |
| `userspace/c/` | `libkosix`, gry i testy w C |
| `ports/` | przepisy portów (musl, toolchain, vim, nvim, tcc, Rust, Java…) |
| `desktops/` | projekty środowisk dla KosixOS Studio |
| `tools/` | narzędzia hosta: `studio` (KosixOS Studio), `docs` (ta dokumentacja) |
| `boot/` | budowa obrazu dysku i ISO |
| `rootfs/` | pliki kopiowane do obrazu |
| `docs/` | podręczniki (Markdown, PDF) i motyw dokumentacji |
| `build/` | wyniki budowania (obrazy, toolchain, `build/docs`) |
