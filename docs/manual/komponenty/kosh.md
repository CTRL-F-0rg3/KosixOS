---
title: kosh, powłoka
subtitle: Powłoka systemu, także jako /bin/sh. Składnia, polecenia wbudowane, skrypty, różnice względem bash i interpreter Lua.
kicker: Komponent · Powłoka
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/kosh`, Lua w `userspace/luaconf` |
| Uruchamia | `login` po zalogowaniu |
| W systemie | `/bin/kosh` i `/bin/sh` (ten sam program) |
| Ustawienia | `~/.koshrc`, zmienne środowiska |

```sh
kosh                 # interaktywnie
kosh skrypt.sh       # skrypt
kosh -c "ls; pwd"    # jedno polecenie
```

# Składnia

| Zapis | Działanie |
|---|---|
| `a ; b` | po kolei |
| `a && b`, `a \|\| b` | b po sukcesie, b po błędzie |
| `a \| b` | wynik a jako wejście b |
| `a &` | w tle |
| `> plik`, `>> plik` | wynik do pliku, dopisz do pliku |
| `2> plik`, `2>> plik`, `2>&1` | błędy |
| `< plik` | wejście z pliku |
| `$NAZWA`, `${NAZWA}`, `$?`, `$$` | zmienna, kod ostatniego polecenia, PID powłoki |
| `NAZWA=x polecenie` | zmienna tylko dla polecenia |
| `~` | katalog domowy |
| `'…'`, `"…"`, `\` | cytowanie; w `"…"` działają zmienne |
| `# …` | komentarz |

Ścieżka może mieć schemat: `cat sys:/memory`, `ls boot:/`.

# Czego nie ma

- **Wzorców `*` i `?`.** `rm *.txt` szuka pliku o nazwie `*.txt`.
- `if`, `for`, `while`, `case`, funkcji i podstawiania `$(…)`. Do skryptów z logiką użyj Lua, xore albo innego języka.
- Parametrów skryptu: `$1` i `$@` są puste.
- `fg`, `bg` i zatrzymywania Ctrl+Z. Historia znika po zamknięciu powłoki.
- `NAZWA=x` ustawia od razu zmienną środowiska, widoczną dla programów. `export` robi to samo.

Zmienne są podstawiane dla całego wiersza przed jego wykonaniem. `A=1; echo $A` wypisze poprzednią wartość, a w osobnych wierszach zadziała dobrze. To samo dotyczy `cd /tmp; echo $PWD` i `false; echo $?`.

> **Uwaga:** potok działa inaczej niż w bash. Polecenia wykonują się **jedno po drugim**, a dane przechodzą przez plik w `/tmp`. `a | b` uruchomi `b` dopiero, gdy `a` się skończy. Program, który nie kończy pracy, zatrzyma potok, a duży wynik zajmie miejsce na dysku.

# Klawisze

| Klawisz | Działanie |
|---|---|
| Tab, Tab Tab | uzupełnij, pokaż możliwości |
| góra, dół | historia |
| Ctrl+A, Ctrl+E, Home, End | początek, koniec wiersza |
| Ctrl+strzałki | słowo w lewo, w prawo |
| Ctrl+W, Ctrl+U, Ctrl+K | usuń słowo, do początku, do końca |
| Ctrl+L, Ctrl+C, Ctrl+D | wyczyść ekran, porzuć wiersz, wyjdź |

# Polecenia wbudowane

| Grupa | Polecenia |
|---|---|
| pliki | `ls -la`, `cat`, `head`, `tail`, `wc`, `grep -inv`, `touch`, `mkdir -p`, `rm -rf`, `rmdir`, `cp -r`, `mv`, `stat`, `chmod -R`, `chown -R` |
| system | `ps`, `kill`, `free`, `df`, `uptime`, `uname -a`, `date`, `hostname`, `dmesg`, `schemes`, `sync`, `sleep`, `neofetch` |
| procesor | `sched`, `renice`, `chrt` |
| sieć | `ip`, `ifconfig`, `ping`, `arp` |
| powłoka | `cd`, `pwd`, `echo -n`, `export`, `unset`, `env`, `history`, `which`, `source`, `clear`, `exit`, `logout`, `lua`, `man`, `help` |
| zasilanie | `poweroff`, `shutdown`, `reboot` |

