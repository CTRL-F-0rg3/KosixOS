---
title: authd, hasła i zmiana użytkownika
subtitle: Jedyny program, który sprawdza hasła i zmienia tożsamość innych procesów.
kicker: Komponent · Konta
---

# W skrócie

| | |
|---|---|
| Kod | `userspace/authd` |
| Uruchamia | jądro, moduł startowy (działa jako root) |
| Uprawnienia | brak |
| Udostępnia | schemat `auth:` |
| Używa | biblioteki `accounts`, plików `/etc/passwd`, `/etc/group`, `/etc/shadow` |
| Używają | `login`, `su`, `sudo`, `passwd` |

# Po co jest

W KosixOS nie ma bitu setuid. Program zwykłego użytkownika nie może więc sam stać się rootem. Zamiast tego prosi `authd`, a ten po sprawdzeniu hasła zmienia tożsamość **procesu, który prosił**. Potem ten proces uruchamia właściwe polecenie.

```text
sudo ls /root
  sudo -> auth: "sudo", hasło -> authd: czy wheel? czy hasło dobre?
  authd -> jądro: proces sudo ma teraz uid 0
  sudo -> uruchamia ls
```

# Protokół

Otwórz `auth:`, zapisz całe żądanie jednym zapisem i przeczytaj `ok`. Błąd zwraca samo `write`. Pola rozdziela znak nowej linii.

| Żądanie | Pola | Kto może |
|---|---|---|
| `become` | nazwa, hasło | każdy; root bez hasła |
| `sudo` | własne hasło | grupa `wheel` |
| `check` | nazwa, hasło | właściciel konta, root |
| `passwd` | nazwa, stare, nowe hasło | właściciel konta, root |
| `useradd` | hasło administratora, nazwa, pełna nazwa, hasło, `0` albo `1` | administrator |
| `userdel` | hasło administratora, nazwa | administrator |
| `setadmin` | hasło administratora, nazwa, `0` albo `1` | administrator |
| `setpass` | hasło administratora, nazwa, nowe hasło | administrator |
| `lang` | hasło administratora, `pl`, `en` albo `ja` | administrator |

Administrator to root (bez hasła) albo członek `wheel`, który podaje własne hasło. Nie można usunąć siebie ani odebrać sobie praw administratora.

W Rust gotowe funkcje są w `accounts::auth`:

```rust
if accounts::auth::check("kosix", &password) { /* odblokuj ekran */ }
```

Blokada ekranu w Titanus DE powinna używać żądania `check`: niczego nie zmienia i działa dla własnego konta.

# Bezpieczeństwo

- Hasła sprawdza się w czasie niezależnym od treści (`constant_eq`).
- Złe hasło kosztuje 800 ms.
- Każda zmiana tożsamości jest w `dmesg`, bez hasła.
- `/etc/shadow` ma prawa `0600`, czyta go tylko root.

# Ograniczenia

- `authd` ma jeden wątek. Opóźnienie po złym haśle i liczenie skrótu wstrzymują wszystkich, więc program, który w pętli podaje złe hasła, spowalnia logowanie innym.
- Nie ma blokady konta po wielu próbach.
- Hasło nie może zawierać znaku nowej linii.
- `sudo` pyta za każdym razem, nie pamięta hasła.

# Gdzie co zmienić

Nowe żądanie to jeden wariant w `Auth::handle` (`src/main.rs`) i funkcja w module `auth` w `accounts/src/lib.rs`.
