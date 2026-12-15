//! HCI commands and events (Bluetooth Core, vol. 4 part E).

use alloc::string::String;
use alloc::vec::Vec;

pub const RESET: u16 = 0x0C03;
pub const SET_EVENT_MASK: u16 = 0x0C01;
pub const WRITE_LOCAL_NAME: u16 = 0x0C13;
pub const WRITE_INQUIRY_MODE: u16 = 0x0C45;
pub const READ_LOCAL_VERSION: u16 = 0x1001;
pub const READ_BD_ADDR: u16 = 0x1009;
pub const INQUIRY: u16 = 0x0401;
pub const INQUIRY_CANCEL: u16 = 0x0402;
pub const REMOTE_NAME_REQUEST: u16 = 0x0419;
pub const LE_SET_EVENT_MASK: u16 = 0x2001;
pub const LE_SET_SCAN_PARAMETERS: u16 = 0x200B;
pub const LE_SET_SCAN_ENABLE: u16 = 0x200C;

pub const EV_INQUIRY_COMPLETE: u8 = 0x01;
pub const EV_INQUIRY_RESULT: u8 = 0x02;
pub const EV_REMOTE_NAME: u8 = 0x07;
pub const EV_COMMAND_COMPLETE: u8 = 0x0E;
pub const EV_COMMAND_STATUS: u8 = 0x0F;
pub const EV_INQUIRY_RESULT_RSSI: u8 = 0x22;
pub const EV_EXTENDED_INQUIRY_RESULT: u8 = 0x2F;
pub const EV_LE_META: u8 = 0x3E;
pub const LE_ADVERTISING_REPORT: u8 = 0x02;

/// Classic events plus LE meta events (bit 61), as Linux enables them.
pub const EVENT_MASK: u64 = 0x3DBF_F807_FFFB_FFFF;
pub const LE_EVENT_MASK: u64 = 0x1F;
/// The general inquiry access code.
const GIAC: [u8; 3] = [0x33, 0x8B, 0x9E];
/// Inquiry length in units of 1.28 s.
pub const INQUIRY_UNITS: u8 = 8;

pub fn command(opcode: u16, params: &[u8]) -> Vec<u8> {
    let mut c = Vec::with_capacity(3 + params.len());
    c.extend_from_slice(&opcode.to_le_bytes());
    c.push(params.len() as u8);
    c.extend_from_slice(params);
    c
}

pub fn local_name(name: &str) -> Vec<u8> {
    let mut p = [0u8; 248];
    let n = name.len().min(247);
    p[..n].copy_from_slice(&name.as_bytes()[..n]);
    command(WRITE_LOCAL_NAME, &p)
}

pub fn inquiry() -> Vec<u8> {
    command(INQUIRY, &[GIAC[0], GIAC[1], GIAC[2], INQUIRY_UNITS, 0])
}

pub fn le_scan_parameters() -> Vec<u8> {
    // active scan, 10 ms interval and window, public address, accept all
    command(LE_SET_SCAN_PARAMETERS, &[1, 0x10, 0, 0x10, 0, 0, 0])
}

pub fn le_scan(on: bool) -> Vec<u8> {
    command(LE_SET_SCAN_ENABLE, &[on as u8, 1])
}

pub fn remote_name(addr: &[u8; 6], page_scan_mode: u8) -> Vec<u8> {
    let mut p = [0u8; 10];
    p[..6].copy_from_slice(addr);
    p[6] = page_scan_mode;
    command(REMOTE_NAME_REQUEST, &p)
}

pub fn addr_text(a: &[u8; 6]) -> String {
    // sent least significant byte first
    alloc::format!("{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}", a[5], a[4], a[3], a[2], a[1], a[0])
}

pub fn addr_at(b: &[u8], at: usize) -> Option<[u8; 6]> {
    b.get(at..at + 6)?.try_into().ok()
}

pub fn text(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

/// The device name in extended inquiry or advertising data.
pub fn name_in(data: &[u8]) -> Option<String> {
    let mut at = 0;
    let mut short = None;
    while at < data.len() {
        let len = data[at] as usize;
        if len == 0 || at + 1 + len > data.len() {
            break;
        }
        let (kind, value) = (data[at + 1], &data[at + 2..at + 1 + len]);
        match kind {
            0x09 => return Some(text(value)),
            0x08 => short = Some(text(value)),
            _ => {}
        }
        at += 1 + len;
    }
    short
}

/// A device heard during a scan.
pub struct Found {
    pub addr: [u8; 6],
    pub le: bool,
    pub rssi: Option<i8>,
    pub class: u32,
    pub page_scan_mode: u8,
    pub name: Option<String>,
}

fn class_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 3).map_or(0, |c| c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16)
}

/// Inquiry results of every kind; each response is one record, as
/// controllers send them (and Linux reads them).
pub fn inquiry_results(code: u8, p: &[u8]) -> Vec<Found> {
    let mut out = Vec::new();
    let count = p.first().copied().unwrap_or(0) as usize;
    let size = match code {
        EV_INQUIRY_RESULT | EV_INQUIRY_RESULT_RSSI => 14,
        _ => 254,
    };
    for i in 0..count {
        let at = 1 + i * size;
        let Some(addr) = addr_at(p, at) else { break };
        let psm = p.get(at + 6).copied().unwrap_or(1);
        let found = match code {
            EV_INQUIRY_RESULT => Found { addr, le: false, rssi: None, class: class_at(p, at + 9), page_scan_mode: psm, name: None },
            EV_INQUIRY_RESULT_RSSI => {
                Found { addr, le: false, rssi: p.get(at + 13).map(|&r| r as i8), class: class_at(p, at + 8), page_scan_mode: psm, name: None }
            }
            _ => Found {
                addr,
                le: false,
                rssi: p.get(at + 13).map(|&r| r as i8),
                class: class_at(p, at + 8),
                page_scan_mode: psm,
                name: p.get(at + 14..(at + 254).min(p.len())).and_then(name_in),
            },
        };
        out.push(found);
    }
    out
}

/// LE advertising reports (after the subevent byte).
pub fn advertising_reports(p: &[u8]) -> Vec<Found> {
    let mut out = Vec::new();
    let count = p.first().copied().unwrap_or(0) as usize;
    let mut at = 1;
    for _ in 0..count {
        let Some(addr) = addr_at(p, at + 2) else { break };
        let Some(&len) = p.get(at + 8) else { break };
        let data_end = at + 9 + len as usize;
        let Some(data) = p.get(at + 9..data_end) else { break };
        out.push(Found { addr, le: true, rssi: p.get(data_end).map(|&r| r as i8), class: 0, page_scan_mode: 0, name: name_in(data) });
        at = data_end + 1;
    }
    out
}

/// What kind of device a class of device names (major class).
pub fn class_name(class: u32) -> &'static str {
    match (class >> 8) & 0x1F {
        1 => "computer",
        2 => "phone",
        3 => "network",
        4 => "audio",
        5 => "input",
        6 => "imaging",
        7 => "wearable",
        8 => "toy",
        9 => "health",
        _ => "",
    }
}

pub fn manufacturer(id: u16) -> &'static str {
    match id {
        2 => "Intel",
        10 => "Qualcomm",
        13 => "Texas Instruments",
        15 => "Broadcom",
        29 => "Qualcomm",
        70 => "MediaTek",
        93 => "Realtek",
        _ => "?",
    }
}
