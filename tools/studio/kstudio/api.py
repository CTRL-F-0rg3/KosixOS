import random as _random
import time as _time
from dataclasses import dataclass

WEEKDAYS = ["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"]
WEEKDAYS_SHORT = ["pon", "wt", "śr", "czw", "pią", "sob", "ndz"]
MONTHS = ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"]
MONTHS_SHORT = ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"]


@dataclass
class Fn:
    params: list
    doc: str

    def names(self):
        return [p.split("=")[0].lstrip("*") for p in self.params]

    def required(self):
        return sum(1 for p in self.params if "=" not in p and not p.startswith("*"))

    def variadic(self):
        return any(p.startswith("*") for p in self.params)

    def signature(self, name):
        return f"{name}({', '.join(self.params)})"


API = {
    "notify": Fn(["title", "body=''", "icon='info'"], "Pokazuje powiadomienie w rogu ekranu."),
    "launch": Fn(["target", "*args"], "Uruchamia aplikację po id z /usr/share/apps albo program po ścieżce."),
    "run": Fn(["target", "*args"], "To samo co launch."),
    "show": Fn(["popup"], "Otwiera popup o podanym id (także 'launcher')."),
    "hide": Fn(["popup"], "Zamyka popup."),
    "toggle": Fn(["popup"], "Przełącza popup."),
    "is_open": Fn(["popup"], "Czy popup jest otwarty."),
    "workspace": Fn([], "Numer bieżącego pulpitu (od 0)."),
    "workspaces": Fn([], "Liczba pulpitów."),
    "switch_workspace": Fn(["n"], "Przełącza na pulpit n."),
    "windows": Fn([], "Lista okien: słowniki z kluczami id, title, focused, minimized, workspace."),
    "activate": Fn(["id"], "Aktywuje okno o podanym id."),
    "focused_title": Fn([], "Tytuł aktywnego okna."),
    "close_window": Fn([], "Zamyka aktywne okno."),
    "minimize_window": Fn([], "Minimalizuje aktywne okno."),
    "maximize_window": Fn([], "Maksymalizuje aktywne okno."),
    "set_wallpaper": Fn(["spec"], "Zmienia tapetę, np. 'night: 7', 'nebula: 3', 'mesh: #a #b #c #d', 'file: /ścieżka.png'."),
    "set_dark": Fn(["dark"], "Włącza tryb ciemny (True) lub jasny (False)."),
    "is_dark": Fn([], "Czy aktywny jest tryb ciemny."),
    "set_accent": Fn(["color"], "Zmienia kolor akcentu, np. '#ff7a59'."),
    "time": Fn(["format='%H:%M'"], "Czas w formacie strftime (%H %M %S %d %m %Y %A %a %B %b)."),
    "date": Fn([], "Data, np. 'pią 11 gru'."),
    "now_ms": Fn([], "Milisekundy od startu systemu."),
    "random": Fn(["a", "b"], "Losowa liczba całkowita z przedziału [a, b]."),
    "read_file": Fn(["path"], "Czyta plik tekstowy (None, gdy go nie ma)."),
    "write_file": Fn(["path", "text"], "Zapisuje plik tekstowy."),
    "exists": Fn(["path"], "Czy plik istnieje."),
    "power": Fn(["action"], "'poweroff' albo 'reboot'."),
    "screen_width": Fn([], "Szerokość ekranu w pikselach."),
    "screen_height": Fn([], "Wysokość ekranu w pikselach."),
    "apps": Fn([], "Lista aplikacji: słowniki z kluczami id, name, icon."),
    "memory": Fn([], "[zajęte_MB, razem_MB]."),
    "uptime": Fn([], "Czas działania jako tekst."),
}

