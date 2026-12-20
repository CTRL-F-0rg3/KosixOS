#include <stdio.h>

#define N 200

static double a[N][N], b[N][N], c[N][N];

int main(void) {
    for (int i = 0; i < N; i++)
        for (int j = 0; j < N; j++) {
            a[i][j] = (double)((i * j) % 7) + 0.5;
            b[i][j] = (double)((i + 2 * j) % 5) - 1.25;
        }
    for (int round = 0; round < 100; round++)
        for (int i = 0; i < N; i++)
            for (int k = 0; k < N; k++) {
                double aik = a[i][k];
                for (int j = 0; j < N; j++) c[i][j] += aik * b[k][j];
            }
    double checksum = 0.0;
    for (int i = 0; i < N; i++)
        for (int j = 0; j < N; j++) checksum += c[i][j];
    printf("%.1f\n", checksum);
    return 0;
}
