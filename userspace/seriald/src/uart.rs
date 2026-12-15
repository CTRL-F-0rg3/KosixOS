use alloc::collections::VecDeque;

use rt::hw::{inb, outb};

const RBR: u16 = 0;
const THR: u16 = 0;
const IER: u16 = 1;
const DLL: u16 = 0;
const DLM: u16 = 1;
const IIR: u16 = 2;
const FCR: u16 = 2;
const LCR: u16 = 3;
const MCR: u16 = 4;
const LSR: u16 = 5;
const MSR: u16 = 6;
const SCR: u16 = 7;

const LSR_DATA: u8 = 1 << 0;
const LSR_THR_EMPTY: u8 = 1 << 5;
const LCR_DLAB: u8 = 0x80;
const LCR_8N1: u8 = 0x03;
const MCR_DTR_RTS_OUT2: u8 = 0x0B;
const MCR_LOOP: u8 = 0x10;
const IER_RX: u8 = 0x01;
const FIFO_ON: u8 = 0xC7;
const BASE_CLOCK: u32 = 115_200;
const RX_LIMIT: usize = 64 * 1024;
const SPIN: usize = 100_000;

pub struct Uart {
    pub name: &'static str,
    pub base: u16,
    pub irq: u8,
    pub baud: u32,
    pub fifo: bool,
    pub rx: VecDeque<u8>,
    pub overruns: u64,
}

impl Uart {
    pub fn probe(name: &'static str, base: u16, irq: u8) -> Option<Uart> {
        outb(base + SCR, 0x5A);
        if inb(base + SCR) != 0x5A {
            return None;
        }
        outb(base + IER, 0);
        outb(base + MCR, MCR_LOOP | 0x0F);
        outb(base + THR, 0xAE);
        let looped = (0..SPIN).any(|_| inb(base + LSR) & LSR_DATA != 0) && inb(base + RBR) == 0xAE;
        outb(base + MCR, MCR_DTR_RTS_OUT2);
        if !looped {
            return None;
        }
        outb(base + FCR, FIFO_ON);
        let fifo = inb(base + IIR) & 0xC0 == 0xC0;
        let mut u = Uart { name, base, irq, baud: 0, fifo, rx: VecDeque::new(), overruns: 0 };
        u.set_baud(BASE_CLOCK);
        u.drain();
        outb(base + IER, IER_RX);
        Some(u)
    }

    pub fn set_baud(&mut self, baud: u32) -> bool {
        if baud == 0 || baud > BASE_CLOCK || !BASE_CLOCK.is_multiple_of(baud) {
            return false;
        }
        let div = (BASE_CLOCK / baud) as u16;
        outb(self.base + LCR, LCR_DLAB);
        outb(self.base + DLL, div as u8);
        outb(self.base + DLM, (div >> 8) as u8);
        outb(self.base + LCR, LCR_8N1);
        self.baud = baud;
        true
    }

    pub fn drain(&mut self) -> bool {
        let mut got = false;
        while inb(self.base + LSR) & LSR_DATA != 0 {
            let b = inb(self.base + RBR);
            if self.rx.len() >= RX_LIMIT {
                self.rx.pop_front();
                self.overruns += 1;
            }
            self.rx.push_back(b);
            got = true;
        }
        inb(self.base + IIR);
        inb(self.base + MSR);
        got
    }

    pub fn write(&self, data: &[u8]) -> usize {
        for (i, &b) in data.iter().enumerate() {
            if !(0..SPIN).any(|_| inb(self.base + LSR) & LSR_THR_EMPTY != 0) {
                return i;
            }
            outb(self.base + THR, b);
        }
        data.len()
    }

    pub fn status(&self) -> alloc::string::String {
        alloc::format!(
            "{} port 0x{:03x} irq {} {} bod 8N1 fifo {} bufor {} B utracone {}\n",
            self.name,
            self.base,
            self.irq,
            self.baud,
            if self.fifo { "16550A" } else { "brak" },
            self.rx.len(),
            self.overruns
        )
    }
}
