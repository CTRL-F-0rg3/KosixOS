const std = @import("std");

const size: usize = 2_000_000;

pub fn main() void {
    var total: u64 = 0;
    var round: usize = 0;
    while (round < 50) : (round += 1) {
        var composite: [size]bool = @splat(false);
        var count: u64 = 0;
        var i: usize = 2;
        while (i < size) : (i += 1) {
            if (!composite[i]) {
                count += 1;
                var j: usize = i * i;
                while (j < size) : (j += i) composite[j] = true;
            }
        }
        total += count;
    }
    std.debug.print("{d}\n", .{total});
}
