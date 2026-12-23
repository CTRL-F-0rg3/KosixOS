---
title: seriald, porty szeregowe
subtitle: Porty COM2, COM3 i COM4 jako pliki.
kicker: Komponent · Sterowniki
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/seriald` |
| Uruchamia | jądro, moduł startowy |
| Uprawnienia | `dev` |
| Udostępnia | schemat `serial:` |
| Ustawienia | brak |

COM1 należy do jądra, które wypisuje na nim log. `seriald` obsługuje pozostałe porty. Gdy żadnego nie ma, kończy się od razu i schemat `serial:` nie istnieje. Tak jest na większości laptopów i w domyślnym QEMU.

# Pliki

| Ścieżka | Port | Adres, przerwanie |
|---|---|---|
| `serial:/ttyS1` | COM2 | `0x2F8`, 3 |
| `serial:/ttyS2` | COM3 | `0x3E8`, 4 |
| `serial:/ttyS3` | COM4 | `0x2E8`, 3 |
| `serial:/status` | | stan wszystkich portów |

- Czytanie czeka na dane i zwraca to, co przyszło, bez czekania na pełny bufor.
- Pisanie wysyła od razu.
- Prędkość zmienia wywołanie 2 (`CALL_SET_BAUD`) z liczbą 32-bitową, a odczytuje wywołanie 1.

```sh
cat serial:/status
echo "test" > serial:/ttyS1
```

W QEMU drugi port dodaje opcja `-serial`, podana po raz drugi, na przykład `-serial stdio -serial file:com2.txt`.

# Ograniczenia

- Format jest stały i nie ma sterowania przepływem.
- Nie ma `termios`, więc `stty` nie zmieni ustawień portu.
- Kilka programów czytających ten sam port dzieli się danymi, każdy dostaje ich część.
- Każdy użytkownik może otworzyć port.

# Gdzie co zmienić

Rejestry układu są w `src/uart.rs`, a pliki i kolejka czekających w `src/main.rs`. Listę portów trzyma stała `PORTS`.
