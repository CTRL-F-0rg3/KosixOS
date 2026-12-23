---
title: vgpu, serwer obrazu
subtitle: Jedyny program, który pisze po ekranie. Trzyma bufory klientów i kopiuje je na ekran.
kicker: Komponent · Grafika
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/vgpu` (Rust, `no_std`, ok. 170 linii) |
| Uruchamia | jądro, moduł startowy |
| Uprawnienia | `fb` |
| Udostępnia | punkt końcowy `vgpu` |
| Używa | punktu końcowego `gpu-accel`, jeśli istnieje |
| Ustawienia | brak |
| Klienci dziś | `ttyd`, [workshop-gate](../workshop-gate.md) |

# Co robi

Klient rysuje w swoim buforze w pamięci współdzielonej i mówi, który prostokąt się zmienił. `vgpu` kopiuje go na ekran, jeśli klient należy do widocznej konsoli.

`vgpu` nie rysuje, nie skaluje i nie składa warstw. Gdy dwóch klientów ma tę samą konsolę, widać tego, który wyświetlał ostatni.

# Protokół

Stałe są w `userspace/rt/src/gpu.rs`. Odpowiedź ma w etykiecie 0 (dobrze) albo 1 (błąd).

| Operacja | Numer | Rejestry | Odpowiedź |
|---|---|---|---|
| `OP_MODE` | 1 | brak | szerokość, wysokość |
| `OP_ATTACH` | 2 | numer pamięci, maska konsol | brak |
| `OP_PRESENT` | 3 | x, y, szerokość, wysokość | brak |
| `OP_DETACH` | 4 | brak | brak |

- Bufor ma dokładnie `szerokość × wysokość × 4` bajtów, wiersz po wierszu, piksel `0xAARRGGBB`. Kanał alfa jest pomijany.
- Maska konsol to bity: bit 1 to tty1, bit 7 to konsola graficzna. Maska 0 oznacza konsolę 7.
- Klienta rozpoznaje numer procesu, więc proces ma jeden bufor. Drugie `OP_ATTACH` zastępuje pierwszy.
- `OP_PRESENT` odpowiada 0 także wtedy, gdy konsola klienta nie jest widoczna i nic nie skopiowano.

# Przykład

W Rust połączenie, bufor i protokół obsługuje `rt::gpu::GpuClient`:

```rust
let mut gpu = GpuClient::connect_vt(1 << 1).unwrap();
let width = gpu.width;
gpu.buffer()[..width].fill(0xFF8B5CF6);
gpu.present(0, 0, width, 1);
```

W xore użyj [workshop-gate](../workshop-gate.md) zamiast protokołu.

# Akceleracja

Sterownik GPU może udostępnić punkt `gpu-accel` z operacją 10 (`OP_ACCEL_BLIT`): skopiuj prostokąt z bufora klienta w to samo miejsce ekranu. `vgpu` szuka go najwyżej raz na sekundę.

GPU jest sprawdzane. Po pierwszych 32 kopiowaniach i potem co 64. `vgpu` czyta pięć pikseli z ekranu i porównuje je z buforem. Akceleracja wyłącza się do restartu, gdy:

- piksele się nie zgadzają,
- jedno kopiowanie trwało ponad 100 ms,
- sterownik odmówił trzy razy albo przestał odpowiadać.

Wtedy obraz kopiuje procesor, a powód jest w `dmesg`.

# Diagnostyka

| Wpis w `dmesg` | Znaczenie |
|---|---|
| `[vgpu] 1280x800 ready` | działa |
| `[vgpu] no framebuffer access` | brak uprawnienia `fb` albo bufora ramki z bootloadera |
| `[vgpu] unsupported depth` | ekran nie ma 32 bitów na piksel |
| `[vgpu] akceleracja sprzętowa dostępna` | znaleziono sterownik z `gpu-accel` |
| `[vgpu] akceleracja wyłączona: …` | powód powrotu do procesora |

Obraz testowy daje `gate test`.

# Ograniczenia

- **`vgpu` nie sprawdza rozmiaru bufora.** Program, który podłączy za mały bufor i poprosi o wyświetlenie, powoduje błąd pamięci w `vgpu`. Proces kończy się i ekran przestaje działać do restartu komputera. Sprawdzone w QEMU: może to zrobić zwykły użytkownik. Naprawa wymaga, by jądro podawało rozmiar obszaru.
- `vgpu` nie wie, że klient się zakończył. Bez `OP_DETACH` bufor zostaje w pamięci, a jego numer procesu na liście.
- Rozmiar ekranu jest stały od startu.
- Nie ma synchronizacji pionowej.
- Jeden ekran. Drugi monitor pokazuje kopię, jeśli obsługuje go sterownik z akceleracją.

# Gdzie co zmienić

| Chcę | Funkcja w `src/main.rs` |
|---|---|
| dodać operację | `Display::handle`, numer w `rt/src/gpu.rs` i w `backend/vgpu.xro` workshop-gate |
| zmienić, kto jest widoczny | `Display::present` |
| zmienić zasady wyłączania akceleracji | `Display::present`, `same_pixels` |
