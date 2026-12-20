#include <stdint.h>
#include <stdio.h>

#define WIDTH 1200
#define HEIGHT 800
#define MAX_ITERATIONS 500

int main(void) {
    uint64_t inside = 0, iterations = 0;
    for (int py = 0; py < HEIGHT; py++) {
        for (int px = 0; px < WIDTH; px++) {
            double cx = (double)px / (double)WIDTH * 3.5 - 2.5;
            double cy = (double)py / (double)HEIGHT * 2.0 - 1.0;
            double x = 0.0, y = 0.0;
            int n = 0;
            while (n < MAX_ITERATIONS && x * x + y * y <= 4.0) {
                double next_x = x * x - y * y + cx;
                y = 2.0 * x * y + cy;
                x = next_x;
                n++;
            }
            iterations += (uint64_t)n;
            if (n == MAX_ITERATIONS) inside++;
        }
    }
    printf("%llu\n%llu\n", (unsigned long long)inside, (unsigned long long)iterations);
    return 0;
}
