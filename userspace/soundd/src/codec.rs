//! Walks a codec's widget graph from its output pins back to a DAC and
//! switches every node on that path on.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::hda::{Controller, FORMAT_48K_S16_STEREO};

const GET_PARAMETER: u32 = 0xF00;
const GET_CONNECTIONS: u32 = 0xF02;
const GET_CONFIG_DEFAULT: u32 = 0xF1C;
const GET_PIN_SENSE: u32 = 0xF09;
const SET_SELECT: u32 = 0x701;
const SET_POWER: u32 = 0x705;
const SET_STREAM: u32 = 0x706;
const SET_PIN_CONTROL: u32 = 0x707;
const SET_EAPD: u32 = 0x70C;
const SET_FORMAT: u32 = 0x2;
const SET_AMP: u32 = 0x3;

const PARAM_NODES: u32 = 0x04;
const PARAM_GROUP_TYPE: u32 = 0x05;
const PARAM_WIDGET_CAPS: u32 = 0x09;
const PARAM_PIN_CAPS: u32 = 0x0C;
const PARAM_CONNECTIONS: u32 = 0x0E;
const PARAM_OUT_AMP: u32 = 0x12;

const GROUP_AUDIO: u32 = 1;
const PIN_OUT: u32 = 0x40;
const PIN_HEADPHONE: u32 = 0x80;
const EAPD_ON: u32 = 0x02;
const MAX_DEPTH: usize = 6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Output,
    Input,
    Mixer,
    Selector,
    Pin,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Jack {
    LineOut,
    Speaker,
    Headphone,
}

impl Jack {
    pub fn name(self) -> &'static str {
        match self {
            Jack::LineOut => "wyjście liniowe",
            Jack::Speaker => "głośniki",
            Jack::Headphone => "słuchawki",
        }
    }
}

struct Widget {
    nid: u8,
    kind: Kind,
    caps: u32,
    connections: Vec<u8>,
    jack: Option<Jack>,
    pin_caps: u32,
}

impl Widget {
    fn has_out_amp(&self) -> bool {
        self.caps & (1 << 2) != 0
    }

    fn has_in_amp(&self) -> bool {
        self.caps & (1 << 1) != 0
    }

    fn has_power(&self) -> bool {
        self.caps & (1 << 10) != 0
    }
}

pub struct Output {
    pub jack: Jack,
    pub pin: u8,
    pub path: Vec<u8>,
    pub detects_presence: bool,
}

pub struct Codec {
    pub address: u8,
    pub afg: u8,
    widgets: Vec<Widget>,
    pub outputs: Vec<Output>,
}

fn kind_of(caps: u32) -> Kind {
    match (caps >> 20) & 0xF {
        0 => Kind::Output,
        1 => Kind::Input,
        2 => Kind::Mixer,
        3 => Kind::Selector,
        4 => Kind::Pin,
        _ => Kind::Other,
    }
}

fn jack_of(config: u32) -> Option<Jack> {
    let connected = (config >> 30) & 3 != 1;
    match (config >> 20) & 0xF {
        0 if connected => Some(Jack::LineOut),
        1 if connected => Some(Jack::Speaker),
        2 if connected => Some(Jack::Headphone),
        _ => None,
    }
}

fn param(hc: &mut Controller, codec: u8, nid: u8, which: u32) -> u32 {
    hc.command(codec, nid, GET_PARAMETER << 8 | which).unwrap_or(0)
}

fn connection_list(hc: &mut Controller, codec: u8, nid: u8) -> Vec<u8> {
    let info = param(hc, codec, nid, PARAM_CONNECTIONS);
    let len = (info & 0x7F) as usize;
    let long = info & 0x80 != 0;
    let per_word = if long { 2 } else { 4 };
    let bits = if long { 16 } else { 8 };
    let mut out: Vec<u8> = Vec::new();
    let mut index = 0;
    while index < len {
        let word = hc.command(codec, nid, GET_CONNECTIONS << 8 | index as u32).unwrap_or(0);
        for slot in 0..per_word {
            if index + slot >= len {
                break;
            }
            let entry = (word >> (slot * bits)) & ((1 << bits) - 1);
            let is_range = entry & (1 << (bits - 1)) != 0;
            let node = (entry & ((1 << (bits - 1)) - 1)) as u8;
            match (is_range, out.last().copied()) {
                (true, Some(prev)) => out.extend(prev + 1..=node),
                _ => out.push(node),
            }
        }
        index += per_word;
    }
    out
}

