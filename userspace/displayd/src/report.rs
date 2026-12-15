use alloc::format;
use alloc::string::String;

use display::cea::Cea;
use display::edid::{self, Edid, Interface};
use display::hdmi::{self, Encoding};
use display::{dp, infoframe};

use crate::Output;

pub fn summary(o: &Output, e: Option<&Edid>) -> String {
    let mut s = format!("{}  {}  [{}]", o.index, o.connector, o.driver);
    match e {
        Some(e) => {
            let name = e.name.clone().unwrap_or_else(|| format!("{} {:04x}", e.manufacturer, e.product));
            s.push_str(&format!("  {}  {}", name, e.interface.name()));
            if let Some(m) = e.preferred() {
                s.push_str(&format!("  {}x{}", m.width, m.height));
            }
        }
        None => s.push_str("  brak EDID"),
    }
    if let Some((w, h, bpp)) = o.current {
        s.push_str(&format!("  aktywny {w}x{h}x{bpp}"));
    }
    s
}

fn yes(b: bool) -> &'static str {
    if b { "tak" } else { "nie" }
}

fn cea(s: &mut String, c: &Cea) {
    s.push_str(&format!("\nCEA-861 rev {}: underscan {}, audio {}, YCbCr 4:4:4 {}, 4:2:2 {}\n", c.revision, yes(c.underscan), yes(c.basic_audio), yes(c.ycbcr444), yes(c.ycbcr422)));
    if let Some(h) = c.hdmi {
        let p = h.physical;
        s.push_str(&format!("  HDMI VSDB: adres CEC {}.{}.{}.{}, deep color 0x{:x}, max TMDS {} MHz, AI {}\n", p[0], p[1], p[2], p[3], h.deep_color, h.max_tmds_mhz, yes(h.ai)));
    }
    if let Some(f) = c.hdmi_forum {
        s.push_str(&format!("  HDMI Forum: max TMDS {} MHz, SCDC {}, FRL {} Gb/s\n", f.max_tmds_char_mhz, yes(f.scdc), f.max_frl_gbps));
    }
    for a in c.audio.iter() {
        s.push_str(&format!("  audio: {} {} kan. do {} kHz\n", a.format_name(), a.channels, a.max_rate_khz()));
    }
    if let Some(h) = c.hdr {
        s.push_str(&format!("  HDR: EOTF 0x{:02x}, max luminancja kod {}\n", h.eotf, h.max_luminance));
    }
    if !c.vics.is_empty() {
        let list: alloc::vec::Vec<String> = c.vics.iter().map(|v| format!("{v}")).collect();
        s.push_str(&format!("  VIC: {}\n", list.join(" ")));
    }
}

fn link(s: &mut String, e: &Edid) {
    let Some(m) = e.preferred().copied().filter(|m| m.clock_khz > 0) else { return };
    match e.interface {
        Interface::DisplayPort => {
            let caps = dp::Caps { max_rate: dp::RATE_HBR3, max_lanes: 4, ..dp::Caps::default() };
            match dp::pick_link(&caps, &m, 24) {
                Some((rate, lanes)) => s.push_str(&format!("\nDP: {} wymaga {} linii {}\n", m, lanes, dp::rate_name(rate))),
                None => s.push_str(&format!("\nDP: {m} przekracza HBR3 x4 bez DSC\n")),
            }
        }
        _ => match hdmi::plan(&m, e, 8, Encoding::Rgb) {
            Ok(l) => s.push_str(&format!(
                "\n{}: TMDS {} MHz, scrambling {}, sygnał {}\n",
                if l.hdmi { "HDMI" } else { "DVI" },
                l.tmds_char_khz / 1000,
                yes(l.scrambling),
                if l.hdmi { "HDMI" } else { "DVI" }
            )),
            Err(err) => s.push_str(&format!("\nłącze TMDS: {err:?}\n")),
        },
    }
    if e.is_hdmi() {
        let avi = infoframe::avi(&m, Encoding::Rgb, infoframe::Range::Full);
        let hex: alloc::vec::Vec<String> = avi.as_bytes().iter().map(|b| format!("{b:02x}")).collect();
        s.push_str(&format!("AVI InfoFrame: {}\n", hex.join(" ")));
    }
}

pub fn info(o: &Output, parsed: Option<&Result<Edid, edid::Error>>) -> String {
    let mut s = format!("wyjście {}: {}\nkarta: {}\nsterownik: {}\n", o.index, o.connector, o.card, o.driver);
    if o.vram_kib > 0 {
        s.push_str(&format!("pamięć wideo: {} MiB\n", o.vram_kib / 1024));
    }
    if let Some((w, h, bpp)) = o.current {
        s.push_str(&format!("aktywny tryb: {w}x{h}, {bpp} bpp\n"));
    }
    for n in o.notes.iter() {
        s.push_str(&format!("uwaga: {n}\n"));
    }
    match parsed {
        None => s.push_str("EDID: brak\n"),
        Some(Err(e)) => s.push_str(&format!("EDID: błąd {e:?}\n")),
        Some(Ok(e)) => {
            s.push_str(&format!("\nEDID {}.{}  producent {}  produkt {:04x}  rok {}\n", e.version.0, e.version.1, e.manufacturer, e.product, e.year));
            if let Some(n) = &e.name {
                s.push_str(&format!("monitor: {n}\n"));
            }
            s.push_str(&format!("złącze: {}", e.interface.name()));
            if let Some(b) = e.bpc {
                s.push_str(&format!(", {b} bit/kanał"));
            }
            s.push('\n');
            if let Some(d) = e.diagonal_inches() {
                s.push_str(&format!("wymiary: {}x{} cm (~{}\")\n", e.width_cm, e.height_cm, d));
            }
            if let Some(r) = e.range {
                s.push_str(&format!("zakres: {}-{} Hz pion, {}-{} kHz poziom, zegar do {} MHz\n", r.v_min, r.v_max, r.h_min_khz, r.h_max_khz, r.max_clock_mhz));
            }
            if let Some(m) = e.preferred() {
                s.push_str(&format!("tryb preferowany: {m}\n"));
            }
            s.push_str(&format!("trybów: {}, rozszerzeń: {}\n", e.modes.len(), e.extensions));
            for c in e.cea.iter() {
                cea(&mut s, c);
            }
            for d in e.displayid.iter() {
                s.push_str(&format!("\nDisplayID {}.{}: {} trybów\n", d.version >> 4, d.version & 0xF, d.modes.len()));
            }
            link(&mut s, e);
        }
    }
    s
}

pub fn modes(e: &Edid) -> String {
    let mut s = String::new();
    for m in e.modes.iter() {
        s.push_str(&format!("{}{}\n", m, if m.preferred { "  *" } else { "" }));
    }
    s
}
