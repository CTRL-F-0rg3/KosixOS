import java.util.ArrayDeque;
import java.util.Deque;
import java.util.HashSet;
import java.util.Random;
import java.util.Set;

record Point(int x, int y) {
    Point step(Direction d) {
        return new Point(x + d.dx, y + d.dy);
    }
}

enum Direction {
    UP(0, -1), DOWN(0, 1), LEFT(-1, 0), RIGHT(1, 0);

    final int dx;
    final int dy;

    Direction(int dx, int dy) {
        this.dx = dx;
        this.dy = dy;
    }

    boolean opposite(Direction other) {
        return dx == -other.dx && dy == -other.dy;
    }
}

/** The rules: the snake moves one cell per step, grows on food and dies on walls or itself. */
final class Game {
    final int width;
    final int height;
    private final Deque<Point> body = new ArrayDeque<>();
    private final Set<Point> occupied = new HashSet<>();
    private final Random random = new Random();
    private Direction heading = Direction.RIGHT;
    private Direction next = Direction.RIGHT;
    private Point food;
    private int score;
    private boolean over;

    Game(int width, int height) {
        this.width = width;
        this.height = height;
        Point start = new Point(width / 4, height / 2);
        for (int i = 0; i < 3; i++) {
            grow(new Point(start.x() + i, start.y()));
        }
        placeFood();
    }

    void turn(Direction d) {
        if (!d.opposite(heading)) {
            next = d;
        }
    }

    void step() {
        if (over) {
            return;
        }
        heading = next;
        Point head = body.peekLast().step(heading);
        boolean eats = head.equals(food);
        if (!eats) {
            occupied.remove(body.removeFirst());
        }
        if (outside(head) || occupied.contains(head)) {
            over = true;
            return;
        }
        grow(head);
        if (eats) {
            score++;
            placeFood();
        }
    }

    private void grow(Point p) {
        body.addLast(p);
        occupied.add(p);
    }

    private boolean outside(Point p) {
        return p.x() < 0 || p.y() < 0 || p.x() >= width || p.y() >= height;
    }

    private void placeFood() {
        if (occupied.size() == width * height) {
            over = true;
            return;
        }
        do {
            food = new Point(random.nextInt(width), random.nextInt(height));
        } while (occupied.contains(food));
    }

    Iterable<Point> body() {
        return body;
    }

    Point head() {
        return body.peekLast();
    }

    Point food() {
        return food;
    }

    int score() {
        return score;
    }

    boolean over() {
        return over;
    }
}
