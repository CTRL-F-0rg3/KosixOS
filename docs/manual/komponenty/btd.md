---
title: btd, Bluetooth
subtitle: Uruchamia adapter i wyszukuje urządzenia w pobliżu. Parowania jeszcze nie ma.
kicker: Komponent · Sieć
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/btd` |
| Uruchamia | jądro, moduł startowy |
| Uprawnienia | `dev` |
| Udostępnia | schemat `bt:` |
| Używa | sterownika `btusb` w jądrze |
| Ustawienia | brak |

# Użycie

```sh
cat bt:/status
echo scan > bt:/ctl
cat bt:/devices
echo stop > bt:/ctl
```

| Plik | Zawartość |
|---|---|
| `bt:/status` | `adapter`, `address`, `state`, `scanning`, `manufacturer`, `hci`; po jednym w wierszu |
| `bt:/devices` | adres, `le` albo `bredr`, siła sygnału, rodzaj, nazwa; rozdzielone tabulatorem, najsilniejsze na górze |
| `bt:/ctl` | zapis `scan` albo `stop` |

| Stan | Znaczenie |
|---|---|
| `starting` | trwa uruchamianie |
| `ready` | można szukać |
| `needs-firmware` | adapter czeka na oprogramowanie producenta (Intel, Realtek), którego `btd` nie umie wczytać |
| `failed` | adapter odpowiedział błędem |
| `gone` | adapter odłączono |

# Jak działa

Jądro przekazuje całe pakiety HCI, a `btd` je składa i czyta (`src/hci.rs`). Wysyła jedno polecenie naraz i czeka na odpowiedź najwyżej 3 sekundy.

Wyszukiwanie trwa około 10 sekund i obejmuje urządzenia energooszczędne (LE) i zwykłe. Na końcu `btd` pyta o nazwy urządzeń, które ich nie podały. Nowych adapterów szuka co sekundę.

# Ograniczenia

- Nie ma parowania, dźwięku ani klawiatur i myszy Bluetooth.
- Używany jest tylko pierwszy adapter.
- Wyszukiwanie może włączyć każdy użytkownik.
- QEMU nie ma adaptera, więc test wymaga prawdziwego sprzętu.

# Gdzie co zmienić

| Chcę | Plik |
|---|---|
| nowe polecenie albo zdarzenie HCI | `src/hci.rs` |
| kolejność uruchamiania adaptera | `src/main.rs`: `Adapter` |
| nazwa komputera widoczna dla innych | `src/main.rs`: `LOCAL_NAME` |
| wczytywanie oprogramowania układów | nowy plik; start w miejscu, gdzie ustawiany jest `NeedsFirmware` |
