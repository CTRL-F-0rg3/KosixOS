extern fn pmm_alloc_pages_zeroed(count: u64) u64;
extern fn phys_to_virt(phys: u64) usize;
extern fn vmm_map_mmio(phys: u64, size: u64) usize;
extern fn pci_read32(bus: u8, slot: u8, func: u8, off: u8) u32;
extern fn pci_write32(bus: u8, slot: u8, func: u8, off: u8, val: u32) void;
extern fn kprintf(fmt: [*:0]const u8, ...) void;

const max_disks = 8;
const sata_sig: u32 = 0x00000101;

const hba_cap = 0x00;
const hba_ghc = 0x04;
const hba_pi = 0x0C;
const hba_cap2 = 0x24;
const hba_bohc = 0x28;

const px_clb = 0x00;
const px_clbu = 0x04;
const px_fb = 0x08;
const px_fbu = 0x0C;
const px_is = 0x10;
const px_ie = 0x14;
const px_cmd = 0x18;
const px_tfd = 0x20;
const px_sig = 0x24;
const px_ssts = 0x28;
const px_serr = 0x30;
const px_ci = 0x38;

const cmd_st: u32 = 1 << 0;
const cmd_fre: u32 = 1 << 4;
const cmd_fr: u32 = 1 << 14;
const cmd_cr: u32 = 1 << 15;

const ata_identify: u8 = 0xEC;
const ata_read_dma_ext: u8 = 0x25;
const ata_write_dma_ext: u8 = 0x35;
const ata_flush_ext: u8 = 0xEA;

const Disk = struct {
    port: usize,
    mem_phys: u64,
    table_phys: u64,
    sectors: u64,
    model: [41]u8,
};

var abar: usize = 0;
var disks: [max_disks]Disk = undefined;
var disk_count: u32 = 0;

fn rd(base: usize, off: usize) u32 {
    const p: *volatile u32 = @ptrFromInt(base + off);
    return p.*;
}

fn wr(base: usize, off: usize, val: u32) void {
    const p: *volatile u32 = @ptrFromInt(base + off);
    p.* = val;
}

fn mem32(phys: u64, off: usize) *volatile u32 {
    return @ptrFromInt(phys_to_virt(phys) + off);
}

fn spin(iterations: usize) void {
    var i: usize = 0;
    while (i < iterations) : (i += 1) {
        asm volatile ("pause");
    }
}

fn portBase(port: usize) usize {
    return abar + 0x100 + port * 0x80;
}

fn stopPort(base: usize) void {
    wr(base, px_cmd, rd(base, px_cmd) & ~(cmd_st | cmd_fre));
    var tries: usize = 0;
    while (tries < 1_000_000 and (rd(base, px_cmd) & (cmd_cr | cmd_fr)) != 0) : (tries += 1) {
        asm volatile ("pause");
    }
}

fn startPort(base: usize) void {
    var tries: usize = 0;
    while (tries < 1_000_000 and (rd(base, px_cmd) & cmd_cr) != 0) : (tries += 1) {
        asm volatile ("pause");
    }
    wr(base, px_cmd, rd(base, px_cmd) | cmd_fre);
    wr(base, px_cmd, rd(base, px_cmd) | cmd_st);
}

fn issue(disk: *const Disk, command: u8, lba: u64, count: u16, buf_phys: u64, bytes: u32, write: bool) bool {
    const base = portBase(disk.port);
    var tries: usize = 0;
    while (tries < 1_000_000 and (rd(base, px_tfd) & 0x88) != 0) : (tries += 1) {
        asm volatile ("pause");
    }

    const prdtl: u32 = if (bytes == 0) 0 else 1;
    const dir: u32 = if (write) (1 << 6) else 0;
    mem32(disk.mem_phys, 0).* = 5 | dir | (prdtl << 16);
    mem32(disk.mem_phys, 4).* = 0;
    mem32(disk.mem_phys, 8).* = @truncate(disk.table_phys);
    mem32(disk.mem_phys, 12).* = @truncate(disk.table_phys >> 32);

    const fis0: u32 = 0x27 | (0x80 << 8) | (@as(u32, command) << 16);
    const lba_lo: u32 = @truncate(lba & 0xFFFFFF);
    const lba_hi: u32 = @truncate((lba >> 24) & 0xFFFFFF);
    mem32(disk.table_phys, 0x00).* = fis0;
    mem32(disk.table_phys, 0x04).* = lba_lo | (1 << 30);
    mem32(disk.table_phys, 0x08).* = lba_hi;
    mem32(disk.table_phys, 0x0C).* = count;
    mem32(disk.table_phys, 0x10).* = 0;

    mem32(disk.table_phys, 0x80).* = @truncate(buf_phys);
    mem32(disk.table_phys, 0x84).* = @truncate(buf_phys >> 32);
    mem32(disk.table_phys, 0x88).* = 0;
    mem32(disk.table_phys, 0x8C).* = if (bytes == 0) 0 else (bytes - 1) | (1 << 31);

    wr(base, px_is, 0xFFFFFFFF);
    wr(base, px_ci, 1);
    tries = 0;
    while (tries < 50_000_000) : (tries += 1) {
        if ((rd(base, px_ci) & 1) == 0) break;
        if ((rd(base, px_is) & (1 << 30)) != 0) return false;
        asm volatile ("pause");
    }
    if ((rd(base, px_ci) & 1) != 0) return false;
    return (rd(base, px_tfd) & 1) == 0;
}

