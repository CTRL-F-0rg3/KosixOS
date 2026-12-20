const LIMIT: u64 = 3_000_000;

fn main() {
    let (mut best_start, mut best_length) = (0u64, 0u64);
    for start in 1..LIMIT {
        let mut n = start;
        let mut length = 1u64;
        while n != 1 {
            n = if n % 2 == 0 { n / 2 } else { 3 * n + 1 };
            length += 1;
        }
        if length > best_length {
            best_length = length;
            best_start = start;
        }
    }
    println!("{best_start}\n{best_length}");
}
