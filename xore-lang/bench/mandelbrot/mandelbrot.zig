const std = @import("std");

const width: i32 = 1200;
const height: i32 = 800;
const max_iterations: i32 = 500;

pub fn main() void {
    var inside: u64 = 0;
    var iterations: u64 = 0;
    var py: i32 = 0;
    while (py < height) : (py += 1) {
        var px: i32 = 0;
        while (px < width) : (px += 1) {
            const cx: f64 = @as(f64, @floatFromInt(px)) / @as(f64, @floatFromInt(width)) * 3.5 - 2.5;
            const cy: f64 = @as(f64, @floatFromInt(py)) / @as(f64, @floatFromInt(height)) * 2.0 - 1.0;
            var x: f64 = 0.0;
            var y: f64 = 0.0;
            var n: i32 = 0;
            while (n < max_iterations and x * x + y * y <= 4.0) : (n += 1) {
                const next_x = x * x - y * y + cx;
                y = 2.0 * x * y + cy;
                x = next_x;
            }
            iterations += @intCast(n);
            if (n == max_iterations) inside += 1;
        }
    }
    std.debug.print("{d}\n{d}\n", .{ inside, iterations });
}