BUILTINS = {
    "len": ["x"], "str": ["x=''"], "repr": ["x"], "int": ["x=0", "base=10"], "float": ["x=0"], "bool": ["x=False"], "abs": ["x"],
    "min": ["*items"], "max": ["*items"], "round": ["x", "ndigits=None"], "range": ["*args"], "list": ["x=[]"], "dict": [],
    "sum": ["items", "start=0"], "sorted": ["items", "reverse=False"], "reversed": ["items"], "enumerate": ["items", "start=0"],
    "zip": ["*lists"], "any": ["items"], "all": ["items"], "chr": ["x"], "ord": ["x"], "print": ["*items"], "isinstance": ["x", "type"],
}

METHODS = {
    "upper", "lower", "strip", "lstrip", "rstrip", "title", "capitalize", "startswith", "endswith", "find", "count", "replace", "split",
    "splitlines", "join", "isdigit", "isalpha", "isspace", "zfill", "center", "ljust", "rjust", "append", "extend", "insert", "pop",
    "remove", "index", "clear", "reverse", "sort", "copy", "get", "keys", "values", "items",
}

DECORATORS = {
    "on_start": "uruchamiana raz po starcie środowiska",
    "on_windows": "uruchamiana po każdej zmianie listy okien",
    "on_super": "uruchamiana po naciśnięciu klawisza Super (domyślnie otwiera launcher)",
    "every": "@every(ms) — uruchamiana cyklicznie",
    "bind": "@bind(\"LOGO+Q\") — skrót klawiszowy",
}

MODS = {"LOGO": 8, "SUPER": 8, "WIN": 8, "META": 8, "CTRL": 2, "CONTROL": 2, "ALT": 4, "SHIFT": 1}
KEYS = {chr(c): 0x04 + i for i, c in enumerate(range(ord("A"), ord("Z") + 1))}
KEYS.update({str(n): 0x1E + n - 1 for n in range(1, 10)})
KEYS.update({"0": 0x27, "ENTER": 0x28, "RETURN": 0x28, "ESC": 0x29, "ESCAPE": 0x29, "BACKSPACE": 0x2A, "TAB": 0x2B, "SPACE": 0x2C,
             "MINUS": 0x2D, "EQUAL": 0x2E, "COMMA": 0x36, "PERIOD": 0x37, "DOT": 0x37, "SLASH": 0x38, "HOME": 0x4A, "PAGEUP": 0x4B,
             "DELETE": 0x4C, "END": 0x4D, "PAGEDOWN": 0x4E, "RIGHT": 0x4F, "LEFT": 0x50, "DOWN": 0x51, "UP": 0x52})
KEYS.update({f"F{n}": 0x3A + n - 1 for n in range(1, 13)})


def parse_key(text):
    parts = [p.strip().upper() for p in text.split("+") if p.strip()]
    if not parts:
        raise ValueError("pusty skrót")
    mods = 0
    for p in parts[:-1]:
        if p not in MODS:
            raise ValueError(f"nieznany modyfikator {p!r} (dostępne: LOGO, CTRL, ALT, SHIFT)")
        mods |= MODS[p]
    key = parts[-1]
    if key not in KEYS:
        raise ValueError(f"nieznany klawisz {key!r}")
    return mods, KEYS[key]


def strftime(t, fmt):
    out, i = [], 0
    while i < len(fmt):
        c = fmt[i]
        if c != "%" or i + 1 >= len(fmt):
            out.append(c)
            i += 1
            continue
        k = fmt[i + 1]
        i += 2
        wd = t.tm_wday
        mo = t.tm_mon - 1
        table = {
            "H": f"{t.tm_hour:02}", "I": f"{(t.tm_hour + 11) % 12 + 1:02}", "M": f"{t.tm_min:02}", "S": f"{t.tm_sec:02}",
            "d": f"{t.tm_mday:02}", "e": str(t.tm_mday), "m": f"{t.tm_mon:02}", "Y": str(t.tm_year), "y": f"{t.tm_year % 100:02}",
            "A": WEEKDAYS[wd], "a": WEEKDAYS_SHORT[wd], "B": MONTHS[mo], "b": MONTHS_SHORT[mo], "p": "AM" if t.tm_hour < 12 else "PM", "%": "%",
        }
        out.append(table.get(k, "%" + k))
    return "".join(out)


