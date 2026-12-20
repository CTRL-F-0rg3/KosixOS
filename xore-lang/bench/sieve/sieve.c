#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#define SIZE 2000000

int main(void) {
    static bool composite[SIZE];
    uint64_t total = 0;
    for (int round = 0; round < 50; round++) {
        memset(composite, 0, sizeof composite);
        uint64_t count = 0;
        for (size_t i = 2; i < SIZE; i++) {
            if (!composite[i]) {
                count++;
                for (size_t j = i * i; j < SIZE; j += i) composite[j] = true;
            }
        }
        total += count;
    }
    printf("%llu\n", (unsigned long long)total);
    return 0;
}
