---
title: netd, sieć
subtitle: Karty sieciowe, adres z DHCP i gniazda TCP oraz UDP w schemacie net:.
kicker: Komponent · Sieć
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/netd` (stos TCP/IP: smoltcp) |
| Uruchamia | jądro, moduł startowy |
| Uprawnienia | `dev` |
| Udostępnia | schemat `net:` |
| Zapisuje | `/etc/resolv.conf` |
| Ustawienia | brak, adres zawsze z DHCP |

# Karty

| Sprzęt | Interfejs | Sterownik |
|---|---|---|
| Intel e1000, e1000e, I217–I219 | `eth0`, `eth1`… | `src/e1000.rs` |
| Realtek RTL8168, 8169, 8161, 8136 | `eth0`, `eth1`… | `src/rtl8169.rs` |
| telefon jako modem (RNDIS), karty USB CDC-ECM | `usb0`, `usb1`… | jądro `usbnet.c`, tu `src/usbnet.rs` |
| pętla lokalna | `lo` | `src/nic.rs` |

Intel I210, I211, I225, I226, virtio-net i RTL8139 są tylko rozpoznawane. Widać je na liście, ale nie wysyłają danych. Wi-Fi nie ma sterownika.

Karty PCI wykrywane są przy starcie, a USB co sekundę.

# Pliki schematu net:

| Ścieżka | Zawartość |
|---|---|
| `net:/interfaces` | jeden wiersz na interfejs, pola rozdzielone dwiema spacjami |
| `net:/eth0` | szczegóły interfejsu: łącze, adres, brama, DNS, liczniki |
| `net:/routes` | trasy domyślne |
| `net:/ping/<ip>` | cztery pakiety ping; otwarcie wykonuje pomiar |
| `net:/tcp`, `net:/udp` | nowe gniazdo |
| `net:/accepted/<numer>` | przyjęte połączenie |

```sh
ip                       # wszystkie interfejsy
ip eth0                  # jeden interfejs
ping 10.0.2.2
cat net:/usb0
```

Pola w `interfaces` to kolejno: nazwa, sterownik, model, MAC, łącze, adres (albo `brak IP`), długość prefiksu. Nowe pole dopisuj na końcu, bo ten format czytają inne programy.

# Gniazda

Programy w C i Rust std używają zwykłych `socket`, `connect`, `listen`. Tłumaczy je musl (`ports/musl/overlay/src/kosix/net.c`) na wywołania na otwartym gnieździe:

| Wywołanie | Numer | Wywołanie | Numer |
|---|---|---|---|
| połącz | `0x4E01` | nazwa drugiej strony | `0x4E06` |
| nadaj port | `0x4E02` | błąd gniazda | `0x4E07` |
| wyślij pod adres | `0x4E03` | zamknij kierunek | `0x4E08` |
| odbierz z adresem | `0x4E04` | słuchaj | `0x4E09` |
| nazwa lokalna | `0x4E05` | przyjmij | `0x4E0A` |

Adres to 6 bajtów: cztery bajty IP i port, starszy bajt pierwszy. `poll()` ma numer `0x4B50`.

# Jak działa w środku

Jeden wątek na zmianę obsługuje karty, żądania programów i listę czekających. Czekające odczyty i połączenia są sprawdzane w każdym obiegu. Karta PCI budzi `netd` przerwaniem MSI. Gdy go nie ma, `netd` sprawdza ją co 10 ms.

Trasę wybiera `socket::route`: adres lokalny idzie przez `lo`, adres z sieci interfejsu przez ten interfejs, a reszta przez pierwszy interfejs z adresem.

| Plik | Zadanie |
|---|---|
| `main.rs` | schemat, żądania, lista czekających |
| `iface.rs` | jeden interfejs: DHCP, DNS, ping, ARP |
| `socket.rs` | gniazda TCP i UDP, trasy |
| `nic.rs` | cecha `Driver`, rozpoznawanie kart, `lo` |
| `device.rs` | połączenie sterownika ze smoltcp |

# Nowa karta

1. Napisz plik obok `e1000.rs` i zaimplementuj cechę `Driver`: `mac`, `link`, `send`, `recv`, `counters`.
2. Gdy karta ma MSI, dodaj `enable_interrupts` i `ack_interrupts`.
3. Dopisz identyfikator w `nic.rs`, w funkcjach `probe` i `open`.

Obsługa PCI, pamięci DMA i przerwań jest w [Podręczniku developera sterowników](../sterowniki.md).

# Diagnostyka

| Objaw | Co sprawdzić |
|---|---|
| brak adresu | `ip eth0`: czy łącze jest up; `dmesg \| grep netd` |
| adres jest, nazwy nie działają | `cat /etc/resolv.conf` |
| karty nie ma na liście | `cat sys:/devices` i tabela w `nic.rs` |

Poprawny start wygląda tak: `[netd] eth0: 10.0.2.15/24 brama 10.0.2.2 DNS 10.0.2.3`.

# Ograniczenia

- **`bind()` pomija adres.** Serwer TCP uruchomiony na `127.0.0.1` słucha na wszystkich kartach, więc widać go z sieci. Nie ma też zapory.
- `ping` zatrzymuje obsługę innych programów na czas pomiaru, najwyżej 4 sekundy.
- Numery przyjętych połączeń rosną po kolei i nie są przypisane do programu. Inny program mógłby otworzyć `net:/accepted/<numer>` przed właściwym.
- Gniazdo UDP działa na jednym interfejsie, wybranym przy nadaniu portu.
- Kolejka nowych połączeń ma najwyżej 8 miejsc. Tylko IPv4, bez stałego adresu.
- `/etc/resolv.conf` ma jeden serwer DNS i jest nadpisywany po każdej zmianie adresu.
- Polecenie `arp` w kosh czyta `net:/arp`, którego `netd` nie ma, więc zawsze zgłasza błąd.
- `ip usb0` pokazuje całą listę, bo `ip` rozpoznaje tylko nazwy `eth`. Użyj `cat net:/usb0`.
