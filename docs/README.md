# Dokumentacja KosixOS

| Podręcznik | Markdown | PDF |
|---|---|---|
| Podręcznik developera aplikacji | [manual/aplikacje.md](manual/aplikacje.md) | [manual/pdf/aplikacje.pdf](manual/pdf/aplikacje.pdf) |
| Podręcznik developera sterowników | [manual/sterowniki.md](manual/sterowniki.md) | [manual/pdf/sterowniki.pdf](manual/pdf/sterowniki.pdf) |
| Architektura systemu | [manual/system.md](manual/system.md) | [manual/pdf/system.pdf](manual/pdf/system.pdf) |
| Podręcznik portowania | [manual/porty.md](manual/porty.md) | [manual/pdf/porty.pdf](manual/pdf/porty.pdf) |

## Budowanie

```sh
just docs          # API (cargo doc obu workspace'ów) + podręczniki HTML i PDF
just docs-manual   # tylko podręczniki, bez przebudowy API
```

Wynik: `build/docs/index.html` (portal z podręcznikami, API i stronami `man`). PDF-y trafiają też do `docs/manual/pdf/`. Generator to `tools/docs/build.py` (Python z PySide6 i QtWebEngine, ten sam co dla KosixOS Studio).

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
| `[rt](api:system/rt/index.html)` | API bibliotek no_std |
| `[egui](api:std/egui/index.html)` | API bibliotek std |
| `[vise](man:vise)` | strona `man` |

Nowy plik w `manual/` pojawia się w portalu automatycznie; kolejność ustala `MANUAL_ORDER` w `tools/docs/build.py`.
