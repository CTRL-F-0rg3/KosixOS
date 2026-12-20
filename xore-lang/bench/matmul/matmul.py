N = 200

a = [[float((i * j) % 7) + 0.5 for j in range(N)] for i in range(N)]
b = [[float((i + 2 * j) % 5) - 1.25 for j in range(N)] for i in range(N)]
c = [[0.0] * N for _ in range(N)]
for _ in range(100):
    for i in range(N):
        row = c[i]
        for k in range(N):
            aik = a[i][k]
            other = b[k]
            for j in range(N):
                row[j] += aik * other[j]
checksum = 0.0
for row in c:
    for value in row:
        checksum += value
print(f"{checksum:.1f}")