impl Codec {
    pub fn probe(hc: &mut Controller, address: u8) -> Option<Codec> {
        let root = param(hc, address, 0, PARAM_NODES);
        let (first, count) = ((root >> 16) & 0xFF, root & 0xFF);
        let afg = (first..first + count).find(|&nid| param(hc, address, nid as u8, PARAM_GROUP_TYPE) & 0xFF == GROUP_AUDIO)? as u8;
        hc.command(address, afg, SET_POWER << 8);
        let nodes = param(hc, address, afg, PARAM_NODES);
        let (first, count) = ((nodes >> 16) & 0xFF, nodes & 0xFF);
        let mut widgets = Vec::new();
        for nid in first..first + count {
            let nid = nid as u8;
            let caps = param(hc, address, nid, PARAM_WIDGET_CAPS);
            let kind = kind_of(caps);
            let connections = if caps & (1 << 8) != 0 { connection_list(hc, address, nid) } else { Vec::new() };
            let (jack, pin_caps) = if kind == Kind::Pin {
                let config = hc.command(address, nid, GET_CONFIG_DEFAULT << 8).unwrap_or(0);
                let pin_caps = param(hc, address, nid, PARAM_PIN_CAPS);
                (jack_of(config).filter(|_| pin_caps & (1 << 4) != 0), pin_caps)
            } else {
                (None, 0)
            };
            widgets.push(Widget { nid, kind, caps, connections, jack, pin_caps });
        }
        let mut codec = Codec { address, afg, widgets, outputs: Vec::new() };
        codec.find_outputs();
        Some(codec)
    }

    fn widget(&self, nid: u8) -> Option<&Widget> {
        self.widgets.iter().find(|w| w.nid == nid)
    }

    fn path_to_dac(&self, from: u8) -> Option<Vec<u8>> {
        let mut queue = vec![vec![from]];
        while let Some(path) = (!queue.is_empty()).then(|| queue.remove(0)) {
            let last = *path.last()?;
            let w = self.widget(last)?;
            if w.kind == Kind::Output {
                return Some(path);
            }
            if path.len() >= MAX_DEPTH {
                continue;
            }
            for &next in &w.connections {
                let usable = self.widget(next).is_some_and(|n| matches!(n.kind, Kind::Output | Kind::Mixer | Kind::Selector));
                if usable && !path.contains(&next) {
                    let mut longer = path.clone();
                    longer.push(next);
                    queue.push(longer);
                }
            }
        }
        None
    }

    fn find_outputs(&mut self) {
        let mut outputs: Vec<Output> = self
            .widgets
            .iter()
            .filter_map(|w| Some((w.nid, w.jack?, w.pin_caps)))
            .filter_map(|(pin, jack, caps)| Some(Output { jack, pin, path: self.path_to_dac(pin)?, detects_presence: caps & (1 << 2) != 0 }))
            .collect();
        outputs.sort_by_key(|o| match o.jack {
            Jack::Speaker => 0,
            Jack::Headphone => 1,
            Jack::LineOut => 2,
        });
        self.outputs = outputs;
    }

    fn unmute(&self, hc: &mut Controller, nid: u8, next: Option<u8>) {
        let Some(w) = self.widget(nid) else { return };
        if w.has_power() {
            hc.command(self.address, nid, SET_POWER << 8);
        }
        if w.has_out_amp() {
            let caps = param(hc, self.address, nid, PARAM_OUT_AMP);
            let zero_db = caps & 0x7F;
            hc.command(self.address, nid, SET_AMP << 16 | 0xB000 | zero_db);
        }
        let Some(next) = next else { return };
        let Some(index) = w.connections.iter().position(|&c| c == next) else { return };
        if w.connections.len() > 1 && w.kind != Kind::Mixer {
            hc.command(self.address, nid, SET_SELECT << 8 | index as u32);
        }
        if w.has_in_amp() {
            hc.command(self.address, nid, SET_AMP << 16 | 0x7000 | (index as u32) << 8);
        }
    }

    /// Routes every output pin to its DAC and points the DACs at `stream`.
    pub fn enable(&self, hc: &mut Controller, stream: u8) {
        for out in &self.outputs {
            for (i, &nid) in out.path.iter().enumerate() {
                self.unmute(hc, nid, out.path.get(i + 1).copied());
            }
            self.set_pin(hc, out, true);
            let dac = *out.path.last().unwrap_or(&out.pin);
            hc.command(self.address, dac, SET_STREAM << 8 | (stream as u32) << 4);
            hc.command(self.address, dac, SET_FORMAT << 16 | FORMAT_48K_S16_STEREO as u32);
        }
    }

    pub fn set_pin(&self, hc: &mut Controller, out: &Output, on: bool) {
        let mut control = if on { PIN_OUT } else { 0 };
        if on && out.jack == Jack::Headphone {
            control |= PIN_HEADPHONE;
        }
        hc.command(self.address, out.pin, SET_PIN_CONTROL << 8 | control);
        let eapd = self.widget(out.pin).is_some_and(|w| w.pin_caps & (1 << 16) != 0);
        if eapd {
            hc.command(self.address, out.pin, SET_EAPD << 8 | if on { EAPD_ON } else { 0 });
        }
    }

    pub fn plugged(&self, hc: &mut Controller, out: &Output) -> bool {
        out.detects_presence && hc.command(self.address, out.pin, GET_PIN_SENSE << 8).is_some_and(|s| s & (1 << 31) != 0)
    }

    pub fn describe(&self) -> String {
        let mut s = format!("kodek {} (AFG {:#x})\n", self.address, self.afg);
        for out in &self.outputs {
            let path: Vec<String> = out.path.iter().map(|n| format!("{n:#x}")).collect();
            s.push_str(&format!("  {}: pin {:#x}, ścieżka {}\n", out.jack.name(), out.pin, path.join(" → ")));
        }
        s
    }
}
