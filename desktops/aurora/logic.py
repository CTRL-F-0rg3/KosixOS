from kosix import *

dark = True
volume = 40
VOLUME_FILE = "audio:volume"
MUTE_FILE = "audio:mute"
muted = False
sound_ok = True
volume_icon = "volume"
net_up = False
net_icon = "ethernet"
net_text = "Brak połączenia"
net_list = []
bt_state = "none"
bt_text = ""
battery_present = False
battery = 0
battery_text = ""
BATTERY_STATES = {"charging": "Ładowanie", "discharging": "Na baterii", "full": "Naładowana"}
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


def _read_volume():
    global volume, muted, sound_ok
    level = read_file(VOLUME_FILE)
    sound_ok = level is not None
    if level and level.strip().isdigit():
        volume = _clamp(int(level.strip()), 0, 100)
    mute = read_file(MUTE_FILE)
    muted = mute is not None and mute.strip() == "1"
    _volume_icon()


def _volume_icon():
    global volume_icon
    if muted or volume == 0:
        volume_icon = "volume-mute"
    elif volume < 50:
        volume_icon = "volume-low"
    else:
        volume_icon = "volume"


def _iface(line):
    # net:/interfaces: name  driver  model  MAC  link  address
    f = [x.strip() for x in line.split("  ") if x.strip()]
    if len(f) < 6 or f[0] == "lo":
        return None
    name = f[0]
    link = "up" in f[4]
    address = f[5] if f[5][:1].isdigit() else ""
    if name.startswith("usb"):
        if not link:
            return None
        icon = "usb"
        title = "Tethering USB (" + name + ")"
    elif name.startswith("wlan"):
        icon = "wifi"
        title = "Wi-Fi (" + name + ")"
    else:
        icon = "ethernet"
        title = "Ethernet (" + name + ")"
    if not link:
        detail = "Kabel odłączony"
    elif address:
        detail = address + " · " + f[2]
    else:
        detail = "Pobieranie adresu…"
    return {"name": name, "icon": icon, "title": title, "detail": detail, "up": link and address != ""}


def _read_network():
    global net_list, net_up, net_icon, net_text
    text = read_file("net:/interfaces") or ""
    found = []
    for line in text.splitlines():
        if "@" in line:
            continue
        entry = _iface(line)
        if entry:
            found.append(entry)
    net_list = found
    online = [n for n in found if n["up"]]
    net_up = len(online) > 0
    if net_up:
        net_icon = online[0]["icon"]
        net_text = online[0]["title"] + " · " + online[0]["detail"].split(" · ")[0]
    else:
        net_icon = found[0]["icon"] if found else "ethernet"
        net_text = "Brak połączenia"


def _field(text, key):
    for line in text.splitlines():
        if line.startswith(key + ":"):
            return line[len(key) + 1:].strip()
    return ""


def _read_bluetooth():
    global bt_state, bt_text
    status = read_file("bt:/status") or ""
    bt_state = _field(status, "state") or "none"
    if bt_state == "ready":
        bt_text = "Włączony · " + _field(status, "address")
        if _field(status, "scanning") == "yes":
            bt_text = "Szukanie urządzeń…"
    elif bt_state == "needs-firmware":
        bt_text = "Adapter wymaga firmware producenta"
    elif bt_state == "starting":
        bt_text = "Uruchamianie…"
    else:
        bt_text = "Adapter nie odpowiada"


def _read_battery():
    # sys:/battery: "percent: 87" and "state: charging|discharging|full"
    global battery_present, battery, battery_text
    text = read_file("sys:/battery")
    percent = _field(text or "", "percent")
    battery_present = percent.isdigit()
    if battery_present:
        battery = _clamp(int(percent), 0, 100)
        state = _field(text, "state")
        battery_text = BATTERY_STATES.get(state, "Bateria") + " · " + str(battery) + "%"


@on_start
def hello():
    _sync_theme()
    _read_volume()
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
    _read_volume()
    _read_network()
    _read_bluetooth()
    _read_battery()


def set_volume(value):
    global volume
    volume = _clamp(int(value), 0, 100)
    write_file(VOLUME_FILE, str(volume))
    if muted and volume > 0:
        set_mute(False)
    _volume_icon()


def set_mute(value):
    global muted
    muted = bool(value)
    write_file(MUTE_FILE, "1" if muted else "0")
    _volume_icon()


def bt_scan():
    write_file("bt:/ctl", "scan")
    _read_bluetooth()


def open_settings(page):
    hide("network")
    hide("power")
    launch("ustawienia", page)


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