WIDTH = 1200
HEIGHT = 800
MAX_ITERATIONS = 500

inside = 0
iterations = 0
for py in range(HEIGHT):
    for px in range(WIDTH):
        cx = px / WIDTH * 3.5 - 2.5
        cy = py / HEIGHT * 2.0 - 1.0
        x = y = 0.0
        n = 0
        while n < MAX_ITERATIONS and x * x + y * y <= 4.0:
            x, y = x * x - y * y + cx, 2.0 * x * y + cy
            n += 1
        iterations += n
        if n == MAX_ITERATIONS:
            inside += 1
print(inside)
print(iterations)