class PreviewHost:
    def __init__(self, state):
        self.s = state

    def notify(self, title, body="", icon="info"):
        self.s.toasts.append({"title": str(title), "body": str(body), "icon": str(icon), "until": _time.time() + 3.5})

    def launch(self, target, *args):
        self.s.log.append(f"uruchom: {target} {' '.join(map(str, args))}".strip())
        self.s.launch(str(target))

    run = launch

    def show(self, popup):
        if popup not in self.s.open:
            self.s.open.append(popup)

    def hide(self, popup):
        if popup in self.s.open:
            self.s.open.remove(popup)

    def toggle(self, popup):
        if popup in self.s.open:
            self.s.open.remove(popup)
        else:
            self.s.open.append(popup)

    def is_open(self, popup):
        return popup in self.s.open

    def workspace(self):
        return self.s.workspace

    def workspaces(self):
        return self.s.workspaces

    def switch_workspace(self, n):
        self.s.workspace = max(0, min(self.s.workspaces - 1, int(n)))

    def windows(self):
        return [dict(w) for w in self.s.windows]

    def activate(self, id):
        for w in self.s.windows:
            w["focused"] = w["id"] == id
            if w["id"] == id:
                w["minimized"] = False

    def focused_title(self):
        return next((w["title"] for w in self.s.windows if w["focused"]), "")

    def close_window(self):
        self.s.windows = [w for w in self.s.windows if not w["focused"]]

    def minimize_window(self):
        for w in self.s.windows:
            if w["focused"]:
                w["minimized"], w["focused"] = True, False

    def maximize_window(self):
        self.s.log.append("maksymalizuj okno")

    def set_wallpaper(self, spec):
        self.s.wallpaper = str(spec)

    def set_dark(self, dark):
        self.s.dark = bool(dark)

    def is_dark(self):
        return self.s.dark

    def set_accent(self, color):
        self.s.accent = str(color)

    def time(self, format="%H:%M"):
        return strftime(_time.localtime(), format)

    def date(self):
        return strftime(_time.localtime(), "%a %e %b")

    def now_ms(self):
        return int((_time.monotonic() - self.s.started) * 1000)

    def random(self, a, b):
        return _random.randint(int(a), int(b))

    def read_file(self, path):
        return self.s.files.get(path)

    def write_file(self, path, text):
        self.s.files[path] = str(text)
        return True

    def exists(self, path):
        return path in self.s.files

    def power(self, action):
        self.s.log.append(f"zasilanie: {action}")

    def screen_width(self):
        return self.s.screen[0]

    def screen_height(self):
        return self.s.screen[1]

    def apps(self):
        return [{"id": a["id"], "name": a["name"], "icon": a["icon"]} for a in self.s.apps]

    def memory(self):
        return [812, 4096]

    def uptime(self):
        s = int(_time.monotonic() - self.s.started)
        return f"{s // 3600}:{s // 60 % 60:02}:{s % 60:02}"


def module_for(host):
    import types

    mod = types.ModuleType("kosix")
    for name in API:
        setattr(mod, name, getattr(host, name))

    def every(ms):
        def wrap(fn):
            fn.__kosix_every__ = int(ms)
            return fn
        return wrap

    def bind(key):
        def wrap(fn):
            fn.__kosix_bind__ = key
            return fn
        return wrap

    def mark(attr):
        def deco(fn):
            setattr(fn, attr, True)
            return fn
        return deco

    mod.on_start = mark("__kosix_start__")
    mod.on_windows = mark("__kosix_windows__")
    mod.on_super = mark("__kosix_super__")
    mod.every = every
    mod.bind = bind
    mod.__all__ = list(API) + ["on_start", "on_windows", "on_super", "every", "bind"]
    return mod
