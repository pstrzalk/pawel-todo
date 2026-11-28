# pawel-todo

Natywna (Rust + egui, Metal) tablica TODO dla macOS: 3 kolumny (Blocked / Todo / In progress),
wiele przestrzeni, każda w swoim kolorze, wszystko z klawiatury.

## Instalacja
```
./scripts/install.sh     # build release → ~/Applications/PawelTodo.app + autostart
./scripts/uninstall.sh   # usuwa aplikację i autostart (dane zostają)
```

## Skróty
| | |
|---|---|
| ⌃⌥1 … ⌃⌥9 | z dowolnej aplikacji: otwórz / schowaj przestrzeń nr N |
| ← → ↑ ↓ (h l k j) | poruszanie się |
| n | nowe zadanie (na dół Todo) |
| ↵ / e | edycja tytułu i opisu (↵ w tytule lub ⌘↵ zapisuje, Tab → opis, Esc anuluje) |
| ⇧← / ⇧→ | przenieś do sąsiedniej kolumny |
| b / t / p | przenieś do Blocked / Todo / In progress |
| ⌥↑ / ⌥↓ (⇧↑ / ⇧↓) | przesuń wyżej / niżej |
| m + cyfra | przenieś do innej przestrzeni |
| d | zrobione → archiwum |
| ⌘0 (lub a) | archiwum wszystkich przestrzeni, w ich kolorach (szare = przestrzeń usunięta); ↵ lub r przywraca |
| ⌫ | usuń (z potwierdzeniem) |
| ⌘Z | cofnij |
| ⌘1…⌘9, Tab | przełącz przestrzeń |
| ⌘N / ⌘, | nowa przestrzeń / zarządzanie (nazwa, kolor ←/→, kolejność ⌥↑/↓) |
| ⌘+ ⌘− | rozmiar tekstu (zapamiętywany) |
| ⌃F (fn⌃F) | wypełnij ekran / przywróć rozmiar (zapamiętywane) |
| Esc | schowaj okno · ⌘Q zakończ |

## Dane i ustawienia
`~/Library/Application Support/pawel-todo/data.json` (zapis atomowy + `data.json.bak`).
W sekcji `settings`:
- `hotkey_modifiers` — np. `"ctrl+alt"` (domyślnie), `"cmd+shift"`; wymaga restartu,
- `hide_on_blur` — chowaj panel po kliknięciu w inną aplikację (domyślnie `true`),
- `zoom` — skala tekstu.

`PAWEL_TODO_DIR=/inny/katalog` zmienia katalog danych (przydatne do testów).

## Kopia zapasowa
Gdy aplikacja działa, co 10 minut sprawdza, czy od ostatniej udanej kopii minęły 24h.
Jeśli tak, kopiuje `data.json` do klonu `~/Library/Application Support/pawel-todo/backup`,
robi commit i push do Twojego prywatnego repo (np. `twoj-login/todo-backup`).
Włączenie kopii: utwórz prywatne repo i sklonuj je w to miejsce, np.
```
gh repo create twoj-login/todo-backup --private
git clone git@github.com:twoj-login/todo-backup.git "$HOME/Library/Application Support/pawel-todo/backup"
```
Czas ostatniej kopii: plik `last-backup` (usuń go, żeby wymusić kopię ~1 min po starcie).
Nieudana próba jest ponawiana po godzinie; błędy trafiają do `/tmp/pawel-todo.log`.
Kopie są wyłączone, gdy katalog `backup` nie istnieje.
