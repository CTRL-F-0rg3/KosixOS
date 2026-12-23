---
title: ttyd, konsole tekstowe
subtitle: Terminal na tty1, klawiatura, logowanie i pseudoterminale tty:.
kicker: Komponent · Konsola
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/ttyd`, biblioteka `userspace/term` |
| Uruchamia | jądro, moduł startowy |
| Uprawnienia | `input` |
| Udostępnia | schemat `tty:` dla programów uruchomionych na konsoli |
| Używa | `vgpu`, `/bin/login`, czcionek wbudowanych w program |
| Ustawienia | `/etc/sys/tty.conf` |

# Jak działa

```text
klawiatura -> jądro -> ttyd (term::keys) -> pseudoterminal -> program
ekran <- vgpu <- ttyd (term::render) <- term::vt <- wyjście programu
```

1. Po starcie czeka na `/etc/sys/tty.conf`, najwyżej 10 sekund. Bez pliku używa wartości domyślnych.
2. Przejmuje konsole tekstowe i mówi jądru, na które wolno przełączać.
3. Pokazuje konsolę `start` i uruchamia na niej program `login`.
4. Gdy program się zakończy, wypisuje kod wyjścia. Dowolny klawisz zaczyna nowe logowanie.

Program na konsoli dostaje zmienne `PATH`, `HOME=/`, `TERM=xterm-256color`, `LANG` i `TTY=/dev/tty<n>`. Resztę ustawia [login](konta.md).

# Ustawienia

`/etc/sys/tty.conf`, linie `klucz=wartość`. Zmiana działa po ponownym uruchomieniu.

| Klucz | Domyślnie | Zakres | Znaczenie |
|---|---|---|---|
| `consoles` | `1` | 1–6 | liczba konsol |
| `start` | `1` | 1–`consoles` | konsola po starcie |
| `graphics` | `false` | `true`, `false` | odblokowuje konsolę 7 dla kompozytora |
| `font_size` | `16` | 8–64 | wysokość pisma w pikselach |
| `login` | `/bin/login` | ścieżka | program na konsoli |

Wartość spoza zakresu jest przycinana, a nieznany klucz pomijany.

# Klawisze

| Klawisz | Działanie |
|---|---|
| Alt+F1…F6 | inna konsola, jeśli jest włączona |
| Ctrl+Alt+F1…F7 | to samo, także z konsoli graficznej |
| Shift+PageUp, Shift+PageDown | przewijanie o ekran |
| kółko myszy | przewijanie o 3 linie |
| Ctrl+C, Ctrl+\ | przerwanie programu |
| Ctrl+D na pustej linii | koniec danych |

# Biblioteka term

| Moduł | Zadanie |
|---|---|
| `keys` | kody klawiszy na znaki, polski układ, powtarzanie |
| `vt` | sekwencje sterujące terminala, siatka znaków, historia |
| `render` | rysowanie siatki; kolory są w stałych `ANSI`, `BACKGROUND`, `FOREGROUND` |
| `pty` | pseudoterminale jako schemat: edycja linii, `termios`, sygnały |

Rysowanie używa starego Vise z `userspace/archiwe/vise`. Dopóki tty1 nie przejdzie na nowe Vise, tego katalogu nie wolno usunąć.

# Diagnostyka

| Wpis | Znaczenie |
|---|---|
| `[ttyd] konsole: 1, start: tty1, 160x42` | działa; ostatnie liczby to kolumny i wiersze |
| `[ttyd] brak uprawnień do konsol` | brak `caps=input` w konfiguracji bootloadera |
| `[ttyd] nie można utworzyć schematu tty` | nazwa `tty` jest zajęta |
| `ttyd: nie znaleziono …` na ekranie | zła ścieżka `login` |

# Ograniczenia

- Historia i zawartość konsoli giną, gdy `ttyd` się zakończy.
- Program nie dostaje sygnału o zmianie rozmiaru, bo rozmiar konsoli jest stały.
- W zwykłym trybie linii (na przykład `cat > plik`) Backspace usuwa tylko ostatni bajt dwubajtowej litery, więc po skasowaniu „ł” w linii zostaje jeden błędny bajt. Wynika to z funkcji `erase` w `term/src/pty.rs`. Kosh ma własną edycję linii.
- Wyjście programu ponad 256 KiB, którego terminal nie zdążył odebrać, jest gubione.

# Gdzie co zmienić

| Chcę | Plik |
|---|---|
| nowy klucz w `tty.conf` | `ttyd/src/config.rs` |
| skróty klawiszowe terminala | `ttyd/src/main.rs`, funkcja `key` |
| zachowanie po zakończeniu sesji | `ttyd/src/console.rs`, funkcja `poll` |
| kolory | `term/src/render.rs` |
