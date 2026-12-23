---
title: Sterowniki kart graficznych
subtitle: Rozpoznawanie kart i monitorów Intel i AMD oraz kopiowanie obrazu przez GPU.
kicker: Komponent · Grafika
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/intel/` (`gfx`, `gen7`, `gen9`, `gen12`, `arc`), `userspace/amd-gpu` |
| Uruchamia | [sysd](sysd.md), gdy karta jest w komputerze |
| Uprawnienia | `dev` |
| Udostępnia | schemat z raportem, a część także punkt `gpu-accel` |
| Ustawienia | wzory w `/etc/sys/drivers.conf` |

Rozdzielczość ustawia firmware przed startem jądra. Te sterowniki jej nie zmieniają. Czytają stan karty i monitorów, a gdy umieją, kopiują gotowy obraz szybciej niż procesor.

# Co obsługuje który

| Sterownik | Karty | Raport | Akceleracja |
|---|---|---|---|
| `intel-gen7` | Ironlake, Sandy i Ivy Bridge, Haswell, Bay Trail | `intelgpu:` | Sandy Bridge, Ivy Bridge, Haswell |
| `intel-gen9` | Broadwell do Comet Lake, Apollo, Gemini, Ice, Jasper Lake | `intelgpu:` | brak |
| `intel-gen12` | Tiger, Rocket, Alder, Raptor Lake | `intelgpu:` | tak |
| `intel-arc` | DG1, Arc A, Arc B | `intelarc:` | brak |
| `amd-gpu` | Radeon od GCN 1 do RDNA 3 | `amdgpu:` | brak, tylko rozpoznanie |

Cherry View, Meteor Lake, Arrow Lake i Lunar Lake są w tabeli nazw, ale żaden sterownik ich nie obsługuje. Obraz działa na nich przez procesor. Tak samo na kartach NVIDIA.

```sh
cat intelgpu:/cards     # card0
cat intelgpu:/card0     # karta, porty, monitory, ekrany, akceleracja
cat amdgpu:/card0
```

# Akceleracja

```text
program --> vgpu -- OP_ACCEL_BLIT --> gpu-accel (sterownik) --> ekran
              |
              +---- procesor, gdy sterownika nie ma albo zawiódł
```

1. Sterownik uruchamia blok kopiujący i kopiuje próbny bufor.
2. Gdy próba się uda, tworzy punkt końcowy `gpu-accel`.
3. [vgpu](vgpu.md) wysyła mu prostokąty zamiast kopiować je sam.

Jedyna operacja to `OP_ACCEL_BLIT`, numer 10: skopiuj prostokąt z bufora w pamięci współdzielonej w to samo miejsce każdego ekranu. Błąd sterownika oznacza powrót do procesora, więc obraz nie znika.

`intel-gen7` pisze polecenia do zwykłej kolejki i używa globalnej tablicy adresów GPU. `intel-gen12` ma własną przestrzeń adresową GPU i kolejkę typu execlists.

# Wspólna biblioteka intel/gfx

| Plik | Zadanie |
|---|---|
| `platform.rs` | tabela kart: identyfikator, nazwa, rodzina, liczba ekranów |
| `card.rs` | znalezienie karty i mapowanie rejestrów |
| `plane.rs` | które ekrany włączył firmware i gdzie leży ich obraz |
| `gmbus.rs`, `aux.rs` | odczyt danych monitora przez HDMI i DisplayPort |
| `connector.rs` | opis złączy w raporcie |
| `server.rs` | schemat z raportem i punkt `gpu-accel` |

Dane monitora rozkodowuje biblioteka `userspace/display`, wspólna z [displayd](displayd.md).

# Jak dodać

**Nowy model Intela znanej rodziny:** wiersz w `intel/gfx/src/platform.rs` i wzór w `rootfs/etc/sys/drivers.conf`.

**Akceleracja w istniejącym sterowniku:** zaimplementuj cechę `Accel` (jedna funkcja `blit`), sprawdź blok próbną kopią i podaj go do `server::serve`. Wzór: `intel/gen7/src/blt.rs`.

**Sterownik innego producenta:** osobny crate, wpis w `userspace/Cargo.toml`, `hw_drivers` w `justfile` i linia w `drivers.conf`. Szkielet: `amd-gpu`. Opis krok po kroku: [Podręcznik developera sterowników](../sterowniki.md).

# Diagnostyka

| Objaw | Co sprawdzić |
|---|---|
| sterownik nie działa | `cat sys:/drivers`; potem identyfikator karty w `cat sys:/devices` |
| brak akceleracji | `gate info`, ostatnie linie `cat intelgpu:/card0`, `dmesg \| grep intel` |
| zły obraz z akceleracją | usuń linię sterownika z `drivers.conf` i uruchom ponownie; zostanie procesor |

# Ograniczenia

- Nie ma zmiany rozdzielczości, włączania drugiego monitora ani 3D.
- Akceleracja tylko kopiuje. Nie skaluje i nie miesza przezroczystości, więc składanie okien w amber-draw będzie na razie pracą procesora.
- Punkt `gpu-accel` jest jeden. Przy dwóch kartach działa jedna.
- QEMU nie ma tych kart. Akcelerację można sprawdzić tylko na prawdziwym sprzęcie.
