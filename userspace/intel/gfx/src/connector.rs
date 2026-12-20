//! Display connectors as the report lists them: name, whether a monitor is
//! there and what its EDID says.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use display::edid;

pub struct Connector {
    pub name: String,
    pub connected: bool,
    pub edid: Option<Vec<u8>>,
    /// how the EDID was read ("DDC (GMBUS)", "DP AUX")
    pub via: &'static str,
}

impl Connector {
    pub fn new(name: String) -> Connector {
        Connector { name, connected: false, edid: None, via: "" }
    }

    pub fn monitor_name(&self) -> Option<String> {
        self.edid.as_deref().and_then(|e| edid::parse(e).ok()).and_then(|e| e.name)
    }
}

pub fn describe(list: &[Connector]) -> String {
    let mut s = String::new();
    for c in list {
        s.push_str(&format!("{}: ", c.name));
        if !c.connected {
            s.push_str("odłączony\n");
            continue;
        }
        match c.edid.as_deref().map(edid::parse) {
            Some(Ok(e)) => {
                let name = e.name.clone().unwrap_or_else(|| format!("{} {:04x}", e.manufacturer, e.product));
                s.push_str(&format!("{name} przez {}", c.via));
                if let Some(m) = e.preferred() {
                    s.push_str(&format!(", natywnie {}x{} @ {}.{:03} Hz", m.width, m.height, m.refresh_mhz / 1000, m.refresh_mhz % 1000));
                }
                s.push('\n');
            }
            Some(Err(_)) => s.push_str("podłączony, EDID nieprawidłowy\n"),
            None => s.push_str("podłączony (brak EDID)\n"),
        }
    }
    s
}
