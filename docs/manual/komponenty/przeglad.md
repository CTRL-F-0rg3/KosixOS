---
title: Przegląd komponentów
subtitle: Co działa w systemie, kto kogo uruchamia i gdzie szukać opisu.
kicker: Komponent · Start
---

# Od włączenia do powłoki

1. [kboot](../bootloader.md) ładuje jądro i moduły startowe z `limine.conf`.
2. [Jądro](jadro.md) uruchamia moduły startowe. Każdy dostaje tylko wymienione uprawnienia.
3. [fsd](fsd.md) udostępnia dysk jako `/`.
4. [sysd](sysd.md) szuka sprzętu i uruchamia potrzebne sterowniki.
5. [ttyd](ttyd.md) pokazuje tty1 i uruchamia `login`.
6. `login` pyta [authd](authd.md) o hasło, uruchamia [autostart](autostart.md) i [kosh](kosh.md).

# Zawsze uruchomione

| Komponent | Zadanie | Udostępnia |
|---|---|---|
| [vgpu](vgpu.md) | obraz na ekranie | punkt `vgpu` |
| [displayd](displayd.md) | informacje o monitorach | `display:` |
| [ttyd](ttyd.md) | konsole tekstowe | `tty:` |
| [ps2d](ps2d.md) | klawiatura i mysz PS/2 | |
| [fsd](fsd.md) | dyski i pliki | `file:`, `boot:` |
| [sysd](sysd.md) | stan systemu, sterowniki | `sys:` |
| [authd](authd.md) | hasła i zmiana użytkownika | `auth:` |
| [piped](piped.md) | potoki i gniazda lokalne | `pipe:` |
| [netd](netd.md) | sieć | `net:` |
| [btd](btd.md) | Bluetooth | `bt:` |
| [seriald](seriald.md) | port szeregowy | `serial:` |

# Uruchamiane, gdy jest sprzęt

| Komponent | Sprzęt | Udostępnia |
|---|---|---|
| [sterowniki GPU](sterowniki-gpu.md) | Intel, AMD | `intelgpu:`, `intelarc:`, `amdgpu:` |
| [soundd](soundd.md) | karta Intel HDA | `audio:` |
| [i2chidd](i2chidd.md) | gładzik I2C | `i2c:` |

# Programy i biblioteki

| Komponent | Zadanie |
|---|---|
| [kosh](kosh.md) | powłoka |
| [autostart](autostart.md) | programy po zalogowaniu |
| [konta](konta.md) | `login`, `sudo`, `passwd`, `useradd`… |
| [power](power.md) | zasilanie i oszczędzanie energii |
| [rt](rt.md) | podstawa programów w Rust |
| [biblioteki xore](biblioteki-xore.md) | `kosix`, `json`, `config` |
| [workshop-gate](../workshop-gate.md) | ekran dla programów w xore |
| [Vise](../vise.md) | shadery i rysowanie dla programów w xore |
| [nowa grafika](nowa-grafika.md) | Vise, Diamond, Titanus DE, amber-draw, aplikacje |

# Gdy coś nie działa

| Pytanie | Polecenie |
|---|---|
| Czy proces żyje? | `ps` albo `cat sys:/proc` |
| Czy schemat istnieje? | `schemes` |
| Czy sterownik wystartował? | `cat sys:/drivers` |
| Co napisał? | `dmesg \| grep nazwa` |
| Jaki sprzęt widać? | `cat sys:/devices`, `cat sys:/usb` |

Nazwa w nawiasie kwadratowym w `dmesg`, na przykład `[netd]`, to program, który napisał linię.

# Najważniejsze słabe punkty

Znalezione przy pisaniu tych stron. Żaden nie jest naprawiony.

| Problem | Gdzie | Sprawdzone |
|---|---|---|
| zwykły program może zawiesić obraz do restartu | [vgpu](vgpu.md) | uruchomione w QEMU |
| każdy proces może czytać pamięć współdzieloną innego | [jądro](jadro.md) | z kodu |
| na wywołanie usługi może odpowiedzieć obcy proces | [jądro](jadro.md) | z kodu |
| serwer na `127.0.0.1` jest widoczny z sieci | [netd](netd.md) | uruchomione w QEMU |
| losowe liczby da się przewidzieć, a tworzą sole haseł | [sysd](sysd.md) | z kodu |
| każdy użytkownik może wyłączyć komputer | [sysd](sysd.md) | z kodu |
| przerwany zapis może uszkodzić dysk, nie ma naprawy | [fsd](fsd.md) | z kodu |
| program startowy, który padł, nie wraca | [jądro](jadro.md) | uruchomione w QEMU |
