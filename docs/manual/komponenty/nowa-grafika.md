---
title: Nowa grafika
subtitle: Jak dzielą się pracą Vise, Diamond, Titanus DE, amber-draw i xore-apps, co jest gotowe i od czego zacząć pisanie.
kicker: Komponent · Grafika
---

# Stan

| Repozytorium | Rola | Stan |
|---|---|---|
| [workshop-gate](../workshop-gate.md) | droga gotowej klatki na ekran | działa |
| [Vise](../vise.md) | rysuje zawartość jednego okna | shadery działają, tekstu i obrazów jeszcze nie ma |
| `diamond` | decyduje, gdzie są okna i które jest aktywne | struktura |
| `amber-draw` | składa okna i rysuje cały ekran | struktura |
| `titanus-de` | wygląd: pasek, dok, motyw, ramki | struktura |
| `xore-apps` | aplikacje i ich wspólna biblioteka | struktura |

„Struktura” znaczy, że każdy plik ma na górze opis swojej roli, a kodu nie ma. Wszystkie są submodułami w `userspace/`.

# Kto za co odpowiada

```text
aplikacja (xore-apps)
   |  rysuje okno przez Vise
   v
bufor okna w pamięci współdzielonej -----------+
                                               v
Diamond -- scena: gdzie, w jakiej kolejności -> amber-draw -> workshop-gate -> vgpu -> ekran
   ^                                           ^
   |  reguły okien                             |  wygląd ramek i cieni
   +------------- Titanus DE ------------------+
```

| Pytanie | Odpowiada |
|---|---|
| Co jest w oknie? | aplikacja i Vise |
| Gdzie jest okno, czy jest aktywne, czy wolno je zamknąć? | Diamond |
| Jaki kolor ma ramka, gdzie jest pasek? | Titanus DE |
| Jak wygląda piksel na ekranie? | amber-draw |
| Jak piksel trafia na monitor? | workshop-gate i vgpu |

Gdy nie wiesz, gdzie coś napisać, zadaj to pytanie. Cień okna: jak duży, mówi Titanus DE, a rysuje go amber-draw. Przeciąganie okna: Diamond liczy położenie, amber-draw je pokazuje.

# Granice w kodzie

Każda część zna sąsiada tylko w jednym pliku. Zmiana protokołu to zmiana dwóch plików, po jednym z każdej strony.

| Połączenie | Pliki |
|---|---|
| amber-draw do workshop-gate | `amber-draw/output/gate.xro` |
| Diamond do amber-draw | `diamond/output/amber.xro`, `amber-draw/protocol/` |
| Titanus DE do Diamond | `titanus-de/compositor/client.xro`, `diamond/protocol/` |
| Vise do workshop-gate | `vise/lib/vise/target/gate.xro` |

Szkic wiadomości amber-draw jest w `userspace/amber-draw/docs/protokol.md`, a droga klatki w `docs/architektura.md` obok.

# Ustawienia

| Plik | Co ustawia |
|---|---|
| `amber-draw/config/amber.json` | limit klatek, efekty, wskaźnik, kto może zmieniać scenę |
| `diamond/config/diamond.json` | protokoły, skróty, reguły okien |
| `titanus-de/config/titanus.json` | które moduły i gdzie, motyw |
| `titanus-de/config/themes/` | kolory, promienie, czcionki |
| `vise/config/vise.json` | czcionki, limity (jeszcze nieczytane) |

# Od czego zacząć

Kolejność, w której każdy krok da się zobaczyć na ekranie:

1. **`kosix::ipc`: strona serwera.** Bez niej żaden program w xore nie przyjmie połączenia. Szczegóły: [biblioteki xore](biblioteki-xore.md).
2. **amber-draw, `output/gate` i `render/frame`:** jednolite tło z `amber.json`.
3. **amber-draw, `scene` i `render/compose`:** dwa prostokąty wpisane w test, jeden na drugim.
4. **amber-draw, `transport` i `protocol`:** ten sam obraz, ale scenę przysyła osobny program.
5. **Diamond, `transport`, `state` i `output/amber`:** okno, które da się przesunąć.
6. **Vise do bufora okna**, potem pierwsza aplikacja.
7. **Titanus DE:** pasek, a dalej reszta.

Kroki 2 i 3 można testować na Linuksie na backendzie `memory` z workshop-gate.

# Na co uważać

| Fakt | Skutek |
|---|---|
| proces mapuje najwyżej 32 obszary pamięci współdzielonej | amber-draw pokaże około 30 buforów naraz; przy dwóch na okno to 15 okien. Limit `PROC_SHM_MAX` jest w jądrze |
| nazwa punktu końcowego ma do 16 znaków | `amber-draw` się mieści |
| wiadomość ma 6 liczb po 64 bity | teksty i listy przesyłaj pamięcią współdzieloną |
| każdy proces może mapować cudzy obszar | na razie okna nie są przed sobą chronione |
| `Shm::map` nie sprawdza rozmiaru | `transport/shared_memory` musi sprawdzić bufor klienta, inaczej jeden zły program zamknie cały ekran |
| klawiaturę i mysz czyta tylko program z uprawnieniem `input` | Diamond musi je dostać przy starcie systemu, patrz niżej |
| GPU tylko kopiuje | mieszanie i cienie liczy procesor, więc rysuj tylko zmienione prostokąty |

Dwa ostatnie braki w jądrze (właściciel pamięci i sprawdzanie rozmiaru) opisuje [jądro](jadro.md).

# Budowanie

Program z `main` dopisz do `xore_projects` w `justfile`:

```sh
just xore                      # programy w xore
just run                       # obraz i QEMU
```

Pulpit będzie działał na konsoli 7, a tty1 zostaje do dyspozycji (Alt+F1).

# Uruchamianie

| Program | Skąd | Dlaczego |
|---|---|---|
| Diamond | moduł startowy w `limine.conf` z `caps=input` | programy użytkownika nie mają żadnych uprawnień, a `sysd` może przekazać tylko `power` i `dev` |
| amber-draw | [autostart](autostart.md) albo moduł startowy | rozmawia z `vgpu`, więc uprawnień nie potrzebuje |
| Titanus DE, aplikacje | [autostart](autostart.md) | zwykłe programy użytkownika |

Tak samo działał stary kompozytor `loom`. Moduł startowy dodajesz w trzech miejscach: `module_path` i `module_string` w `limine.conf`, kopiowanie pliku do `build/<nazwa>.elf` w `justfile` i kopiowanie do obrazu w `boot/justfile`. Moduł rusza przed systemem plików, więc przed odczytem ustawień musi na niego poczekać. Działa też jako root, dlatego dane od klientów trzeba w nim sprawdzać szczególnie starannie.

# Praca z submodułami

```sh
just submodules                          # pobierz wszystkie
cd userspace/amber-draw && git switch main
git commit -am "scene" && git push       # commit w repo części
cd ../.. && git add userspace/amber-draw # nowy wskaźnik w KosixOS
```

Najpierw wypchnij submoduł, potem KosixOS. Inaczej KosixOS wskaże commit, którego nikt nie pobierze.
