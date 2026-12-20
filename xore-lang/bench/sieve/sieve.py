SIZE = 2_000_000

total = 0
for _ in range(50):
    composite = [False] * SIZE
    count = 0
    i = 2
    while i < SIZE:
        if not composite[i]:
            count += 1
            j = i * i
            while j < SIZE:
                composite[j] = True
                j += i
        i += 1
    total += count
print(total)
