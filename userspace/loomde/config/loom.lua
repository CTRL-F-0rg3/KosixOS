theme = "ametyst"
accent = nil
opacity = 78
blur = 26
gaps = 10
radius = 14
timezone = 60
tiling = false

mod = "super"

user = "kosix"
hostname = "loom"

keyboard = {
  layout = "pl",
  repeat_delay = 380,
  repeat_rate = 30,
}

mouse = {
  speed = 100,
  natural_scroll = false,
  double_click = 400,
}

wallpaper = {
  stars = 240,
}

windows = {
  animations = true,
  shadows = true,
  buttons = "left",
}

panel = {
  seconds = false,
  date = true,
}

dock_size = 44

dock = { "files", "terminal", "notes", "monitor", "settings" }
autostart = { "files", "settings" }

binds = {
  ["mod+return"] = "spawn terminal",
  ["mod+e"] = "spawn files",
  ["mod+n"] = "spawn notes",
  ["mod+space"] = "launcher",
  ["mod+q"] = "close",
  ["mod+y"] = "toggle-tiling",
  ["mod+g"] = "toggle-floating",
  ["mod+m"] = "maximize",
  ["mod+o"] = "toggle-orientation",
  ["mod+tab"] = "cycle",
  ["alt+tab"] = "cycle",
  ["mod+l"] = "lock",
  ["mod+t"] = "next-theme",
  ["mod+,"] = "spawn settings",
  ["mod+left"] = "focus left",
  ["mod+right"] = "focus right",
  ["mod+up"] = "focus up",
  ["mod+down"] = "focus down",
  ["mod+shift+left"] = "move left",
  ["mod+shift+right"] = "move right",
  ["mod+shift+up"] = "move up",
  ["mod+shift+down"] = "move down",
}

for i = 1, 4 do
  binds["mod+" .. i] = "workspace " .. i
  binds["mod+shift+" .. i] = "send " .. i
end
