const WIDTH: i32 = 1200;
const HEIGHT: i32 = 800;
const MAX_ITERATIONS: i32 = 500;

fn main() {
    let mut inside: u64 = 0;
    let mut iterations: u64 = 0;
    for py in 0..HEIGHT {
        for px in 0..WIDTH {
            let cx = px as f64 / WIDTH as f64 * 3.5 - 2.5;
            let cy = py as f64 / HEIGHT as f64 * 2.0 - 1.0;
            let (mut x, mut y) = (0.0f64, 0.0f64);
            let mut n = 0;
            while n < MAX_ITERATIONS && x * x + y * y <= 4.0 {
                let next_x = x * x - y * y + cx;
                y = 2.0 * x * y + cy;
                x = next_x;
                n += 1;
            }
            iterations += n as u64;
            if n == MAX_ITERATIONS {
                inside += 1;
            }
        }
    }
    println!("{inside}\n{iterations}");
}
