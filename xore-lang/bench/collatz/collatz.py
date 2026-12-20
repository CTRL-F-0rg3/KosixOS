LIMIT = 3_000_000

best_start = 0
best_length = 0
for start in range(1, LIMIT):
    n = start
    length = 1
    while n != 1:
        n = n // 2 if n % 2 == 0 else 3 * n + 1
        length += 1
    if length > best_length:
        best_length = length
        best_start = start
print(best_start)
print(best_length)
