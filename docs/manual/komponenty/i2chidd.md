---
title: i2chidd, gładziki I2C
subtitle: Gładziki i inne urządzenia HID na magistrali I2C w laptopach oraz program touchpad do diagnostyki.
kicker: Komponent · Wejście
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/i2chidd`, program `touchpad` w `src/bin/touchpad.rs` |
| Uruchamia | [sysd](sysd.md), gdy jest kontroler I2C Intela (`8086:*/0c80`) |
| Uprawnienia | `dev` |
| Udostępnia | schemat `i2c:` |
| Ustawienia | brak trwałych, tryb i prędkość zmienia się poleceniem |

# Jak działa

1. Znajduje kontrolery I2C (DesignWare) na PCI i w ACPI.
2. Zbiera adresy urządzeń z tablic ACPI i dodaje 12 typowych adresów gładzików.
3. Pod każdym adresem szuka opisu HID w rejestrach `0x20`, `0x01` i `0x00`.
4. Czyta opis raportów i przełącza gładzik w tryb wielodotyku.
5. Odpytuje urządzenie i podaje pozycje palców bibliotece [gesture](ps2d.md).

System nie ma interpretera AML, dlatego urządzenie jest wyszukiwane, a przerwanie nieużywane. Odpytywanie jest co 2 ms podczas używania, potem co 10 ms, a po 5 sekundach spokoju co 25 ms.

Gdy nic nie znajdzie, próbuje jeszcze pięć razy, co 5 sekund.

# Program touchpad

| Polecenie | Pokazuje |
|---|---|
| `touchpad` | stan i podpowiedź, co sprawdzić |
| `touchpad report` | pełny raport, strona po stronie |
| `touchpad log 40` | ostatnie wpisy sterownika |
| `touchpad watch` | palce i zdarzenia na żywo |
| `touchpad raw` | surowe raporty na żywo |
| `touchpad acpi`, `buses`, `lspci` | co znaleziono w komputerze |
| `touchpad ps2` | co zgłosił [ps2d](ps2d.md) |

Polecenia, które działają na sprzęt, wymagają roota albo grupy `wheel`:

| Polecenie | Działanie |
|---|---|
| `touchpad scan` | wszystkie odpowiadające adresy |
| `touchpad rescan` | szukaj od nowa |
| `touchpad mode auto\|touch\|mouse` | wymuś tryb, działa po `rescan` |
| `touchpad speed fw\|400` | prędkość magistrali: z firmware albo w kHz |
| `touchpad pause`, `resume` | wstrzymaj, wznów |
| `touchpad probe`, `read`, `recv`, `send` | ręczna rozmowa z urządzeniem |

Składnię ostatnich opisuje `touchpad ctl`.

> **Uwaga:** `send` wysyła dowolne bajty do urządzenia. Na magistrali I2C bywają też inne układy laptopa, więc wysyłaj tylko pod znany adres.

# Gładzik nie działa

1. `touchpad`: czytaj linie zaczynające się od `!`.
2. „sterownik i2chidd nie działa”: sprawdź `cat sys:/drivers`. Bez kontrolera Intela sterownik się nie uruchamia.
3. Kontroler jest, urządzenia nie ma: `touchpad scan`, potem `touchpad speed 100` i `touchpad rescan`.
4. Urządzenie jest, wskaźnik stoi: `touchpad raw` i dotknij gładzika. Gdy raporty przychodzą, spróbuj `touchpad mode mouse` i `rescan`.

# Laptopy AMD

Sterownik umie obsłużyć kontrolery AMD opisane w ACPI, ale `sysd` go tam nie uruchomi, bo wzór w `drivers.conf` pasuje tylko do Intela. Żeby spróbować, zmień linię na:

```text
i2chidd   dev   always
```

# Ograniczenia

- Odpytywanie zużywa trochę procesora także wtedy, gdy nikt nie dotyka gładzika.
- Tryb i prędkość wracają do domyślnych po restarcie.
- QEMU nie ma takiego urządzenia. Zdarzenie gestu można wysłać bez gładzika: `echo "gesture left" > i2c:/ctl`, o ile sterownik działa.

# Gdzie co zmienić

| Chcę | Plik |
|---|---|
| lista typowych adresów | `src/main.rs`: `COMMON_ADDRS` |
| kontroler I2C i czasy | `src/dw.rs` |
| szukanie w ACPI | `src/acpi.rs` |
| rozumienie raportów | `src/hid.rs`, `src/touch.rs` |
| polecenia `i2c:/ctl` | `src/debug.rs` |
