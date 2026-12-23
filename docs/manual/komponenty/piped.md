---
title: piped, potoki i gniazda lokalne
subtitle: Łączy programy potokami i gniazdami AF_UNIX.
kicker: Komponent · System
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/piped` |
| Uruchamia | jądro, moduł startowy |
| Uprawnienia | brak |
| Udostępnia | schemat `pipe:` |
| Używają | `pipe()`, `socketpair()` i gniazda `AF_UNIX` w musl i Rust std |
| Ustawienia | brak |

# Potoki

Potoki tworzą programy przez `pipe()`. Powłoka [kosh](kosh.md) ich nie używa: łączy polecenia plikami w `/tmp`.

Potok to bufor 64 KiB z końcem do czytania i końcem do pisania.

| Ścieżka | Co otwiera |
|---|---|
| `pipe:/new` | nowy potok, koniec do czytania |
| `pipe:/<n>/write` | koniec do pisania potoku `n` |
| `pipe:/<n>/read` | koniec do czytania potoku `n` |
| `pipe:/pair` | nowa para połączonych gniazd |
| `pipe:/<n>/peer` | drugi koniec pary |
| `pipe:/socket` | nowe gniazdo `AF_UNIX` bez nazwy |
| `pipe:/<n>/accepted` | przyjęte połączenie |

Numer `n` zwraca wywołanie `0x5049` na otwartym potoku. Programy w C i w Rust std nie widzą tych ścieżek, bo ukrywa je musl (`ports/musl/overlay`).

Zasady są takie jak w Unixie:

- czytanie z pustego potoku czeka, a gdy nie ma już piszących, zwraca 0;
- pisanie do pełnego potoku czeka;
- pisanie, gdy nikt nie czyta, zwraca błąd „przerwany potok”.

# Gniazda AF_UNIX

| Wywołanie | Numer | Działanie |
|---|---|---|
| nadaj nazwę | `0x5501` | gniazdo zaczyna słuchać pod nazwą |
| słuchaj | `0x5502` | potwierdza, że gniazdo ma nazwę |
| przyjmij | `0x5503` | czeka na połączenie i zwraca jego numer |
| połącz | `0x5504` | łączy się z nazwą |
| wyślij wiadomość | `0x5505` | dane razem z otwartymi plikami |
| odbierz wiadomość | `0x5506` | jak wyżej, w drugą stronę |
| czekaj na gotowość | `0x4B50` | `poll()` |

Przekazywanie otwartych plików (`SCM_RIGHTS`) działa: `piped` przenosi żetony, a same pliki trzyma jądro (`SYS_FD_PASS`).

# Jak działa w środku

Jeden wątek odbiera żądanie i dopisuje je do listy czekających. Po każdym żądaniu przegląda listę, aż nic więcej nie da się zakończyć. Dzięki temu powolny program nie blokuje pozostałych.

| Plik | Zadanie |
|---|---|
| `src/main.rs` | żądania, gniazda, lista czekających |
| `src/pipe.rs` | bufor jednego potoku i przyczepione pliki |

# Ograniczenia

- **Nie ma sprawdzania właściciela.** Program, który zna albo zgadnie numer potoku, może otworzyć `pipe:/<n>/read` i czytać cudze dane. Numery rosną po kolei. Nie przesyłaj tędy sekretów między użytkownikami.
- Nazwy gniazd `AF_UNIX` żyją tylko w `piped`. Nie ma ich w systemie plików, więc prawa do pliku ich nie chronią.
- `poll()` z limitem czasu budzi `piped` co 1 ms.
- Obsługiwane są tylko gniazda strumieniowe.

# Testy

`test-pipes`, `test-fork` i `unixtest` w systemie. Źródła są w `userspace/c/tests`.
