from kosix import *

dark = True
volume = 40
draft = ""
notes = ["Build ISO", "Test on laptop"]
accent = "#3b82f6"
mem_used = 0
mem_total = 0
mem_percent = 0
wallpapers = [
    "nebula: 3",
    "night: 7",
    "mesh: #1b1035 #3b1d6e #0e3b4a #120b24",
    "linear: #0f2027 #2c5364 160",
    "night: 21",
]
wallpaper_index = 0
WORKSPACE_COUNT = 4


def _clamp(value, low, high):
    return max(low, min(high, value))


def _sync_theme():
    set_dark(dark)
    set_accent(accent)
    set_wallpaper(wallpapers[wallpaper_index])


@on_start
def hello():
    _sync_theme()
    refresh()
    notify("Welcome", "Aurora — KosixOS Studio desktop", "home")


@every(2000)
def refresh():
    global mem_used, mem_total, mem_percent
    used, total = memory()
    total = max(int(total or 0), 1)
    used = _clamp(int(used or 0), 0, total)
    mem_used = used
    mem_total = total
    mem_percent = (used * 100) // total


def set_volume(value):
    global volume
    volume = _clamp(int(value), 0, 100)


def toggle_dark(value=None):
    global dark
    dark = (not dark) if value is None else bool(value)
    set_dark(dark)


def add_note():
    global draft
    cleaned = draft.strip()
    if cleaned:
        notes.append(cleaned)
        draft = ""


def remove_note(note):
    if note in notes:
        notes.remove(note)


def pick(color):
    global accent
    accent = color
    set_accent(color)


def next_wallpaper():
    global wallpaper_index
    wallpaper_index = (wallpaper_index + 1) % len(wallpapers)
    set_wallpaper(wallpapers[wallpaper_index])


@bind("LOGO+Q")
def close():
    close_window()


@bind("LOGO+1")
def first():
    switch_workspace(0)


@bind("LOGO+2")
def second():
    switch_workspace(1)


@bind("LOGO+3")
def third():
    switch_workspace(2)


@bind("LOGO+4")
def fourth():
    switch_workspace(3)