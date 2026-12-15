// Wygenerowane przez KosixOS Studio z projektu aurora/ — zmiany wprowadzaj w projekcie.

use sys_studio::prelude::*;

static STYLES_DARK: [Style; 80] = [
    Style::DEFAULT,
    Style { look: BoxStyle { fill: Fill::Frosted(Paint::Tri { vertical: true, from: Color::rgba(255, 255, 255, 41), mid: Color::rgba(255, 255, 255, 8), to: Color::rgba(18, 24, 34, 97), at: 92 }), radius: Radii { tl: 12, tr: 12, br: 12, bl: 12 }, border: 1, border_color: Color::rgba(255, 255, 255, 56), shadow: Some(Shadow { dx: 0, dy: 6, blur: 20, color: Color::rgba(0, 0, 0, 82) }), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Between, padding: [0, 8, 0, 8], height: Len::Px(38), top: Some(Len::Px(8)), right: Some(Len::Px(10)), left: Some(Len::Px(10)), ..Style::DEFAULT },
    Style { items: Items::Center, gap: 6, grow: 1, basis_zero: true, ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(30), height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 31)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(30), height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 15)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(30), height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(30), height: Len::Px(28), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { width: Len::Px(16), height: Len::Px(16), ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(0, 0, 0, 41)), radius: Radii { tl: 9, tr: 9, br: 9, bl: 9 }, border: 1, border_color: Color::rgba(255, 255, 255, 20), ..Style::DEFAULT.look }, items: Items::Center, gap: 4, padding: [2, 4, 2, 4], ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 6, tr: 6, br: 6, bl: 6 }, border: 1, ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(24), height: Len::Px(22), color: Some(Color::hex(0xA8A0C0)), font_size: Some(12), weight: Some(Weight::Bold), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 31)), radius: Radii { tl: 6, tr: 6, br: 6, bl: 6 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(24), height: Len::Px(22), color: Some(Color::hex(0xA8A0C0)), font_size: Some(12), weight: Some(Weight::Bold), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 15)), radius: Radii { tl: 6, tr: 6, br: 6, bl: 6 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(24), height: Len::Px(22), color: Some(Color::hex(0xA8A0C0)), font_size: Some(12), weight: Some(Weight::Bold), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 6, tr: 6, br: 6, bl: 6 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(24), height: Len::Px(22), color: Some(Color::hex(0xFFFFFF)), font_size: Some(12), weight: Some(Weight::Bold), transition: 140, ..Style::DEFAULT },
    Style { grow: 1, basis_zero: true, ..Style::DEFAULT },
    Style { padding: [0, 0, 0, 8], grow: 1, basis_zero: true, color: Some(Color::hex(0xA8A0C0)), font_size: Some(13), weight: Some(Weight::Medium), ..Style::DEFAULT },
    Style { items: Items::Center, gap: 16, ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 31)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 15)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(28), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { font_size: Some(13), weight: Some(Weight::Bold), ..Style::DEFAULT },
    Style { color: Some(Color::hex(0xA8A0C0)), font_size: Some(12), ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Vertical(Color::rgba(255, 255, 255, 31), Color::rgba(255, 255, 255, 8)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 36), ..Style::DEFAULT.look }, items: Items::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(26), ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 99, tr: 99, br: 99, bl: 99 }, ..Style::DEFAULT.look }, width: Len::Px(46), height: Len::Px(6), ..Style::DEFAULT },
    Style { font_size: Some(12), weight: Some(Weight::Bold), ..Style::DEFAULT },
    Style { items: Items::Center, justify: Justify::End, gap: 8, grow: 1, basis_zero: true, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(0, 0, 0, 41)), radius: Radii { tl: 9, tr: 9, br: 9, bl: 9 }, border: 1, border_color: Color::rgba(255, 255, 255, 20), ..Style::DEFAULT.look }, items: Items::Center, gap: 2, padding: [0, 2, 0, 2], ..Style::DEFAULT },
    Style { width: Len::Px(16), height: Len::Px(16), opacity: 102, ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 5, padding: [0, 8, 0, 8], height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 31)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 5, padding: [0, 8, 0, 8], height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 15)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 5, padding: [0, 8, 0, 8], height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 5, padding: [0, 8, 0, 8], height: Len::Px(28), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Frosted(Paint::Tri { vertical: true, from: Color::rgba(255, 255, 255, 41), mid: Color::rgba(255, 255, 255, 8), to: Color::rgba(18, 24, 34, 97), at: 92 }), radius: Radii { tl: 16, tr: 16, br: 16, bl: 16 }, border: 1, border_color: Color::rgba(255, 255, 255, 56), shadow: Some(Shadow { dx: 0, dy: 10, blur: 28, color: Color::rgba(0, 0, 0, 92) }), ..Style::DEFAULT.look }, gap: 6, padding: [6, 6, 6, 6], right: Some(Len::Px(10)), ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Frosted(Paint::Tri { vertical: true, from: Color::rgba(255, 255, 255, 31), mid: Color::rgba(20, 26, 38, 143), to: Color::rgba(16, 21, 31, 158), at: 76 }), radius: Radii { tl: 14, tr: 14, br: 14, bl: 14 }, border: 1, border_color: Color::rgba(255, 255, 255, 56), shadow: Some(Shadow { dx: 0, dy: 16, blur: 40, color: Color::rgba(0, 0, 0, 102) }), ..Style::DEFAULT.look }, dir: Dir::Column, gap: 12, padding: [16, 16, 16, 16], width: Len::Px(310), top: Some(Len::Px(54)), right: Some(Len::Px(10)), ..Style::DEFAULT },
    Style { font_size: Some(15), weight: Some(Weight::Bold), ..Style::DEFAULT },
    Style { items: Items::Center, height: Len::Px(32), ..Style::DEFAULT },
    Style { width: Len::Px(44), height: Len::Px(24), ..Style::DEFAULT },
    Style { gap: 10, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x8B5CF6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 64), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x8B5CF6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x8B5CF6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::hex(0xFFFFFF), shadow: Some(Shadow { dx: 0, dy: 0, blur: 0, color: Color::hex(0x3B82F6) }), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0xFF7A59)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 64), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0xFF7A59)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0xFF7A59)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::hex(0xFFFFFF), shadow: Some(Shadow { dx: 0, dy: 0, blur: 0, color: Color::hex(0x3B82F6) }), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x14B8A6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 64), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x14B8A6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x14B8A6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::hex(0xFFFFFF), shadow: Some(Shadow { dx: 0, dy: 0, blur: 0, color: Color::hex(0x3B82F6) }), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 64), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::hex(0xFFFFFF), shadow: Some(Shadow { dx: 0, dy: 0, blur: 0, color: Color::hex(0x3B82F6) }), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0xF43F5E)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 64), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0xF43F5E)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0xF43F5E)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::hex(0xFFFFFF), shadow: Some(Shadow { dx: 0, dy: 0, blur: 0, color: Color::hex(0x3B82F6) }), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 76), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(34), color: Some(Color::hex(0xFFFFFF)), weight: Some(Weight::Bold), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(34), color: Some(Color::hex(0xFFFFFF)), weight: Some(Weight::Bold), opacity: 235, transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(34), color: Some(Color::hex(0xFFFFFF)), weight: Some(Weight::Bold), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(34), color: Some(Color::hex(0xFFFFFF)), weight: Some(Weight::Bold), opacity: 235, transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Frosted(Paint::Tri { vertical: true, from: Color::rgba(255, 255, 255, 31), mid: Color::rgba(20, 26, 38, 143), to: Color::rgba(16, 21, 31, 158), at: 76 }), radius: Radii { tl: 14, tr: 14, br: 14, bl: 14 }, border: 1, border_color: Color::rgba(255, 255, 255, 56), shadow: Some(Shadow { dx: 0, dy: 16, blur: 40, color: Color::rgba(0, 0, 0, 102) }), ..Style::DEFAULT.look }, dir: Dir::Column, gap: 12, padding: [16, 16, 16, 16], width: Len::Px(320), top: Some(Len::Px(54)), right: Some(Len::Px(10)), ..Style::DEFAULT },
    Style { items: Items::Center, gap: 10, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 15)), radius: Radii { tl: 10, tr: 10, br: 10, bl: 10 }, ..Style::DEFAULT.look }, items: Items::Center, gap: 12, padding: [0, 10, 0, 10], height: Len::Px(44), ..Style::DEFAULT },
    Style { dir: Dir::Column, justify: Justify::Center, gap: 2, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x22C55E)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, ..Style::DEFAULT.look }, width: Len::Px(8), height: Len::Px(8), ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(148, 163, 184, 178)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, ..Style::DEFAULT.look }, width: Len::Px(8), height: Len::Px(8), ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 26)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, padding: [0, 10, 0, 10], height: Len::Px(26), font_size: Some(12), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 26)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, padding: [0, 10, 0, 10], height: Len::Px(26), font_size: Some(12), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 26)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, padding: [0, 10, 0, 10], height: Len::Px(26), color: Some(Color::hex(0xFFFFFF)), font_size: Some(12), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, ..Style::DEFAULT.look }, items: Items::Center, gap: 10, padding: [0, 10, 0, 10], height: Len::Px(36), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 31)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, gap: 10, padding: [0, 10, 0, 10], height: Len::Px(36), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 15)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, gap: 10, padding: [0, 10, 0, 10], height: Len::Px(36), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, gap: 10, padding: [0, 10, 0, 10], height: Len::Px(36), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { width: Len::Pct(100), height: Len::Px(24), ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 99, tr: 99, br: 99, bl: 99 }, ..Style::DEFAULT.look }, width: Len::Pct(100), height: Len::Px(6), ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Frosted(Paint::Tri { vertical: true, from: Color::rgba(255, 255, 255, 31), mid: Color::rgba(20, 26, 38, 143), to: Color::rgba(16, 21, 31, 158), at: 76 }), radius: Radii { tl: 14, tr: 14, br: 14, bl: 14 }, border: 1, border_color: Color::rgba(255, 255, 255, 56), shadow: Some(Shadow { dx: 0, dy: 16, blur: 40, color: Color::rgba(0, 0, 0, 102) }), ..Style::DEFAULT.look }, dir: Dir::Column, gap: 4, padding: [8, 8, 8, 8], width: Len::Px(230), top: Some(Len::Px(54)), right: Some(Len::Px(10)), ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, ..Style::DEFAULT.look }, items: Items::Center, gap: 10, padding: [0, 10, 0, 10], height: Len::Px(36), color: Some(Color::hex(0xFF5F57)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 31)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, gap: 10, padding: [0, 10, 0, 10], height: Len::Px(36), color: Some(Color::hex(0xFF5F57)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 15)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, gap: 10, padding: [0, 10, 0, 10], height: Len::Px(36), color: Some(Color::hex(0xFF5F57)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Frosted(Paint::Tri { vertical: true, from: Color::rgba(255, 255, 255, 31), mid: Color::rgba(20, 26, 38, 143), to: Color::rgba(16, 21, 31, 158), at: 76 }), radius: Radii { tl: 14, tr: 14, br: 14, bl: 14 }, border: 1, border_color: Color::rgba(255, 255, 255, 56), shadow: Some(Shadow { dx: 0, dy: 16, blur: 40, color: Color::rgba(0, 0, 0, 102) }), ..Style::DEFAULT.look }, dir: Dir::Column, items: Items::Center, gap: 12, padding: [16, 16, 16, 16], margin_auto: 3, width: Len::Px(290), top: Some(Len::Px(54)), right: Some(Len::Px(0)), left: Some(Len::Px(0)), ..Style::DEFAULT },
    Style { font_size: Some(34), weight: Some(Weight::Bold), ..Style::DEFAULT },
    Style { color: Some(Color::hex(0xA8A0C0)), font_size: Some(13), ..Style::DEFAULT },
    Style { top: Some(Len::Px(48)), right: Some(Len::Px(12)), ..Style::DEFAULT },
];

