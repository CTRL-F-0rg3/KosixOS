const std = @import("std");

const n: usize = 200;

pub fn main() void {
    var a: [n][n]f64 = undefined;
    var b: [n][n]f64 = undefined;
    var c: [n][n]f64 = @splat(@splat(0.0));
    for (0..n) |i| {
        for (0..n) |j| {
            a[i][j] = @as(f64, @floatFromInt((i * j) % 7)) + 0.5;
            b[i][j] = @as(f64, @floatFromInt((i + 2 * j) % 5)) - 1.25;
        }
    }
    for (0..100) |_| {
        for (0..n) |i| {
            for (0..n) |k| {
                const aik = a[i][k];
                for (0..n) |j| c[i][j] += aik * b[k][j];
            }
        }
    }
    var checksum: f64 = 0.0;
    for (c) |row| {
        for (row) |value| checksum += value;
    }
    std.debug.print("{d:.1}\n", .{checksum});
}
