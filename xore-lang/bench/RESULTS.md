# Testy wydajności xore

Maszyna: Intel(R) Core(TM) i5-3470 CPU @ 3.20GHz, Linux 7.3.7-2-cachyos

Ustawienia: C `-O2 -march=native`, Rust `-C opt-level=3 -C target-cpu=native`,
Zig `ReleaseFast` (bez sprawdzeń) i `ReleaseSafe` (ze sprawdzeniami), xore domyślnie (`-O2`, procesor
maszyny, sprawdzanie indeksów i dzielenia przez zero włączone). Python — CPython, uruchamiany raz.
Pozostałe: mediana z 5 uruchomień po jednym rozgrzewkowym. W nawiasie: czas względem `C (gcc)`.
Czas kompilacji Ziga nie obejmuje jednorazowego budowania jego biblioteki (jest w globalnym cache).

- **fib** — rekurencja: fib(38), ~126 mln wywołań
- **sieve** — sito Eratostenesa do 2 mln, 50 razy (duża tablica)
- **mandelbrot** — zbiór Mandelbrota 1200x800, do 500 iteracji (f64)
- **collatz** — najdłuższy ciąg Collatza dla liczb < 3 mln (u64, / i %)
- **matmul** — mnożenie macierzy 200x200, 100 razy (tablice 2D, f64)

## Czas działania (mniej = lepiej)

| test | C (gcc) | C (clang) | Rust | Zig (Fast) | Zig (Safe) | xore | Python |
|---|---:|---:|---:|---:|---:|---:|---:|
| fib | 0.084 s (1.00×) | 0.138 s (1.64×) | 0.134 s (1.59×) | 0.158 s (1.88×) | 0.240 s (2.85×) | 0.143 s (1.70×) | 7.161 s (85.04×) |
| sieve | 0.366 s (1.00×) | 0.384 s (1.05×) | 0.378 s (1.03×) | 0.379 s (1.04×) | 0.380 s (1.04×) | 0.376 s (1.03×) | 53.589 s (146.51×) |
| mandelbrot | 0.422 s (1.00×) | 0.424 s (1.00×) | 0.427 s (1.01×) | 0.432 s (1.02×) | 0.439 s (1.04×) | 0.425 s (1.01×) | 67.296 s (159.54×) |
| collatz | 0.575 s (1.00×) | 0.598 s (1.04×) | 0.609 s (1.06×) | 0.598 s (1.04×) | 1.129 s (1.96×) | 0.602 s (1.05×) | 102.831 s (178.86×) |
| matmul | 0.363 s (1.00×) | 0.310 s (0.85×) | 0.302 s (0.83×) | 0.541 s (1.49×) | 0.533 s (1.47×) | 0.260 s (0.72×) | 131.958 s (363.20×) |

## Szczytowe zużycie pamięci (RSS)

| test | C (gcc) | C (clang) | Rust | Zig (Fast) | Zig (Safe) | xore | Python |
|---|---:|---:|---:|---:|---:|---:|---:|
| fib | 1.8 MiB | 1.8 MiB | 2.3 MiB | 0.7 MiB | 0.7 MiB | 2.1 MiB | 11.6 MiB |
| sieve | 3.8 MiB | 3.6 MiB | 4.1 MiB | 2.4 MiB | 2.5 MiB | 4.1 MiB | 42.2 MiB |
| mandelbrot | 1.8 MiB | 1.8 MiB | 2.0 MiB | 0.7 MiB | 0.7 MiB | 2.1 MiB | 12.0 MiB |
| collatz | 1.8 MiB | 1.8 MiB | 2.1 MiB | 0.7 MiB | 0.7 MiB | 2.1 MiB | 11.5 MiB |
| matmul | 2.7 MiB | 2.7 MiB | 3.2 MiB | 1.8 MiB | 1.9 MiB | 3.2 MiB | 16.2 MiB |

## Czas kompilacji

| test | C (gcc) | C (clang) | Rust | Zig (Fast) | Zig (Safe) | xore | Python |
|---|---:|---:|---:|---:|---:|---:|---:|
| fib | 0.12 s | 0.09 s | 0.51 s | 21.00 s | 23.85 s | 0.06 s | - |
| sieve | 0.07 s | 0.21 s | 0.15 s | 21.28 s | 23.94 s | 0.07 s | - |
| mandelbrot | 0.27 s | 0.58 s | 0.75 s | 21.36 s | 23.53 s | 0.21 s | - |
| collatz | 0.38 s | 0.65 s | 0.78 s | 21.96 s | 24.05 s | 0.38 s | - |
| matmul | 0.46 s | 0.66 s | 0.88 s | 26.72 s | 27.24 s | 0.45 s | - |

## Rozmiar programu (po `strip`)

| test | C (gcc) | C (clang) | Rust | Zig (Fast) | Zig (Safe) | xore | Python |
|---|---:|---:|---:|---:|---:|---:|---:|
| fib | 14 KiB | 14 KiB | 329 KiB | 472 KiB | 542 KiB | 14 KiB | - |
| sieve | 14 KiB | 14 KiB | 330 KiB | 472 KiB | 542 KiB | 14 KiB | - |
| mandelbrot | 14 KiB | 14 KiB | 330 KiB | 473 KiB | 543 KiB | 14 KiB | - |
| collatz | 14 KiB | 14 KiB | 329 KiB | 473 KiB | 543 KiB | 14 KiB | - |
| matmul | 14 KiB | 14 KiB | 357 KiB | 488 KiB | 557 KiB | 14 KiB | - |

## Narzędzia

- gcc: `gcc (GCC) 16.2.1 20260810`
- clang: `clang version 23.1.5`
- rustc: `rustc 1.100.0 (0ef1bc386 2026-11-09)`
- zig: `0.17.1`
- python: `3.14.10`
- xore: `xore 0.1.0 (LLVM 23.1.5)`
