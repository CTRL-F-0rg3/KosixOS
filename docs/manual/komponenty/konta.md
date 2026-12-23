---
title: Konta i logowanie
subtitle: Biblioteka accounts oraz programy login, su, sudo, passwd, useradd, userdel, usermod, groupadd i id.
kicker: Komponent · Konta
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/accounts` (biblioteka i programy w `src/bin`) |
| Gdzie w systemie | `/bin/login`, `/bin/su`, reszta w `/usr/bin` |
| Pliki | `/etc/passwd`, `/etc/group`, `/etc/shadow`, `/etc/skel` |
| Powiązane | [authd](authd.md), [ttyd](ttyd.md), [autostart](autostart.md) |

Konta w świeżym obrazie: `root` z hasłem `root` i `kosix` z hasłem `kosix`. `kosix` należy do `wheel`, więc może używać `sudo`. **Zmień te hasła na komputerze, z którego korzystasz naprawdę.**

# Programy

| Polecenie | Działanie | Kto |
|---|---|---|
| `su [-] [nazwa] [-c polecenie]` | powłoka lub polecenie jako inny użytkownik; `-` ustawia też jego środowisko | hasło tamtego konta |
| `sudo polecenie …` | polecenie jako root | `wheel`, własne hasło |
| `sudo -i` | powłoka roota | `wheel`, własne hasło |
| `passwd [nazwa]` | zmiana hasła | własne konto; root dowolne |
| `useradd [-a] [-c "Imię"] nazwa` | nowe konto; `-a` to administrator | root |
| `userdel [-r] nazwa` | usuwa konto; `-r` także katalog domowy | root |
| `usermod -a nazwa` | nadaje prawa administratora | root |
| `usermod -A nazwa` | odbiera prawa administratora | root |
| `usermod -G grupa nazwa` | dopisuje do grupy | root |
| `groupadd nazwa` | nowa grupa | root |
| `id [nazwa]` | uid, gid i grupy | każdy |

> **Uwaga:** `userdel -r` od razu kasuje katalog domowy i nie pyta o potwierdzenie.

`sudo` bez pasującego programu przekazuje całą linię do kosh, więc działają też polecenia wbudowane: `sudo ls /root`.

# Sesja

Program `login` uruchamia [ttyd](ttyd.md). Są trzy próby, a po złym haśle 800 ms przerwy. Po zalogowaniu:

1. proces dostaje uid, gid i grupy użytkownika,
2. powstaje środowisko: `PATH`, `HOME`, `PWD`, `USER`, `LOGNAME`, `SHELL`, `LANG`, `TERM`,
3. w tle startują programy z pliku `session`, domyślnie `/usr/bin/autostart run`,
4. uruchamia się powłoka z `/etc/passwd`,
5. po wyjściu z powłoki kończone są programy z punktu 3 i ich procesy potomne.

Plik `session` ma jedno polecenie w linii, z pełną ścieżką i argumentami rozdzielonymi spacją. `~/.config/kosix/session` zastępuje `/etc/sys/session`. Cudzysłowy nie działają, więc do czegoś bardziej złożonego użyj [autostartu](autostart.md).

To jest też miejsce na uruchomienie Diamond i amber-draw: jako programy z `session` będą działać z prawami użytkownika i znikną przy wylogowaniu.

# Pliki kont

```text
/etc/passwd   nazwa:x:uid:gid:pełna nazwa:katalog domowy:powłoka
/etc/group    nazwa:x:gid:członek,członek
/etc/shadow   nazwa:$pbkdf2-sha256$30000$sól$skrót
```

- Nazwa: małe litery, cyfry, `_` i `-`, do 31 znaków, na początku litera albo `_`.
- Nowe konta dostają pierwszy wolny numer od 1000 i grupę o tej samej nazwie.
- `!` na początku skrótu blokuje logowanie hasłem.
- Katalog domowy powstaje z `/etc/skel` i ma prawa `0700`.

Pliki są zapisywane przez kopię `.new` i zmianę nazwy, więc przerwany zapis nie zostawia uciętego pliku.

# Biblioteka

```rust
let me = accounts::current();              // Option<User>
let admin = me.is_some_and(|u| u.is_admin());
```

| Moduł | Zawartość |
|---|---|
| główny | odczyt i zapis kont, skróty haseł, prawa w stylu `rwxr-x---` |
| `auth` | żądania do `authd` |
| `session` | pytanie o hasło, uruchamianie programu na pierwszym planie, programy w tle |

API: [accounts](api:system/accounts/index.html).

# Ograniczenia

- Dodanie konta zmienia trzy pliki po kolei. Przerwanie w połowie może zostawić konto bez hasła do logowania.
- Dwie zmiany kont naraz mogą się nadpisać, bo pliki nie są blokowane.
- Nie ma wygasania haseł ani limitów na użytkownika.
- Sól hasła pochodzi z `sys:/random`, którego jakość opisuje [sysd](sysd.md#ograniczenia).