static STYLES_LIGHT: [Style; 80] = [
    Style::DEFAULT,
    Style { look: BoxStyle { fill: Fill::Frosted(Paint::Tri { vertical: true, from: Color::rgba(255, 255, 255, 184), mid: Color::rgba(255, 255, 255, 107), to: Color::rgba(226, 234, 246, 122), at: 102 }), radius: Radii { tl: 12, tr: 12, br: 12, bl: 12 }, border: 1, border_color: Color::rgba(255, 255, 255, 173), shadow: Some(Shadow { dx: 0, dy: 6, blur: 18, color: Color::rgba(15, 23, 42, 31) }), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Between, padding: [0, 8, 0, 8], height: Len::Px(38), top: Some(Len::Px(8)), right: Some(Len::Px(10)), left: Some(Len::Px(10)), ..Style::DEFAULT },
    Style { items: Items::Center, gap: 6, grow: 1, basis_zero: true, ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(30), height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 31)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(30), height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 15)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(30), height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(30), height: Len::Px(28), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { width: Len::Px(16), height: Len::Px(16), ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(0, 0, 0, 41)), radius: Radii { tl: 9, tr: 9, br: 9, bl: 9 }, border: 1, border_color: Color::rgba(255, 255, 255, 20), ..Style::DEFAULT.look }, items: Items::Center, gap: 4, padding: [2, 4, 2, 4], ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 6, tr: 6, br: 6, bl: 6 }, border: 1, ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(24), height: Len::Px(22), color: Some(Color::hex(0x6A6480)), font_size: Some(12), weight: Some(Weight::Bold), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 31)), radius: Radii { tl: 6, tr: 6, br: 6, bl: 6 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(24), height: Len::Px(22), color: Some(Color::hex(0x6A6480)), font_size: Some(12), weight: Some(Weight::Bold), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 15)), radius: Radii { tl: 6, tr: 6, br: 6, bl: 6 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(24), height: Len::Px(22), color: Some(Color::hex(0x6A6480)), font_size: Some(12), weight: Some(Weight::Bold), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 6, tr: 6, br: 6, bl: 6 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(24), height: Len::Px(22), color: Some(Color::hex(0xFFFFFF)), font_size: Some(12), weight: Some(Weight::Bold), transition: 140, ..Style::DEFAULT },
    Style { grow: 1, basis_zero: true, ..Style::DEFAULT },
    Style { padding: [0, 0, 0, 8], grow: 1, basis_zero: true, color: Some(Color::hex(0x6A6480)), font_size: Some(13), weight: Some(Weight::Medium), ..Style::DEFAULT },
    Style { items: Items::Center, gap: 16, ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 31)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 15)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(28), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { font_size: Some(13), weight: Some(Weight::Bold), ..Style::DEFAULT },
    Style { color: Some(Color::hex(0x6A6480)), font_size: Some(12), ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Vertical(Color::rgba(255, 255, 255, 31), Color::rgba(255, 255, 255, 8)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 36), ..Style::DEFAULT.look }, items: Items::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(26), ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 99, tr: 99, br: 99, bl: 99 }, ..Style::DEFAULT.look }, width: Len::Px(46), height: Len::Px(6), ..Style::DEFAULT },
    Style { font_size: Some(12), weight: Some(Weight::Bold), ..Style::DEFAULT },
    Style { items: Items::Center, justify: Justify::End, gap: 8, grow: 1, basis_zero: true, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(0, 0, 0, 41)), radius: Radii { tl: 9, tr: 9, br: 9, bl: 9 }, border: 1, border_color: Color::rgba(255, 255, 255, 20), ..Style::DEFAULT.look }, items: Items::Center, gap: 2, padding: [0, 2, 0, 2], ..Style::DEFAULT },
    Style { width: Len::Px(16), height: Len::Px(16), opacity: 102, ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 5, padding: [0, 8, 0, 8], height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 31)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 5, padding: [0, 8, 0, 8], height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 15)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 5, padding: [0, 8, 0, 8], height: Len::Px(28), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 5, padding: [0, 8, 0, 8], height: Len::Px(28), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Frosted(Paint::Tri { vertical: true, from: Color::rgba(255, 255, 255, 184), mid: Color::rgba(255, 255, 255, 107), to: Color::rgba(226, 234, 246, 122), at: 102 }), radius: Radii { tl: 16, tr: 16, br: 16, bl: 16 }, border: 1, border_color: Color::rgba(255, 255, 255, 184), shadow: Some(Shadow { dx: 0, dy: 10, blur: 28, color: Color::rgba(0, 0, 0, 92) }), ..Style::DEFAULT.look }, gap: 6, padding: [6, 6, 6, 6], right: Some(Len::Px(10)), ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Frosted(Paint::Tri { vertical: true, from: Color::rgba(255, 255, 255, 209), mid: Color::rgba(242, 246, 252, 158), to: Color::rgba(226, 234, 246, 168), at: 76 }), radius: Radii { tl: 14, tr: 14, br: 14, bl: 14 }, border: 1, border_color: Color::rgba(255, 255, 255, 199), shadow: Some(Shadow { dx: 0, dy: 16, blur: 40, color: Color::rgba(0, 0, 0, 102) }), ..Style::DEFAULT.look }, dir: Dir::Column, gap: 12, padding: [16, 16, 16, 16], width: Len::Px(310), top: Some(Len::Px(54)), right: Some(Len::Px(10)), ..Style::DEFAULT },
    Style { font_size: Some(15), weight: Some(Weight::Bold), ..Style::DEFAULT },
    Style { items: Items::Center, height: Len::Px(32), ..Style::DEFAULT },
    Style { width: Len::Px(44), height: Len::Px(24), ..Style::DEFAULT },
    Style { gap: 10, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x8B5CF6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 64), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x8B5CF6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x8B5CF6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::hex(0xFFFFFF), shadow: Some(Shadow { dx: 0, dy: 0, blur: 0, color: Color::hex(0x3B82F6) }), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0xFF7A59)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 64), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0xFF7A59)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0xFF7A59)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::hex(0xFFFFFF), shadow: Some(Shadow { dx: 0, dy: 0, blur: 0, color: Color::hex(0x3B82F6) }), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x14B8A6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 64), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x14B8A6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x14B8A6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::hex(0xFFFFFF), shadow: Some(Shadow { dx: 0, dy: 0, blur: 0, color: Color::hex(0x3B82F6) }), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 64), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::hex(0xFFFFFF), shadow: Some(Shadow { dx: 0, dy: 0, blur: 0, color: Color::hex(0x3B82F6) }), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0xF43F5E)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 64), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0xF43F5E)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0xF43F5E)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, border: 2, border_color: Color::hex(0xFFFFFF), shadow: Some(Shadow { dx: 0, dy: 0, blur: 0, color: Color::hex(0x3B82F6) }), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, width: Len::Px(26), height: Len::Px(26), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 76), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(34), color: Some(Color::hex(0xFFFFFF)), weight: Some(Weight::Bold), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(34), color: Some(Color::hex(0xFFFFFF)), weight: Some(Weight::Bold), opacity: 235, transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(34), color: Some(Color::hex(0xFFFFFF)), weight: Some(Weight::Bold), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 8, padding: [0, 10, 0, 10], height: Len::Px(34), color: Some(Color::hex(0xFFFFFF)), weight: Some(Weight::Bold), opacity: 235, transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Frosted(Paint::Tri { vertical: true, from: Color::rgba(255, 255, 255, 209), mid: Color::rgba(242, 246, 252, 158), to: Color::rgba(226, 234, 246, 168), at: 76 }), radius: Radii { tl: 14, tr: 14, br: 14, bl: 14 }, border: 1, border_color: Color::rgba(255, 255, 255, 199), shadow: Some(Shadow { dx: 0, dy: 16, blur: 40, color: Color::rgba(0, 0, 0, 102) }), ..Style::DEFAULT.look }, dir: Dir::Column, gap: 12, padding: [16, 16, 16, 16], width: Len::Px(320), top: Some(Len::Px(54)), right: Some(Len::Px(10)), ..Style::DEFAULT },
    Style { items: Items::Center, gap: 10, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(15, 23, 42, 13)), radius: Radii { tl: 10, tr: 10, br: 10, bl: 10 }, ..Style::DEFAULT.look }, items: Items::Center, gap: 12, padding: [0, 10, 0, 10], height: Len::Px(44), ..Style::DEFAULT },
    Style { dir: Dir::Column, justify: Justify::Center, gap: 2, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x22C55E)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, ..Style::DEFAULT.look }, width: Len::Px(8), height: Len::Px(8), ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(148, 163, 184, 178)), radius: Radii { tl: 9999, tr: 9999, br: 9999, bl: 9999 }, ..Style::DEFAULT.look }, width: Len::Px(8), height: Len::Px(8), ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 26)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, padding: [0, 10, 0, 10], height: Len::Px(26), font_size: Some(12), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 26)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, padding: [0, 10, 0, 10], height: Len::Px(26), font_size: Some(12), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 26)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, justify: Justify::Center, gap: 6, padding: [0, 10, 0, 10], height: Len::Px(26), color: Some(Color::hex(0xFFFFFF)), font_size: Some(12), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, ..Style::DEFAULT.look }, items: Items::Center, gap: 10, padding: [0, 10, 0, 10], height: Len::Px(36), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 31)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, gap: 10, padding: [0, 10, 0, 10], height: Len::Px(36), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 15)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, gap: 10, padding: [0, 10, 0, 10], height: Len::Px(36), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::hex(0x3B82F6)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 89), ..Style::DEFAULT.look }, items: Items::Center, gap: 10, padding: [0, 10, 0, 10], height: Len::Px(36), color: Some(Color::hex(0xFFFFFF)), transition: 140, ..Style::DEFAULT },
    Style { width: Len::Pct(100), height: Len::Px(24), ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 99, tr: 99, br: 99, bl: 99 }, ..Style::DEFAULT.look }, width: Len::Pct(100), height: Len::Px(6), ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Frosted(Paint::Tri { vertical: true, from: Color::rgba(255, 255, 255, 209), mid: Color::rgba(242, 246, 252, 158), to: Color::rgba(226, 234, 246, 168), at: 76 }), radius: Radii { tl: 14, tr: 14, br: 14, bl: 14 }, border: 1, border_color: Color::rgba(255, 255, 255, 199), shadow: Some(Shadow { dx: 0, dy: 16, blur: 40, color: Color::rgba(0, 0, 0, 102) }), ..Style::DEFAULT.look }, dir: Dir::Column, gap: 4, padding: [8, 8, 8, 8], width: Len::Px(230), top: Some(Len::Px(54)), right: Some(Len::Px(10)), ..Style::DEFAULT },
    Style { look: BoxStyle { radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, ..Style::DEFAULT.look }, items: Items::Center, gap: 10, padding: [0, 10, 0, 10], height: Len::Px(36), color: Some(Color::hex(0xE5484D)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 31)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, gap: 10, padding: [0, 10, 0, 10], height: Len::Px(36), color: Some(Color::hex(0xE5484D)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Solid(Color::rgba(255, 255, 255, 15)), radius: Radii { tl: 8, tr: 8, br: 8, bl: 8 }, border: 1, border_color: Color::rgba(255, 255, 255, 46), ..Style::DEFAULT.look }, items: Items::Center, gap: 10, padding: [0, 10, 0, 10], height: Len::Px(36), color: Some(Color::hex(0xE5484D)), transition: 140, ..Style::DEFAULT },
    Style { look: BoxStyle { fill: Fill::Frosted(Paint::Tri { vertical: true, from: Color::rgba(255, 255, 255, 209), mid: Color::rgba(242, 246, 252, 158), to: Color::rgba(226, 234, 246, 168), at: 76 }), radius: Radii { tl: 14, tr: 14, br: 14, bl: 14 }, border: 1, border_color: Color::rgba(255, 255, 255, 199), shadow: Some(Shadow { dx: 0, dy: 16, blur: 40, color: Color::rgba(0, 0, 0, 102) }), ..Style::DEFAULT.look }, dir: Dir::Column, items: Items::Center, gap: 12, padding: [16, 16, 16, 16], margin_auto: 3, width: Len::Px(290), top: Some(Len::Px(54)), right: Some(Len::Px(0)), left: Some(Len::Px(0)), ..Style::DEFAULT },
    Style { font_size: Some(34), weight: Some(Weight::Bold), ..Style::DEFAULT },
    Style { color: Some(Color::hex(0x6A6480)), font_size: Some(13), ..Style::DEFAULT },
    Style { top: Some(Len::Px(48)), right: Some(Len::Px(12)), ..Style::DEFAULT },
];

