const std = @import("std");

const limit: u64 = 3_000_000;

pub fn main() void {
    var best_start: u64 = 0;
    var best_length: u64 = 0;
    var start: u64 = 1;
    while (start < limit) : (start += 1) {
        var n = start;
        var length: u64 = 1;
        while (n != 1) : (length += 1) {
            n = if (n % 2 == 0) n / 2 else 3 * n + 1;
        }
        if (length > best_length) {
            best_length = length;
            best_start = start;
        }
    }
    std.debug.print("{d}\n{d}\n", .{ best_start, best_length });
}
