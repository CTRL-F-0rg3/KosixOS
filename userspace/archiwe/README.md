# Archiwum

Stare środowisko graficzne i aplikacje KosixOS. Nie trafiają do obrazu systemu i nie startują,
ale dalej się kompilują.

| co | gdzie |
|---|---|
| Vise w Rust, protokół okien, kompozytor loom | `vise/`, `vise-macros/`, `wire/`, `loom/` |
| ekran logowania, terminal okienkowy | `greeter/`, `kterm/` |
| środowisko Aurora i KosixOS Studio | `de/aurora/`, `desktops/`, `studio/` |
| biblioteki pulpitu | `sys/` |
| aplikacje | `apps/`, `java/`, `c/games/`, `plasma-fox/`, `kosix-fetch/` |
| egui i eframe | `std/` |
| libkosix (okna w C) | `c/libkosix/` |
| pliki systemowe tych programów | `rootfs/` |
| porty (Java, Minecraft, VLC, Servo, Wine, RustPython, tcc…) | `../../ports/archiwe/` |

> `term` i `ttyd` rysują tekst na tty1 przez `vise/` z tego katalogu. Nie usuwaj `vise/`
> i `vise-macros/`, dopóki tty1 nie przejdzie na nowe Vise.

## Budowanie

```sh
just archive-build                       # workspace archiwum
bash ports/build.sh java                 # port z archiwum buduje się jak każdy inny
cd userspace/archiwe/studio && /usr/bin/python3 -m kstudio ../desktops/aurora
```

## Obraz systemu

`obraz.txt` to lista plików, które `just stage-archive` (część `just user`) przenosi z `build/root`
do `build/archiwe-root`. Nic nie jest kasowane. Żeby przywrócić program:

1. `just unstage-archive`, wszystko wraca do `build/root`;
2. usuń linie programu z `obraz.txt`, inaczej następne `just user` znów go przeniesie.

Pulpit potrzebuje też modułów `loom` i `greeter` w `boot/justfile` (`modules`), `justfile`
i `limine*.conf` oraz `graphics = true` w `/etc/sys/tty.conf`.