pub fn spec() -> Spec {
    Spec {
        name: "Aurora",
        wallpaper: "nebula: 3",
        fit: "fill",
        dark: true,
        workspaces: 4,
        utc_offset_min: 60,
        theme: [ThemeVars {
            background: Some(Color::hex(0x100C1C)),
            surface: Some(Color::hex(0x2A2240)),
            surface_alt: Some(Color::hex(0x221B36)),
            glass: Some(Color::rgba(30, 24, 48, 200)),
            border: Some(Color::rgba(255, 255, 255, 64)),
            hover: Some(Color::rgba(255, 255, 255, 28)),
            pressed: Some(Color::rgba(255, 255, 255, 48)),
            text: Some(Color::hex(0xF0ECFA)),
            text_dim: Some(Color::hex(0xA8A0C0)),
            accent: Some(Color::hex(0x3B82F6)),
            on_accent: Some(Color::hex(0xFFFFFF)),
            danger: Some(Color::hex(0xFF5F57)),
            shadow: Some(Color::rgba(0, 0, 0, 144)),
            radius: Some(12),
            radius_small: Some(8),
            font: Some(14),
            font_small: Some(12),
            font_title: Some(18),
            blur: Some(26),
            animations: Some(true),
            buttons_right: Some(false),
        }, ThemeVars {
            background: Some(Color::hex(0xE9E6F2)),
            surface: Some(Color::hex(0xFFFFFF)),
            surface_alt: Some(Color::hex(0xF3F1F8)),
            glass: Some(Color::rgba(250, 248, 255, 200)),
            border: Some(Color::rgba(32, 16, 64, 48)),
            hover: Some(Color::rgba(32, 16, 64, 20)),
            pressed: Some(Color::rgba(32, 16, 64, 38)),
            text: Some(Color::hex(0x1E1830)),
            text_dim: Some(Color::hex(0x6A6480)),
            accent: Some(Color::hex(0x3B82F6)),
            on_accent: Some(Color::hex(0xFFFFFF)),
            danger: Some(Color::hex(0xE5484D)),
            shadow: Some(Color::rgba(32, 16, 64, 80)),
            radius: Some(12),
            radius_small: Some(8),
            font: Some(14),
            font_small: Some(12),
            font_title: Some(18),
            blur: Some(26),
            animations: Some(true),
            buttons_right: Some(false),
        }],
        window: [Some(WindowLook { body: [0x1CFFFFFF, 0x6B18202E, 0x7A0F141E], body_at: 66, header: [0x1AFFFFFF, 0x10FFFFFF, 0x05FFFFFF], header_at: 128, separator: 0x1FFFFFFF, border: 0x38FFFFFF, title: 0xFFF0ECFA, radius: 14, flags: 3 }), Some(WindowLook { body: [0xC2FFFFFF, 0x85F0F5FC, 0x8FE0E8F5], body_at: 71, header: [0x1AFFFFFF, 0x10FFFFFF, 0x05FFFFFF], header_at: 128, separator: 0x1FFFFFFF, border: 0xBDFFFFFF, title: 0xFF1E1830, radius: 14, flags: 3 })],
        styles: [&STYLES_DARK, &STYLES_LIGHT],
        layers: vec![
        Layer {
            node: Node::new(Kind::Box, [1, 1, 1, 1, 1])
                .child(Node::new(Kind::Box, [2, 2, 2, 2, 2])
                    .child(Node::new(Kind::Box, [3, 4, 5, 6, 6])
                        .child(Node::new(Kind::Icon(IconSrc::Named(Icon::Apps)), [7, 7, 7, 7, 7]))
                        .on_click(7)
                        .tooltip(&[Part::Lit("Aplikacje")]))
                    .child(Node::new(Kind::Box, [8, 8, 8, 8, 8])
                        .child(Node::new(Kind::Each(0), [0; 5])
                            .child(Node::new(Kind::Box, [9, 10, 11, 12, 12])
                                .child(Node::new(Kind::Text(&[Part::Expr(2, "")]), [0; 5]))
                                .on_click(8)
                                .checked_if(1))))
                    .child(Node::new(Kind::Box, [13, 13, 13, 13, 13]))
                    .child(Node::new(Kind::Text(&[Part::Expr(3, "")]), [14, 14, 14, 14, 14])))
                .child(Node::new(Kind::Box, [15, 15, 15, 15, 15])
                    .child(Node::new(Kind::Box, [16, 17, 18, 19, 19])
                        .child(Node::new(Kind::Text(&[Part::Expr(4, "")]), [20, 20, 20, 20, 20]))
                        .child(Node::new(Kind::Text(&[Part::Expr(5, "")]), [21, 21, 21, 21, 21]))
                        .on_click(9))
                    .child(Node::new(Kind::Box, [13, 13, 13, 13, 13]))
                    .child(Node::new(Kind::Box, [22, 22, 22, 22, 22])
                        .child(Node::new(Kind::Icon(IconSrc::Named(Icon::Monitor)), [7, 7, 7, 7, 7]))
                        .child(Node::new(Kind::Progress { value: 9, max: 100 }, [23, 23, 23, 23, 23]))
                        .child(Node::new(Kind::Text(&[Part::Expr(10, ""), Part::Lit("%")]), [24, 24, 24, 24, 24]))
                        .tooltip(&[Part::Lit("RAM "), Part::Expr(6, ""), Part::Lit("/"), Part::Expr(7, ""), Part::Lit(" MB • Uptime "), Part::Expr(8, "")])))
                .child(Node::new(Kind::Box, [25, 25, 25, 25, 25])
                    .child(Node::new(Kind::Box, [13, 13, 13, 13, 13]))
                    .child(Node::new(Kind::Box, [26, 26, 26, 26, 26])
                        .child(Node::new(Kind::Box, [3, 4, 5, 6, 6])
                            .child(Node::new(Kind::Icon(IconSrc::Expr(13)), [7, 7, 7, 7, 7])
                                .show_if(14))
                            .child(Node::new(Kind::Icon(IconSrc::Expr(15)), [27, 27, 27, 27, 27])
                                .show_if(16))
                            .on_click(10)
                            .checked_if(11)
                            .tooltip(&[Part::Expr(12, "")]))
                        .child(Node::new(Kind::Box, [3, 4, 5, 6, 6])
                            .child(Node::new(Kind::Icon(IconSrc::Named(Icon::Bluetooth)), [7, 7, 7, 7, 7])
                                .show_if(20))
                            .child(Node::new(Kind::Icon(IconSrc::Named(Icon::Bluetooth)), [27, 27, 27, 27, 27])
                                .show_if(21))
                            .on_click(11)
                            .show_if(17)
                            .checked_if(18)
                            .tooltip(&[Part::Lit("Bluetooth: "), Part::Expr(19, "")]))
                        .child(Node::new(Kind::Box, [3, 4, 5, 6, 6])
                            .child(Node::new(Kind::Icon(IconSrc::Expr(25)), [7, 7, 7, 7, 7]))
                            .on_click(12)
                            .on_right_click(13)
                            .checked_if(22)
                            .tooltip(&[Part::Lit("Głośność "), Part::Expr(23, ""), Part::Lit("%"), Part::Expr(24, "")]))
                        .child(Node::new(Kind::Box, [28, 29, 30, 31, 31])
                            .child(Node::new(Kind::Icon(IconSrc::Named(Icon::Battery)), [7, 7, 7, 7, 7]))
                            .child(Node::new(Kind::Text(&[Part::Expr(29, ""), Part::Lit("%")]), [24, 24, 24, 24, 24]))
                            .on_click(14)
                            .show_if(26)
                            .checked_if(27)
                            .tooltip(&[Part::Expr(28, "")])))
                    .child(Node::new(Kind::Box, [3, 4, 5, 6, 6])
                        .child(Node::new(Kind::Icon(IconSrc::Named(Icon::Settings)), [7, 7, 7, 7, 7]))
                        .on_click(15)
                        .checked_if(30)
                        .tooltip(&[Part::Lit("Szybkie ustawienia")]))
                    .child(Node::new(Kind::Box, [3, 4, 5, 6, 6])
                        .child(Node::new(Kind::Icon(IconSrc::Named(Icon::Power)), [7, 7, 7, 7, 7]))
                        .on_click(16)
                        .checked_if(31)
                        .tooltip(&[Part::Lit("Zasilanie")]))),
            kind: LayerKind::Static,
            reserve: true,
        },
        Layer {
            node: Node::new(Kind::Box, [32, 32, 32, 32, 32]),
            kind: LayerKind::Dock(DockSpec { edge: "right", tile: 36, magnify: 16, margin: 10, autohide: false, launcher: true, indicator: Some(Color::hex(0xC4A8FF)), pinned: &[] }),
            reserve: false,
        },
        Layer {
            node: Node::new(Kind::Box, [33, 33, 33, 33, 33])
                .child(Node::new(Kind::Text(&[Part::Lit("Szybkie ustawienia")]), [34, 34, 34, 34, 34]))
                .child(Node::new(Kind::Box, [35, 35, 35, 35, 35])
                    .child(Node::new(Kind::Text(&[Part::Lit("Tryb ciemny")]), [0, 0, 0, 0, 0]))
                    .child(Node::new(Kind::Box, [13, 13, 13, 13, 13]))
                    .child(Node::new(Kind::Toggle(0), [36, 36, 36, 36, 36])
                        .on_change(17)))
                .child(Node::new(Kind::Text(&[Part::Lit("Kolor akcentu")]), [21, 21, 21, 21, 21]))
                .child(Node::new(Kind::Box, [37, 37, 37, 37, 37])
                    .child(Node::new(Kind::Box, [38, 39, 39, 40, 40])
                        .on_click(18)
                        .checked_if(32))
                    .child(Node::new(Kind::Box, [41, 42, 42, 43, 43])
                        .on_click(19)
                        .checked_if(33))
                    .child(Node::new(Kind::Box, [44, 45, 45, 46, 46])
                        .on_click(20)
                        .checked_if(34))
                    .child(Node::new(Kind::Box, [47, 48, 48, 49, 49])
                        .on_click(21)
                        .checked_if(35))
                    .child(Node::new(Kind::Box, [50, 51, 51, 52, 52])
                        .on_click(22)
                        .checked_if(36)))
                .child(Node::new(Kind::Box, [53, 54, 54, 55, 56])
                    .child(Node::new(Kind::Icon(IconSrc::Named(Icon::Image)), [7, 7, 7, 7, 7]))
                    .child(Node::new(Kind::Text(&[Part::Lit("Zmień tapetę")]), [0, 0, 0, 0, 0]))
                    .on_click(23)),
            kind: LayerKind::Popup { name: "quick", autoclose: true },
            reserve: false,
        },
        Layer {
            node: Node::new(Kind::Box, [57, 57, 57, 57, 57])
                .child(Node::new(Kind::Box, [58, 58, 58, 58, 58])
                    .child(Node::new(Kind::Icon(IconSrc::Expr(37)), [7, 7, 7, 7, 7]))
                    .child(Node::new(Kind::Text(&[Part::Lit("Sieć")]), [34, 34, 34, 34, 34]))
                    .child(Node::new(Kind::Box, [13, 13, 13, 13, 13]))
                    .child(Node::new(Kind::Text(&[Part::Expr(38, "")]), [21, 21, 21, 21, 21])))
                .child(Node::new(Kind::Each(39), [0; 5])
                    .child(Node::new(Kind::Box, [59, 59, 59, 59, 59])
                        .child(Node::new(Kind::Icon(IconSrc::Expr(40)), [7, 7, 7, 7, 7]))
                        .child(Node::new(Kind::Box, [60, 60, 60, 60, 60])
                            .child(Node::new(Kind::Text(&[Part::Expr(41, "")]), [0, 0, 0, 0, 0]))
                            .child(Node::new(Kind::Text(&[Part::Expr(42, "")]), [21, 21, 21, 21, 21])))
                        .child(Node::new(Kind::Box, [13, 13, 13, 13, 13]))
                        .child(Node::new(Kind::Box, [61, 61, 61, 61, 61])
                            .show_if(43))
                        .child(Node::new(Kind::Box, [62, 62, 62, 62, 62])
                            .show_if(44))))
                .child(Node::new(Kind::Text(&[Part::Lit("Brak działającej karty sieciowej. Podłącz kabel albo telefon z tetheringiem USB.")]), [21, 21, 21, 21, 21])
                    .show_if(45))
                .child(Node::new(Kind::Box, [59, 59, 59, 59, 59])
                    .child(Node::new(Kind::Icon(IconSrc::Named(Icon::Bluetooth)), [7, 7, 7, 7, 7]))
                    .child(Node::new(Kind::Box, [60, 60, 60, 60, 60])
                        .child(Node::new(Kind::Text(&[Part::Lit("Bluetooth")]), [0, 0, 0, 0, 0]))
                        .child(Node::new(Kind::Text(&[Part::Expr(47, "")]), [21, 21, 21, 21, 21])))
                    .child(Node::new(Kind::Box, [13, 13, 13, 13, 13]))
                    .child(Node::new(Kind::Box, [63, 64, 64, 65, 65])
                        .child(Node::new(Kind::Text(&[Part::Lit("Szukaj")]), [0; 5]))
                        .on_click(24)
                        .show_if(48))
                    .show_if(46))
                .child(Node::new(Kind::Box, [66, 67, 68, 69, 69])
                    .child(Node::new(Kind::Icon(IconSrc::Named(Icon::Settings)), [7, 7, 7, 7, 7]))
                    .child(Node::new(Kind::Text(&[Part::Lit("Ustawienia sieci")]), [0, 0, 0, 0, 0]))
                    .on_click(25)),
            kind: LayerKind::Popup { name: "network", autoclose: true },
            reserve: false,
        },
        Layer {
            node: Node::new(Kind::Box, [57, 57, 57, 57, 57])
                .child(Node::new(Kind::Box, [58, 58, 58, 58, 58])
                    .child(Node::new(Kind::Icon(IconSrc::Expr(49)), [7, 7, 7, 7, 7]))
                    .child(Node::new(Kind::Text(&[Part::Lit("Dźwięk")]), [34, 34, 34, 34, 34]))
                    .child(Node::new(Kind::Box, [13, 13, 13, 13, 13]))
                    .child(Node::new(Kind::Text(&[Part::Expr(50, ""), Part::Lit("%")]), [0, 0, 0, 0, 0])))
                .child(Node::new(Kind::Slider { var: 1, min: 0, max: 100 }, [70, 70, 70, 70, 70])
                    .on_change(26))
                .child(Node::new(Kind::Box, [35, 35, 35, 35, 35])
                    .child(Node::new(Kind::Text(&[Part::Lit("Wycisz")]), [0, 0, 0, 0, 0]))
                    .child(Node::new(Kind::Box, [13, 13, 13, 13, 13]))
                    .child(Node::new(Kind::Toggle(4), [36, 36, 36, 36, 36])
                        .on_change(27)))
                .child(Node::new(Kind::Text(&[Part::Lit("Brak karty dźwiękowej albo usługa soundd nie działa.")]), [21, 21, 21, 21, 21])
                    .show_if(51))
                .child(Node::new(Kind::Box, [66, 67, 68, 69, 69])
                    .child(Node::new(Kind::Icon(IconSrc::Named(Icon::Music)), [7, 7, 7, 7, 7]))
                    .child(Node::new(Kind::Text(&[Part::Lit("Muzyka")]), [0, 0, 0, 0, 0]))
                    .on_click(28)),
            kind: LayerKind::Popup { name: "sound", autoclose: true },
            reserve: false,
        },
        Layer {
            node: Node::new(Kind::Box, [57, 57, 57, 57, 57])
                .child(Node::new(Kind::Box, [58, 58, 58, 58, 58])
                    .child(Node::new(Kind::Icon(IconSrc::Named(Icon::Battery)), [7, 7, 7, 7, 7]))
                    .child(Node::new(Kind::Text(&[Part::Lit("Bateria")]), [34, 34, 34, 34, 34]))
                    .child(Node::new(Kind::Box, [13, 13, 13, 13, 13]))
                    .child(Node::new(Kind::Text(&[Part::Expr(52, ""), Part::Lit("%")]), [0, 0, 0, 0, 0])))
                .child(Node::new(Kind::Progress { value: 53, max: 100 }, [71, 71, 71, 71, 71]))
                .child(Node::new(Kind::Text(&[Part::Expr(54, "")]), [21, 21, 21, 21, 21])),
            kind: LayerKind::Popup { name: "battery", autoclose: true },
            reserve: false,
        },
        Layer {
            node: Node::new(Kind::Box, [72, 72, 72, 72, 72])
                .child(Node::new(Kind::Text(&[Part::Lit("Działa od "), Part::Expr(55, "")]), [21, 21, 21, 21, 21]))
                .child(Node::new(Kind::Box, [66, 67, 68, 69, 69])
                    .child(Node::new(Kind::Icon(IconSrc::Named(Icon::Info)), [7, 7, 7, 7, 7]))
                    .child(Node::new(Kind::Text(&[Part::Lit("O systemie")]), [0, 0, 0, 0, 0]))
                    .on_click(29))
                .child(Node::new(Kind::Box, [66, 67, 68, 69, 69])
                    .child(Node::new(Kind::Icon(IconSrc::Named(Icon::ChevronRight)), [7, 7, 7, 7, 7]))
                    .child(Node::new(Kind::Text(&[Part::Lit("Uruchom ponownie")]), [0, 0, 0, 0, 0]))
                    .on_click(30))
                .child(Node::new(Kind::Box, [73, 74, 75, 69, 69])
                    .child(Node::new(Kind::Icon(IconSrc::Named(Icon::Power)), [7, 7, 7, 7, 7]))
                    .child(Node::new(Kind::Text(&[Part::Lit("Wyłącz system")]), [0, 0, 0, 0, 0]))
                    .on_click(31)),
            kind: LayerKind::Popup { name: "power", autoclose: true },
            reserve: false,
        },
        Layer {
            node: Node::new(Kind::Box, [76, 76, 76, 76, 76])
                .child(Node::new(Kind::Text(&[Part::Expr(56, "")]), [77, 77, 77, 77, 77]))
                .child(Node::new(Kind::Text(&[Part::Expr(57, "")]), [78, 78, 78, 78, 78])),
            kind: LayerKind::Popup { name: "calendar", autoclose: true },
            reserve: false,
        },
        Layer {
            node: Node::new(Kind::Box, [0, 0, 0, 0, 0]),
            kind: LayerKind::Launcher,
            reserve: false,
        },
        Layer {
            node: Node::new(Kind::Box, [79, 79, 79, 79, 79]),
            kind: LayerKind::Toasts,
            reserve: false,
        },
        ],
        events: Events {
            start: Some(0),
            windows: None,
            super_key: None,
            timers: &[(2000, 1)],
            binds: &[(8, 0x14, 2), (8, 0x1E, 3), (8, 0x1F, 4), (8, 0x20, 5), (8, 0x21, 6)],
        },
    }
}
