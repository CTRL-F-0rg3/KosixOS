---
title: power, energia i procesor
subtitle: Pokazuje zużycie energii, zmienia profil procesora i szuka programów, które go budzą.
kicker: Komponent · Narzędzia
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/sysd/src/bin/power.rs`, jądro: `kernel/src/arch/x86_64/power.c` |
| Gdzie w systemie | `/usr/bin/power` |
| Uprawnienia | odczyt każdy, zmiany root |

# Polecenia

| Polecenie | Działanie |
|---|---|
| `power` | stan i pomiar z jednej sekundy |
| `power watch` | pomiar co sekundę, Ctrl+C kończy |
| `power top` | programy, które najczęściej budzą procesor |
| `sudo power profile saver` | oszczędzanie; też `balanced`, `performance` |
| `sudo power idle deep` | pozwala na głębokie uśpienie procesora |
| `sudo power idle shallow` | tylko płytkie uśpienie, gdy głębokie sprawia kłopoty |

Ustawienia znikają po ponownym uruchomieniu. Żeby je przywracać, trzeba by uruchamiać polecenie jako root przy starcie, a do tego nie ma dziś gotowego mechanizmu.

# Jak czytać wynik

| Pole | Znaczenie |
|---|---|
| `przerwania zegara` | ile razy na sekundę zegar budzi procesor; w spoczynku w QEMU kilkanaście |
| `bezczynność CPU` | część czasu, w której wszystkie rdzenie spały |
| `pakiet CPU` | pobór mocy procesora w watach, jeśli podaje go RAPL |
| `funkcje` | `+` obsługiwane, `-` nieobsługiwane przez ten procesor |

| Funkcja | Co daje |
|---|---|
| `hwp` | procesor sam dobiera taktowanie według profilu |
| `epb`, `eist` | starsze sposoby sterowania mocą |
| `rapl` | pomiar mocy |
| `arat`, `invtsc` | zegar działa w głębokim uśpieniu |
| `vm` | maszyna wirtualna; pomiary są wtedy ograniczone |

> **Wskazówka:** po napisaniu nowego demona sprawdź `power top`. Program, który czeka na zdarzenie, nie powinien się na liście pojawić. Dotyczy to zwłaszcza pętli klatek w amber-draw: gdy nic się nie rusza, ma spać.

# Wyłączanie

Wyłączanie i restart są w innym miejscu: polecenia `poweroff` i `reboot` w kosh albo zapis do `sys:/power`, zobacz [sysd](sysd.md).

# Ograniczenia

- Nie ma uśpienia komputera (S3) ani stanu baterii.
- Profile działają na procesorach Intela z HWP, EPB albo EIST. Na innych polecenie zwraca „ten procesor tego nie obsługuje”.