fn identify(disk: *Disk) bool {
    const buf = pmm_alloc_pages_zeroed(1);
    if (buf == 0) return false;
    if (!issue(disk, ata_identify, 0, 0, buf, 512, false)) return false;
    const words: [*]const volatile u16 = @ptrFromInt(phys_to_virt(buf));
    const lba48: u64 = @as(u64, words[100]) | (@as(u64, words[101]) << 16) |
        (@as(u64, words[102]) << 32) | (@as(u64, words[103]) << 48);
    const lba28: u64 = @as(u64, words[60]) | (@as(u64, words[61]) << 16);
    disk.sectors = if (lba48 != 0) lba48 else lba28;
    var i: usize = 0;
    while (i < 20) : (i += 1) {
        const w = words[27 + i];
        disk.model[i * 2] = @truncate(w >> 8);
        disk.model[i * 2 + 1] = @truncate(w);
    }
    var end: usize = 40;
    while (end > 0 and (disk.model[end - 1] == ' ' or disk.model[end - 1] == 0)) end -= 1;
    disk.model[end] = 0;
    return true;
}

fn setupPort(port: usize) void {
    const base = portBase(port);
    const ssts = rd(base, px_ssts);
    if ((ssts & 0xF) != 3 or ((ssts >> 8) & 0xF) != 1) return;
    if (rd(base, px_sig) != sata_sig) return;
    if (disk_count >= max_disks) return;

    var disk = &disks[disk_count];
    disk.port = port;
    disk.mem_phys = pmm_alloc_pages_zeroed(1);
    disk.table_phys = pmm_alloc_pages_zeroed(1);
    if (disk.mem_phys == 0 or disk.table_phys == 0) return;

    stopPort(base);
    wr(base, px_clb, @truncate(disk.mem_phys));
    wr(base, px_clbu, @truncate(disk.mem_phys >> 32));
    wr(base, px_fb, @truncate(disk.mem_phys + 0x400));
    wr(base, px_fbu, @truncate((disk.mem_phys + 0x400) >> 32));
    wr(base, px_serr, 0xFFFFFFFF);
    wr(base, px_is, 0xFFFFFFFF);
    wr(base, px_ie, 0);
    startPort(base);

    if (!identify(disk)) {
        kprintf("[ahci] port %u: identify failed\n", @as(u32, @truncate(port)));
        return;
    }
    kprintf("[ahci] disk %u: port %u, %lu MiB, %s\n", disk_count, @as(u32, @truncate(port)), disk.sectors / 2048, &disk.model);
    disk_count += 1;
}

fn findController(bus: *u8, slot: *u8, func: *u8) bool {
    var b: u16 = 0;
    while (b < 256) : (b += 1) {
        var s: u8 = 0;
        while (s < 32) : (s += 1) {
            var f: u8 = 0;
            while (f < 8) : (f += 1) {
                const bb: u8 = @truncate(b);
                const id = pci_read32(bb, s, f, 0);
                if ((id & 0xFFFF) == 0xFFFF) {
                    if (f == 0) break;
                    continue;
                }
                const class = pci_read32(bb, s, f, 8);
                if ((class >> 8) == 0x010601) {
                    bus.* = bb;
                    slot.* = s;
                    func.* = f;
                    return true;
                }
            }
        }
    }
    return false;
}

export fn ahci_init() u32 {
    var bus: u8 = 0;
    var slot: u8 = 0;
    var func: u8 = 0;
    if (!findController(&bus, &slot, &func)) {
        kprintf("[ahci] no controller\n");
        return 0;
    }
    const cmd = pci_read32(bus, slot, func, 4);
    pci_write32(bus, slot, func, 4, (cmd | 0x6) & ~@as(u32, 1 << 10));
    const bar5 = pci_read32(bus, slot, func, 0x24) & 0xFFFFFFF0;
    abar = vmm_map_mmio(bar5, 0x2000);
    if (abar == 0) return 0;

    if ((rd(abar, hba_cap2) & 1) != 0) {
        wr(abar, hba_bohc, rd(abar, hba_bohc) | 2);
        var tries: usize = 0;
        while (tries < 1_000_000 and (rd(abar, hba_bohc) & 1) != 0) : (tries += 1) {
            asm volatile ("pause");
        }
    }
    wr(abar, hba_ghc, rd(abar, hba_ghc) | (1 << 31));
    spin(1000);

    const implemented = rd(abar, hba_pi);
    const nports = (rd(abar, hba_cap) & 0x1F) + 1;
    var port: usize = 0;
    while (port < 32 and port < nports) : (port += 1) {
        if ((implemented & (@as(u32, 1) << @as(u5, @truncate(port)))) != 0) setupPort(port);
    }
    return disk_count;
}

export fn ahci_disk_count() u32 {
    return disk_count;
}

export fn ahci_disk_info(idx: u32, sectors: *u64, model: [*]u8) i32 {
    if (idx >= disk_count) return -1;
    const disk = &disks[idx];
    sectors.* = disk.sectors;
    var i: usize = 0;
    while (i < 41) : (i += 1) model[i] = disk.model[i];
    return 0;
}

export fn ahci_read(idx: u32, lba: u64, count: u32, phys: u64) i32 {
    if (idx >= disk_count or count == 0 or count > 128) return -1;
    const disk = &disks[idx];
    if (lba + count > disk.sectors) return -1;
    return if (issue(disk, ata_read_dma_ext, lba, @truncate(count), phys, count * 512, false)) 0 else -1;
}

export fn ahci_write(idx: u32, lba: u64, count: u32, phys: u64) i32 {
    if (idx >= disk_count or count == 0 or count > 128) return -1;
    const disk = &disks[idx];
    if (lba + count > disk.sectors) return -1;
    return if (issue(disk, ata_write_dma_ext, lba, @truncate(count), phys, count * 512, true)) 0 else -1;
}

export fn ahci_flush(idx: u32) i32 {
    if (idx >= disk_count) return -1;
    return if (issue(&disks[idx], ata_flush_ext, 0, 0, 0, 0, false)) 0 else -1;
}
