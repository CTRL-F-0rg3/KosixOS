import java.io.IOException;
import java.io.InputStream;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;

public final class Snake {
    private static final int MAX_WIDTH = 40;
    private static final int MAX_HEIGHT = 22;
    private static final long FIRST_TICK_MS = 140;
    private static final long FASTEST_TICK_MS = 60;

    private static final String RESET = "\033[0m";
    private static final String WALL = "\033[38;5;60m";
    private static final String BODY = "\033[38;5;71m";
    private static final String HEAD = "\033[1;38;5;120m";
    private static final String FOOD = "\033[38;5;203m";
    private static final String TEXT = "\033[38;5;250m";

    enum Key { UP, DOWN, LEFT, RIGHT, PAUSE, AGAIN, QUIT }

    private final BlockingQueue<Key> keys = new LinkedBlockingQueue<>();
    private int best;

    public static void main(String[] args) throws Throwable {
        try (Terminal terminal = new Terminal()) {
            new Snake().play(terminal);
        }
    }

    private void play(Terminal terminal) throws Throwable {
        Thread reader = new Thread(this::readKeys, "keyboard");
        reader.setDaemon(true);
        reader.start();
        int[] size = terminal.size();
        int width = Math.max(10, Math.min(MAX_WIDTH, (size[0] - 2) / 2));
        int height = Math.max(8, Math.min(MAX_HEIGHT, size[1] - 4));
        while (round(terminal, new Game(width, height))) {
            terminal.draw("\033[2J");
        }
    }

    /** Plays one game; returns whether the player wants another one. */
    private boolean round(Terminal terminal, Game game) throws InterruptedException {
        boolean started = false;
        boolean paused = false;
        while (true) {
            terminal.draw(render(game, paused, started));
            long tick = Math.max(FASTEST_TICK_MS, FIRST_TICK_MS - game.score() * 3L);
            long until = System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(tick);
            Key key;
            while ((key = keys.poll(Math.max(0, until - System.nanoTime()), TimeUnit.NANOSECONDS)) != null) {
                switch (key) {
                    case QUIT -> { return false; }
                    case AGAIN -> { if (game.over()) return true; }
                    case PAUSE -> paused = !paused;
                    default -> {
                        game.turn(Direction.valueOf(key.name()));
                        started = true;
                    }
                }
                terminal.draw(render(game, paused, started));
            }
            if (started && !paused) {
                game.step();
                best = Math.max(best, game.score());
            }
        }
    }

    private String render(Game game, boolean paused, boolean started) {
        char[][] cells = new char[game.height][game.width];
        for (Point p : game.body()) {
            cells[p.y()][p.x()] = 'b';
        }
        cells[game.head().y()][game.head().x()] = 'h';
        if (game.food() != null) {
            cells[game.food().y()][game.food().x()] = 'f';
        }

        StringBuilder frame = new StringBuilder("\033[H");
        frame.append(TEXT).append(" SNAKE   wynik ").append(game.score()).append("   rekord ").append(best).append("\033[K\r\n");
        frame.append(WALL).append('╔').append("══".repeat(game.width)).append("╗\r\n");
        for (char[] row : cells) {
            frame.append(WALL).append('║');
            for (char c : row) {
                frame.append(switch (c) {
                    case 'h' -> HEAD + "██";
                    case 'b' -> BODY + "▓▓";
                    case 'f' -> FOOD + "██";
                    default -> "  ";
                });
            }
            frame.append(WALL).append("║\r\n");
        }
        frame.append('╚').append("══".repeat(game.width)).append("╝\r\n").append(TEXT);
        if (game.over()) {
            frame.append(" Koniec gry! Enter: jeszcze raz   q: wyjście");
        } else if (!started) {
            frame.append(" strzałka lub WASD rozpoczyna grę   q: wyjście");
        } else if (paused) {
            frame.append(" Pauza. p: wznów   q: wyjście");
        } else {
            frame.append(" strzałki/WASD: ruch   p: pauza   q: wyjście");
        }
        return frame.append("\033[K").append(RESET).toString();
    }

    private void readKeys() {
        InputStream in = System.in;
        try {
            int c;
            while ((c = in.read()) >= 0) {
                Key key = c == 27 ? arrow(in) : letter(c);
                if (key != null) {
                    keys.add(key);
                }
            }
        } catch (IOException e) {
            keys.add(Key.QUIT);
        }
        keys.add(Key.QUIT);
    }

    private static Key arrow(InputStream in) throws IOException {
        if (in.read() != '[') {
            return null;
        }
        return switch (in.read()) {
            case 'A' -> Key.UP;
            case 'B' -> Key.DOWN;
            case 'C' -> Key.RIGHT;
            case 'D' -> Key.LEFT;
            default -> null;
        };
    }

    private static Key letter(int c) {
        return switch (Character.toLowerCase((char) c)) {
            case 'w' -> Key.UP;
            case 's' -> Key.DOWN;
            case 'a' -> Key.LEFT;
            case 'd' -> Key.RIGHT;
            case 'p' -> Key.PAUSE;
            case 'q' -> Key.QUIT;
            case '\r', '\n', ' ' -> Key.AGAIN;
            default -> null;
        };
    }
}
