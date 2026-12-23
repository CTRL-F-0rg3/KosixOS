---
title: sysd, stan systemu i sterowniki
subtitle: Uruchamia sterowniki sprzętu i podaje informacje o systemie w schemacie sys:.
kicker: Komponent · System
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/sysd` |
| Uruchamia | jądro, moduł startowy |
| Uprawnienia | `power`, `dev` |
| Udostępnia | schemat `sys:` |
| Ustawienia | `/etc/sys/drivers.conf`, `/etc/hostname` |

# Sterowniki na żądanie

Po pojawieniu się systemu plików `sysd` czyta `/etc/sys/drivers.conf` i dla każdej linii szuka pasującego urządzenia PCI. Gdy je znajdzie, uruchamia `/usr/lib/drivers/<nazwa>`. Sterownik dostaje tylko wymienione uprawnienia, a w argumentach adresy urządzeń (`00:02.0`).

```text
# nazwa       uprawnienia  urządzenia
intel-gen12   dev          8086:9a??/03 8086:46??/03
soundd        dev          *:*/0403
moj-demon     dev          always
```

| Zapis | Znaczenie |
|---|---|
| `8086:9a49` | dokładny producent i urządzenie, szesnastkowo |
| `?` | dowolna cyfra |
| `*` | dowolny identyfikator |
| `/03` | klasa PCI |
| `/0403` | klasa i podklasa |
| `always` | uruchom bez szukania sprzętu |

Uprawnienia rozdziela przecinek: `dev,input`. `sysd` ma tylko `power` i `dev`, więc innych przekazać nie może i taki sterownik się nie uruchomi.

Gdy pliku nie ma, używana jest kopia wbudowana w program podczas budowania.

```sh
cat sys:/drivers     # działa, pid 21, 00:02.0 | nieuruchomiony (brak sprzętu) | błąd: …
```

# Pliki schematu sys:

| Plik | Zawartość | Zapis |
|---|---|---|
| `version` | nazwa systemu | |
| `uptime` | czas od startu | |
| `memory` | `razem`, `wolne`, `zajete` w bajtach | |
| `proc` | PID, PPID, UID, stan, uprawnienia, nazwa | |
| `devices` | urządzenia PCI: adres, identyfikator, klasa, przerwanie | |
| `usb` | urządzenia USB i sterownik | |
| `drivers` | stan sterowników | |
| `schemes` | działające schematy | |
| `hostname` | nazwa komputera | root; zapisuje też `/etc/hostname` |
| `power` | lista poleceń | `poweroff` albo `reboot` |
| `null`, `zero`, `random` | jak `/dev/null` i pozostałe | |

Przed wyłączeniem `sysd` prosi wszystkie schematy o zapisanie danych na dysk.

# Program power

`/usr/bin/power` jest w tym samym katalogu (`src/bin/power.rs`), ale rozmawia prosto z jądrem. Opis: [power](power.md).

# Diagnostyka

| Objaw | Co sprawdzić |
|---|---|
| sterownik się nie uruchomił | `cat sys:/drivers`, potem `cat sys:/devices` i porównanie z wzorem |
| `błąd: brak /usr/lib/drivers/…` | program nie jest na liście `hw_drivers` w `justfile` |
| `zakończył się` | powód jest w `dmesg` |

# Ograniczenia

- **`sys:/random` nie nadaje się do kryptografii.** To prosty generator, którego początek zależy tylko od czasu startu. Korzystają z niego sole haseł i identyfikatory dysków, a także programy przez `/dev/random`.
- **Wyłączyć komputer może każdy.** Zapis do `sys:/power` nie sprawdza użytkownika.
- Sterowniki są dobierane raz, przy starcie, i tylko dla PCI. Sterownik, który się zakończy, nie jest uruchamiany ponownie.
- `version` podaje stały tekst. Prawdziwy numer wersji jest w `/etc/kosix-version`.

# Gdzie co zmienić

| Chcę | Plik |
|---|---|
| nowy plik w `sys:` | `src/main.rs`: `ENTRIES` i `content` |
| zasady dobierania sterowników | `src/drivers.rs` |
| nowy sterownik w obrazie | `rootfs/etc/sys/drivers.conf` i `hw_drivers` w `justfile` |
