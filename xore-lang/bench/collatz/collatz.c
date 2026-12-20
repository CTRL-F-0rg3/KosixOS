#include <stdint.h>
#include <stdio.h>

#define LIMIT 3000000

int main(void) {
    uint64_t best_start = 0, best_length = 0;
    for (uint64_t start = 1; start < LIMIT; start++) {
        uint64_t n = start, length = 1;
        while (n != 1) {
            n = (n % 2 == 0) ? n / 2 : 3 * n + 1;
            length++;
        }
        if (length > best_length) {
            best_length = length;
            best_start = start;
        }
    }
    printf("%llu\n%llu\n", (unsigned long long)best_start, (unsigned long long)best_length);
    return 0;
}
