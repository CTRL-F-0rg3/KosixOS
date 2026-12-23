---
title: ps2d, klawiatura i mysz PS/2
subtitle: Obsługuje kontroler i8042, zwykłe myszy oraz gładziki Synaptics i Elantech z gestami.
kicker: Komponent · Wejście
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/ps2d`, gesty w `userspace/gesture` |
| Uruchamia | jądro, moduł startowy |
| Uprawnienia | `dev` |
| Udostępnia | nic, wysyła zdarzenia do jądra |
| Ustawienia | brak |

Klawiatury i myszy USB obsługuje jądro (`kernel/src/dev/hid.c`), a gładziki I2C [i2chidd](i2chidd.md).

# Jak działa

1. Sprawdza i ustawia kontroler i8042. Gdy go nie ma, kończy pracę.
2. Zajmuje przerwanie 1 (klawiatura) i 12 (mysz).
3. Rozpoznaje urządzenie wskazujące, po kolei: Synaptics, Elantech, zwykła mysz.
4. Czeka na przerwanie, czyta bajty i wysyła zdarzenia przez `rt::hw::input_push`.

Jądro przekazuje zdarzenia widocznej konsoli. Na tty1 czyta je [ttyd](ttyd.md).

| Zdarzenie | Kod | Wartość |
|---|---|---|
| `INPUT_KEY` | numer klawisza jak w USB HID | 1 wciśnięty, 0 puszczony |
| `INPUT_REL` | 0: x, 1: y, 2: kółko, 3: kółko w poziomie | przesunięcie |
| `INPUT_BTN` | 0: lewy, 1: prawy, 2: środkowy | 1 albo 0 |
| `INPUT_GESTURE` | 0: lewo, 1: prawo, 2: góra, 3: dół | liczba palców |

Numery klawiszy są te same dla PS/2 i USB, więc program nie musi wiedzieć, skąd pochodzi klawisz. Litery z numerów robi dopiero `ttyd`.

# Gładziki

| Rodzaj | Co działa |
|---|---|
| Synaptics z rozpoznawaniem wielu palców | wskaźnik, przewijanie, gesty |
| Synaptics starszy | wskaźnik, przewijanie prawą krawędzią |
| Elantech, wersja sprzętu 2, 3 i 4 | wskaźnik, przewijanie, gesty |
| Elantech wersja 1, ALPS i inne | zwykła mysz, bez gestów |

# Biblioteka gesture

Wspólna dla `ps2d` i `i2chidd`. Sterownik podaje pozycje palców, a `Gestures::frame` zwraca zdarzenia:

```rust
let mut gestures = Gestures::new(x_range, y_range);
gestures.frame(&contacts, button, now_ms, &mut |kind, code, value| {
    hw::input_push(kind, code, value);
});
```

| Ruch | Zdarzenie |
|---|---|
| jeden palec | ruch wskaźnika |
| dwa palce | przewijanie w pionie albo w poziomie |
| trzy lub więcej | gest w jednym z czterech kierunków, jeden na dotknięcie |
| stuknięcie 1, 2, 3 palcami | lewy, prawy, środkowy przycisk |
| stuknięcie i ponowny dotyk | przeciąganie |

Czułość to stałe na początku `userspace/gesture/src/lib.rs`:

| Stała | Wartość | Znaczenie |
|---|---|---|
| `PAD_WIDTH_PX` | 1100 | ile pikseli daje przejazd przez cały gładzik |
| `TAP_MS` | 180 | najdłuższe stuknięcie |
| `DRAG_MS` | 250 | czas na ponowny dotyk przy przeciąganiu |
| `SCROLL_STEPS` | 30 | kroków przewijania na wysokość gładzika |
| `SWIPE_FRACTION` | 6 | gest po przejechaniu 1/6 gładzika |

# Diagnostyka

`dmesg | grep ps2d` albo `touchpad ps2`:

| Wpis | Znaczenie |
|---|---|
| `i8042: …` | wynik testu kontrolera |
| `klawiatura tak, mysz z kółkiem` | wykryte urządzenia; przy gładziku jest tu jego nazwa |
| `brak kontrolera i8042` | komputer bez PS/2 |
| `kontroler nie ma portu myszy (aux)` | gładzik jest na I2C albo USB |
| `mysz/gładzik PS/2 nie odpowiada: …` | urządzenie nie potwierdziło resetu |

# Ograniczenia

- Na tty1 ze wskaźnika działa tylko kółko (przewijanie historii). Ruch, przyciski i gesty przyda się dopiero nowej grafice.
- Czułość jest wpisana w kod, bez pliku ustawień.
- Diody Caps Lock i Num Lock nie są sterowane.
- Urządzenie PS/2 podłączone po starcie nie zostanie wykryte.

# Gdzie co zmienić

| Chcę | Plik |
|---|---|
| tablica klawiszy | `src/keyboard.rs`: `PLAIN` i `EXTENDED` |
| nowy rodzaj gładzika | nowy plik obok `synaptics.rs`, wariant `Pointer` w `src/main.rs` |
| gesty i czułość | `userspace/gesture/src/lib.rs` |
