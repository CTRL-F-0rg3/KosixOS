---
title: displayd, informacje o ekranach
subtitle: Rozpoznaje karty graficzne i monitory, czyta EDID i podaje listę trybów.
kicker: Komponent · Grafika
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/displayd`, biblioteka `userspace/display` |
| Uruchamia | jądro, moduł startowy |
| Uprawnienia | `dev` |
| Udostępnia | schemat `display:` (tylko odczyt) |
| Ustawienia | brak |

# Co robi

Przy starcie przegląda urządzenia PCI klasy 03 (karty graficzne) i raz zapisuje raport. Potem tylko go podaje. **Nie przełącza trybów i nie wysyła obrazu**, tym zajmuje się `vgpu` i sterowniki GPU.

| Karta | Co wiadomo |
|---|---|
| QEMU stdvga (`1234:1111`) | EDID, tryby, aktywny tryb, pamięć |
| virtio-gpu | liczba wyjść, bez EDID |
| Intel, AMD | nazwa karty; szczegóły podaje sterownik karty |
| inna | tylko identyfikator |

# Pliki

| Ścieżka | Zawartość |
|---|---|
| `display:/outputs` | jedna linia na wyjście: numer, złącze, sterownik, monitor, tryb |
| `display:/<n>.info` | pełny raport: karta, monitor, wymiary, HDR, dźwięk, łącze |
| `display:/<n>.modes` | lista trybów |
| `display:/<n>.edid` | surowy EDID |

Pliki `.modes` i `.edid` są tylko wtedy, gdy udało się odczytać EDID.

```sh
cat display:/outputs
cat display:/0.info
```

# Biblioteka display

`userspace/display` nie dotyka sprzętu. Zamienia bajty na struktury i odwrotnie, więc da się ją testować na zwykłym komputerze. Używają jej też sterowniki GPU.

| Moduł | Zawartość |
|---|---|
| `edid` | podstawowy opis monitora, tryb preferowany |
| `cea`, `displayid` | rozszerzenia: HDMI, dźwięk, HDR, dodatkowe tryby |
| `dp` | wybór prędkości i liczby linii DisplayPort |
| `hdmi` | przepustowość TMDS, HDMI czy DVI |
| `infoframe` | ramki AVI wysyłane do monitora |

API: [display](api:system/display/index.html).

# Ograniczenia

- Raport powstaje raz. Podłączenie monitora w trakcie pracy go nie zmieni.
- Dla kart Intel i AMD złącze jest „nieznane”. Zobacz [sterowniki GPU](sterowniki-gpu.md).

# Gdzie co zmienić

| Chcę | Plik |
|---|---|
| rozpoznać nową kartę | `displayd/src/main.rs`, funkcja `probe` |
| zmienić treść raportu | `displayd/src/report.rs` |
| obsłużyć nowy blok EDID | `display/src/edid.rs`, `cea.rs`, `displayid.rs` |
