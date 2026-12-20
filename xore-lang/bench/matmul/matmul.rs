const N: usize = 200;

fn main() {
    let mut a = [[0.0f64; N]; N];
    let mut b = [[0.0f64; N]; N];
    let mut c = [[0.0f64; N]; N];
    for i in 0..N {
        for j in 0..N {
            a[i][j] = ((i * j) % 7) as f64 + 0.5;
            b[i][j] = ((i + 2 * j) % 5) as f64 - 1.25;
        }
    }
    for _ in 0..100 {
        for i in 0..N {
            for k in 0..N {
                let aik = a[i][k];
                for j in 0..N {
                    c[i][j] += aik * b[k][j];
                }
            }
        }
    }
    let mut checksum = 0.0;
    for row in &c {
        for value in row {
            checksum += value;
        }
    }
    println!("{checksum:.1}");
}
