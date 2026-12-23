# Dokumentacja KosixOS

| Podręcznik | Markdown | PDF |
|---|---|---|
| Podręcznik developera aplikacji | [manual/aplikacje.md](manual/aplikacje.md) | [manual/pdf/aplikacje.pdf](manual/pdf/aplikacje.pdf) |
| Podręcznik developera sterowników | [manual/sterowniki.md](manual/sterowniki.md) | [manual/pdf/sterowniki.pdf](manual/pdf/sterowniki.pdf) |
| Architektura systemu | [manual/system.md](manual/system.md) | [manual/pdf/system.pdf](manual/pdf/system.pdf) |
| Podręcznik portowania | [manual/porty.md](manual/porty.md) | [manual/pdf/porty.pdf](manual/pdf/porty.pdf) |
| kboot, bootloader | [manual/bootloader.md](manual/bootloader.md) | [manual/pdf/bootloader.pdf](manual/pdf/bootloader.pdf) |
| workshop-gate, warstwa GPU | [manual/workshop-gate.md](manual/workshop-gate.md) | [manual/pdf/workshop-gate.pdf](manual/pdf/workshop-gate.pdf) |
| Vise, język shaderów | [manual/vise.md](manual/vise.md) | [manual/pdf/vise.pdf](manual/pdf/vise.pdf) |
| Podręcznik komponentów | [manual/komponenty/przeglad.md](manual/komponenty/przeglad.md) | [manual/pdf/komponenty.pdf](manual/pdf/komponenty.pdf) |

English versions:

| Manual | Markdown | PDF |
|---|---|---|
| Application Developer Manual | [manual/en/applications.md](manual/en/applications.md) | [manual/en/pdf/applications.pdf](manual/en/pdf/applications.pdf) |
| Driver Developer Manual | [manual/en/drivers.md](manual/en/drivers.md) | [manual/en/pdf/drivers.pdf](manual/en/pdf/drivers.pdf) |
| System Architecture | [manual/en/system.md](manual/en/system.md) | [manual/en/pdf/system.pdf](manual/en/pdf/system.pdf) |
| Porting Manual | [manual/en/porting.md](manual/en/porting.md) | [manual/en/pdf/porting.pdf](manual/en/pdf/porting.pdf) |
| kboot, the bootloader | [manual/en/bootloader.md](manual/en/bootloader.md) | [manual/en/pdf/bootloader.pdf](manual/en/pdf/bootloader.pdf) |
| workshop-gate, the GPU layer | [manual/en/workshop-gate.md](manual/en/workshop-gate.md) | [manual/en/pdf/workshop-gate.pdf](manual/en/pdf/workshop-gate.pdf) |
| Vise, the shader language | [manual/en/vise.md](manual/en/vise.md) | [manual/en/pdf/vise.pdf](manual/en/pdf/vise.pdf) |

Po zmianie podręcznika polskiego zaktualizuj też jego angielski odpowiednik w `manual/en/`.

Podręcznik komponentów jest tylko po polsku.

## Budowanie

```sh
just docs          # API (cargo doc obu workspace'ów) + podręczniki HTML i PDF
just docs-manual   # tylko podręczniki, bez przebudowy API
```

Wynik: `build/docs/index.html` (portal polski) i `build/docs/en/index.html` (angielski), z podręcznikami, API i stronami `man`. PDF-y trafiają też do `docs/manual/pdf/` i `docs/manual/en/pdf/`. Generator to `tools/docs/build.py` (Python z PySide6 i QtWebEngine, ten sam co dla KosixOS Studio).

## Wygląd

Wszystkie strony korzystają z jednego zestawu tokenów w `theme/tokens.css` (kolory jasne i ciemne, czcionki Noto z `userspace/assets/fonts`):

| Plik | Do czego |
|---|---|
| `theme/tokens.css` | kolory, czcionki, promienie: jedyne źródło wyglądu |
| `theme/kosix.css` | podręczniki, portal, strony man, wydruk PDF |
| `theme/rustdoc.css` | przemapowanie zmiennych rustdoc na tokeny |
| `theme/fonts.css` | `@font-face` dla Noto Sans i Noto Sans Mono |

Do rustdoc motyw trafia przez `--html-in-header` (plik generuje `build.py header`).

## Pisanie podręcznika

Plik `manual/<nazwa>.md` zaczyna się nagłówkiem:

```text
---
title: Tytuł podręcznika
subtitle: Jedno zdanie o zawartości.
kicker: Podręcznik 5 · Temat
---
```

Rozdziały to `#` (w PDF każdy od nowej strony), podrozdziały `##` i `###`; numeracja i spis treści powstają same. Obsługiwane są akapity, listy, tabele, bloki kodu z podświetlaniem (`rust`, `c`, `cpp`, `sh`, `toml`), cytaty (`> **Uwaga:**`, `> **Wskazówka:**`) i linki:

| Link | Prowadzi do |
|---|---|
| `[tekst](sterowniki.md#sekcja)` | inny podręcznik |
| `[sysd](komponenty/sysd.md)` | strona komponentu (ze strony komponentu do podręcznika: `../system.md`) |
| `[rt](api:system/rt/index.html)` | API bibliotek no_std |
| `[egui](api:std/egui/index.html)` | API bibliotek std |
| `[visec](man:visec)` | strona `man` |

Strony w `manual/komponenty/` są osobne w HTML, a w PDF tworzą jeden dokument, po rozdziale na komponent. Kolejność ustala lista `COMPONENTS` w `tools/docs/build.py`.

Nowy plik w `manual/` lub `manual/en/` pojawia się w portalu automatycznie; kolejność ustala pole `order` języka (`PL`, `EN`) w `tools/docs/build.py`. Angielskie ramki to `> **Note:**`, `> **Warning:**` i `> **Tip:**`.
