---
title: autostart
subtitle: Uruchamia wybrane programy po zalogowaniu. Napisany w xore, ustawiany plikiem JSON.
kicker: Komponent · System
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/xore/autostart` |
| Uruchamia | `login`, bo jest wpisany w `/etc/sys/session` |
| Uprawnienia | użytkownika, który się zalogował |
| Ustawienia | `~/.config/kosix/autostart.json`, a bez niego `/etc/sys/autostart.json` |
| Logi | `~/.cache/autostart/<nazwa>.log` |

# Codzienne użycie

```sh
autostart add serwer /home/kosix/bin/serwer --port 8080
autostart list
autostart disable serwer
autostart enable serwer
autostart remove serwer
autostart check
```

Zmiany działają od następnego zalogowania. Pierwsza zmiana tworzy plik osobisty na podstawie systemowego.

> **Uwaga:** plik osobisty zastępuje systemowy w całości, listy nie są łączone.

# Plik

```json
{
  "log_dir": "~/.cache/autostart",
  "defaults": { "output": "log", "restart": "never" },
  "apps": [
    {
      "name": "serwer",
      "exec": "/home/kosix/bin/serwer",
      "args": ["--port", "8080"],
      "env": { "TRYB": "test" },
      "delay_ms": 2000,
      "restart": "on-failure"
    }
  ]
}
```

| Pole | Domyślnie | Znaczenie |
|---|---|---|
| `exec` | wymagane | ścieżka albo nazwa z `PATH` |
| `name` | `exec` | nazwa, musi być jedyna |
| `args`, `env` | puste | argumenty i zmienne |
| `workdir` | `~` | katalog startowy |
| `enabled` | `true` | czy uruchamiać |
| `delay_ms` | 0 | opóźnienie |
| `restart` | `never` | `never`, `on-failure`, `always` |
| `restart_delay_ms` | 1000 | przerwa przed ponownym startem |
| `max_restarts` | 5 | ile razy ponawiać |
| `output` | `log` | `log`, `terminal`, `none` |

Pola z `defaults` obowiązują wszystkie wpisy, które ich nie podają. Nie dotyczy to `name`, `exec`, `args` i `env`.

# Jak działa

```text
login --> /etc/sys/session --> autostart run --> twoje programy
  |
  +--> kosh
```

`autostart run` pilnuje programów, dopóki któryś działa albo czeka na start. Potem się kończy. Przy wylogowaniu `login` kończy go razem z programami.

| Plik | Zadanie |
|---|---|
| `main.xore` | wybór polecenia |
| `settings.xro` | odczyt i zapis pliku, sprawdzenie całości |
| `app.xro` | jeden wpis i jego wartości domyślne |
| `supervisor.xro` | opóźnienia, ponowne starty, limity |
| `process.xro` | `fork`, `exec`, logi; jedyne miejsce z funkcjami C |
| `commands.xro` | `add`, `remove`, `list`, `check` |

# Nowe pole wpisu

1. Dodaj pole do `struct App` w `app.xro` i odczytaj je w `read` funkcją `text` albo `number`.
2. Użyj go tam, gdzie działa: zwykle `process.xro` albo `supervisor.xro`.
3. Dopisz wartość domyślną do `rootfs/etc/sys/autostart.json` i opis do `rootfs/usr/share/man/autostart.txt`.
4. Zbuduj: `just xore`.

# Diagnostyka

| Objaw | Co sprawdzić |
|---|---|
| program nie wystartował | `autostart check`, potem plik logu |
| `nie można uruchomić` | ścieżka w `exec` i prawo wykonywania |
| nic się nie uruchamia | czy `/etc/sys/session` ma linię `/usr/bin/autostart run` |
| błąd z numerem linii | składnia JSON w podanym pliku |

# Ograniczenia

- Błąd w jednym wpisie zatrzymuje całą listę. Po ręcznej edycji uruchom `autostart check`.
- Log jest nadpisywany przy każdym starcie programu, także ponownym.
- Pole o złym typie, na przykład `"delay_ms": "2000"`, jest pomijane bez ostrzeżenia.
- Kolejność startu ustalisz tylko przez `delay_ms`. Nie ma zależności między programami.
