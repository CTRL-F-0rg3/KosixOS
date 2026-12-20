const SIZE: usize = 2_000_000;

fn main() {
    let mut total: u64 = 0;
    for _ in 0..50 {
        let mut composite = [false; SIZE];
        let mut count: u64 = 0;
        let mut i = 2;
        while i < SIZE {
            if !composite[i] {
                count += 1;
                let mut j = i * i;
                while j < SIZE {
                    composite[j] = true;
                    j += i;
                }
            }
            i += 1;
        }
        total += count;
    }
    println!("{total}");
}
