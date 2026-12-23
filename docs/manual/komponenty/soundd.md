---
title: soundd, dźwięk
subtitle: Serwer dźwięku dla kart Intel HDA, biblioteka sound oraz programy play i volume.
kicker: Komponent · Dźwięk
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/soundd`, `sound` (biblioteka), `sound-tools` (`play`, `volume`) |
| Uruchamia | [sysd](sysd.md), gdy jest karta HDA |
| Uprawnienia | `dev` |
| Udostępnia | schemat `audio:` |
| Ustawienia | `audio:/volume` i `audio:/mute`, do restartu |

# Użycie

```sh
play muzyka.mp3 dzwonek.wav
volume              # 70%
volume 40
volume +10
volume mute
```

| Plik | Zawartość |
|---|---|
| `audio:/pcm` | zapis próbek: 48 kHz, 16 bitów ze znakiem, stereo |
| `audio:/volume` | 0–100, odczyt i zapis |
| `audio:/mute` | 0 albo 1, odczyt i zapis |
| `audio:/status` | karta, kodeki, ścieżki, strumienie, słuchawki |

# Jak działa

Każde otwarcie `audio:/pcm` to osobny strumień z kolejką na ćwierć sekundy. Gdy kolejka jest pełna, zapis czeka. `soundd` sumuje strumienie, stosuje głośność i pisze do bufora karty trzy porcje naprzód (porcja to 512 ramek, około 11 ms).

Głośność jest programowa i rośnie według kwadratu, bo tak brzmi równomiernie. 50% to jedna czwarta amplitudy.

Co 0,7 sekundy `soundd` sprawdza gniazdo słuchawek. Po włożeniu wycisza głośniki.

| Plik | Zadanie |
|---|---|
| `soundd/src/main.rs` | schemat, zegar, gniazda |
| `soundd/src/mixer.rs` | kolejki, mieszanie, głośność |
| `soundd/src/hda.rs` | kontroler HDA i bufor DMA |
| `soundd/src/codec.rs` | droga sygnału w kodeku do gniazd |

# Dźwięk we własnym programie

```rust
let mut output = sound::Output::open()?;
let mut track = sound::Track::open("/home/kosix/a.mp3")?;
while output.pump(&mut track) {
    rt::time::sleep_ms(20);
}
```

`Track` czyta WAV (8, 16, 24, 32 bity i zmiennoprzecinkowe) oraz MP3 i sam przelicza częstotliwość. `Output` ma też `pause`, `resume`, `restart` i `write` dla własnych próbek. Opis funkcji: [API sound](api:system/sound/index.html).

W każdym innym języku wystarczy otworzyć `audio:/pcm` i pisać próbki. Nowy format pliku to nowy moduł z cechą `Source` i wpis w `track.rs`.

# Diagnostyka

| Objaw | Co sprawdzić |
|---|---|
| `brak urządzenia audio` | `cat sys:/drivers`, `dmesg \| grep soundd` |
| cisza | `cat audio:/status`: głośność, wyciszenie, wykryte wyjście |
| QEMU | dodaj `-device intel-hda -device hda-output` |

# Ograniczenia

- Tylko odtwarzanie. Nie ma mikrofonu.
- Tylko Intel HDA i zgodne. Dźwięk przez HDMI, USB i Bluetooth nie działa.
- Działa jedna karta: pierwsza, która ma głośniki, słuchawki albo wyjście liniowe.
- Po restarcie głośność wraca do 70%. Zmienić ją może każdy użytkownik.

# Katalogi, które nie są częścią systemu

| Katalog | Stan |
|---|---|
| `userspace/alsa` | pusty program „Hello, world!” |
| `userspace/pcspkr` | głośniczek PC, schemat `beep:`; niedokończony i **nie kompiluje się** (10 błędów) |

Żaden z nich nie trafia do obrazu. `cargo build` ich nie buduje, ale `cargo build --workspace` zatrzyma się na `pcspkr`.