Polecenie wbudowane ma pierwszeństwo przed programem o tej samej nazwie. Wyjątkiem jest `lua`.

Różnice, które mogą zaskoczyć:

| Polecenie | Uwaga |
|---|---|
| `grep` | szuka zwykłego tekstu, nie wyrażeń regularnych |
| `kill -9`, `kill -2` | każdy sygnał kończy proces od razu |
| `touch` | tworzy plik, ale nie zmienia daty istniejącego |
| `rmdir` | działa jak `rm`, także na plikach |
| `date`, `ls -l` | czas UTC, chyba że ustawisz `TZ_OFFSET` w minutach |
| `arp` | zawsze błąd, [netd](netd.md) nie ma tego pliku |
| `open`, `theme`, `accent`, `tiling`, `lock`, `notify` | dotyczą starego pulpitu; dziś zgłaszają, że grafika nie jest dostępna |

`rm` odmawia usunięcia `/`, `/home` i katalogu głównego schematu.

# Ustawienia

`~/.koshrc` to zwykłe polecenia wykonywane przy starcie:

```sh
export PATH=/home/kosix/bin:/bin:/usr/bin
export TZ_OFFSET=60
```

Domyślna zmienna `PATH` to `/bin:/usr/bin`. Aliasów nie ma.

# Uruchamianie programów

1. `kosh` szuka polecenia na liście wbudowanych, potem w `PATH`.
2. Plik z `#!` uruchamia podany interpreter. `sh` i `kosh` wykonuje sama powłoka, w tym samym procesie, więc `cd` w takim skrypcie zmienia katalog powłoki.
3. Program dynamiczny uruchamia przez wskazany w nim program ładujący.
4. Plik, który nie jest programem, traktuje jak skrypt.

Kody błędów: 127 nie znaleziono, 126 nie da się uruchomić, 128 + n koniec przez sygnał n.

# Lua

W obrazie jest pełny program `lua` z portów i to on się uruchamia:

```sh
lua -e 'print(string.format("%d MiB", 4096))'
```

Gdy go nie ma, polecenie `lua` przejmuje `luaconf`, mały interpreter do ustawień. Wtedy podajesz samo wyrażenie: `lua 2 + 2`. Zmienne zostają do końca sesji.

W `luaconf` są tabele, funkcje, pętle i część bibliotek `math`, `string` i `table`. Nie ma plików, `goto`, metatabel, korutyn ani wzorców w `string.find`. Skrypt kończy się błędem po 20 milionach kroków.

We własnym programie:

```rust
let mut lua = luaconf::Lua::new();
lua.exec("rozmiar = 12 * 2")?;
let value = lua.global("rozmiar");
```

# Ograniczenia

- Skrypty są wykonywane wiersz po wierszu. Polecenia nie można przenieść do następnego wiersza.
- Wiersz dłuższy niż ekran jest przy edycji rysowany kilka razy.
- `ps` pokazuje zakończony `autostart` jako `zombie` do wylogowania. To nie błąd powłoki: `login` odbiera go dopiero na końcu.
- W potoku kod wyniku pochodzi od ostatniego polecenia.

# Gdzie co zmienić

| Chcę | Plik |
|---|---|
| nowe polecenie wbudowane | `src/cmds.rs`: `NAMES`, `HELP` i `builtin` |
| składnia | `src/parse.rs` |
| potoki, uruchamianie, znak zachęty | `src/main.rs` |
| klawisze i historia | `src/line.rs` |
| `chmod`, `chown`, `ps` | `src/perm.rs` |
| Lua | `userspace/luaconf/src/stdlib.rs` |
