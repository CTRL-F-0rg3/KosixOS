#ifndef SYS_ICONS_HPP
#define SYS_ICONS_HPP

#include "sys/canvas.hpp"

namespace sys {

enum class Icon {
	Terminal, Folder, Settings, Power, Apps, Search, Close, Minimize, Maximize, Plus, Wifi, Volume, Battery, Clock, Home, Image,
	Music, Code, Info, Check, ChevronLeft, ChevronRight, ChevronUp, ChevronDown, Bell, Lock, Globe, Text, Monitor, Window, Trash, Game,
	Play, Pause, Previous, Next, Bluetooth, Usb, File, VolumeMute, VolumeLow, Ethernet, Count
};

Path icon_path(Icon icon);
const char *icon_name(Icon icon);
Icon icon_by_name(const char *name, Icon fallback = Icon::Window);
void draw_icon(Canvas &c, Icon icon, Rect area, Color color);

}

#endif
