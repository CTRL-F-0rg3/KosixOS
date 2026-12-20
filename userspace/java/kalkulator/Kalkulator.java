import java.util.List;

/** Kalkulator: a KosixOS window app written in Java. */
public final class Kalkulator {
    private static final int BACKGROUND = Ui.rgb(0x12141C);
    private static final int TEXT = Ui.rgb(0xF4F4F8);
    private static final int DIM = Ui.rgb(0x8A90A6);
    private static final int ACCENT = Ui.rgb(0xA78BFA);
    private static final int DANGER = Ui.rgb(0xF87171);
    private static final int DIGIT = Ui.rgb(0x252936);
    private static final int FUNCTION = Ui.rgb(0x1D2030);
    private static final int EQUALS = Ui.rgb(0x8B5CF6);

    private static final int PADDING = 12;
    private static final int GAP = 8;
    private static final int ROWS = 5;
    private static final int COLUMNS = 4;

    private enum Kind { DIGIT, FUNCTION, OPERATOR, EQUALS }

    private record Key(String label, Kind kind) {}

    private static final Key[] KEYS = {
        new Key("C", Kind.FUNCTION), new Key("back", Kind.FUNCTION), new Key("%", Kind.FUNCTION), new Key("/", Kind.OPERATOR),
        new Key("7", Kind.DIGIT), new Key("8", Kind.DIGIT), new Key("9", Kind.DIGIT), new Key("*", Kind.OPERATOR),
        new Key("4", Kind.DIGIT), new Key("5", Kind.DIGIT), new Key("6", Kind.DIGIT), new Key("-", Kind.OPERATOR),
        new Key("1", Kind.DIGIT), new Key("2", Kind.DIGIT), new Key("3", Kind.DIGIT), new Key("+", Kind.OPERATOR),
        new Key("+/-", Kind.DIGIT), new Key("0", Kind.DIGIT), new Key(",", Kind.DIGIT), new Key("=", Kind.EQUALS),
    };

    private final Ui ui;
    private final Calculator calc = new Calculator();
    private int hovered = -1;
    private int pressed = -1;

    private Kalkulator(Ui ui) {
        this.ui = ui;
    }

    public static void main(String[] args) throws Throwable {
        try (Ui ui = new Ui(340, 500, "Kalkulator")) {
            new Kalkulator(ui).run();
        }
    }

    private void run() throws Throwable {
        draw();
        while (true) {
            Ui.Event ev = ui.next(1000);
            if (ev == null) {
                continue;
            }
            if (ev.type() == Ui.EVENT_CLOSE) {
                return;
            }
            if (handle(ev)) {
                draw();
            }
        }
    }

    private boolean handle(Ui.Event ev) {
        switch (ev.type()) {
            case Ui.EVENT_RESIZE:
                return true;
            case Ui.EVENT_POINTER_MOVE: {
                int over = keyAt(ev.x(), ev.y());
                boolean changed = over != hovered;
                hovered = over;
                return changed;
            }
            case Ui.EVENT_POINTER_DOWN:
                pressed = keyAt(ev.x(), ev.y());
                return pressed >= 0;
            case Ui.EVENT_POINTER_UP: {
                int was = pressed;
                pressed = -1;
                if (was >= 0 && was == keyAt(ev.x(), ev.y())) {
                    press(KEYS[was].label());
                }
                return was >= 0;
            }
            case Ui.EVENT_KEY:
                return ev.pressed() && typed(ev.key(), ev.text());
            default:
                return false;
        }
    }

    private boolean typed(int key, int text) {
        switch (key) {
            case Ui.KEY_ENTER, Ui.KEY_PAD_ENTER -> press("=");
            case Ui.KEY_BACKSPACE -> press("back");
            case Ui.KEY_ESCAPE, Ui.KEY_DELETE -> press("C");
            default -> {
                if (text == 0) {
                    return false;
                }
                char c = (char) text;
                switch (c) {
                    case '.', ',' -> press(",");
                    case 'x', 'X', ':' -> press(c == ':' ? "/" : "*");
                    case '=' -> press("=");
                    default -> {
                        if (!Character.isDigit(c) && "+-*/%".indexOf(c) < 0) {
                            return false;
                        }
                        press(String.valueOf(c));
                    }
                }
            }
        }
        return true;
    }

    private void press(String label) {
        switch (label) {
            case "C" -> calc.clear();
            case "back" -> calc.backspace();
            case "%" -> calc.percent();
            case "+/-" -> calc.negate();
            case "," -> calc.decimalPoint();
            case "=" -> calc.equals();
            case "+", "-", "*", "/" -> calc.operator(label.charAt(0));
            default -> calc.digit(label.charAt(0));
        }
    }

    // ------------------------------------------------------------ layout

    private int displayHeight() {
        return Math.max(180, ui.height() * 36 / 100);
    }

    private int[] keyBounds(int index) {
        int top = displayHeight();
        int cellW = (ui.width() - 2 * PADDING - (COLUMNS - 1) * GAP) / COLUMNS;
        int cellH = (ui.height() - top - PADDING - (ROWS - 1) * GAP) / ROWS;
        int col = index % COLUMNS;
        int row = index / COLUMNS;
        return new int[] {PADDING + col * (cellW + GAP), top + row * (cellH + GAP), cellW, cellH};
    }

    private int keyAt(int x, int y) {
        for (int i = 0; i < KEYS.length; i++) {
            int[] b = keyBounds(i);
            if (x >= b[0] && x < b[0] + b[2] && y >= b[1] && y < b[1] + b[3]) {
                return i;
            }
        }
        return -1;
    }

    // ----------------------------------------------------------- drawing

    private void draw() throws Throwable {
        ui.fillRect(0, 0, ui.width(), ui.height(), BACKGROUND);
        drawDisplay();
        for (int i = 0; i < KEYS.length; i++) {
            drawKey(i);
        }
        ui.present();
    }

    private void drawDisplay() throws Throwable {
        int right = ui.width() - PADDING - 6;
        int bottom = displayHeight() - GAP - 6;

        String main = calc.display();
        int color = calc.hasError() ? DANGER : TEXT;
        int scale = fitScale(main, right - PADDING, 4);
        int mainY = bottom - Ui.FONT_HEIGHT * scale;
        ui.text(right - ui.textWidth(main, scale), mainY, main, color, scale);

        String preview = calc.preview();
        if (preview != null) {
            String hint = "= " + preview;
            int hintScale = fitScale(hint, right - PADDING, 2);
            ui.text(right - ui.textWidth(hint, hintScale), mainY - Ui.FONT_HEIGHT * hintScale - 6, hint, DIM, hintScale);
        }
        drawExpression(calc.expression(), right, PADDING + 4);
    }

    /** "12 + 3 x" right-aligned, with operators drawn as symbols; leading tokens are dropped when it does not fit. */
    private void drawExpression(List<String> tokens, int right, int top) throws Throwable {
        int scale = 2;
        int symbol = Ui.FONT_HEIGHT * scale * 5 / 8;
        int space = 10;
        int width = 0;
        int first = tokens.size();
        for (int i = tokens.size() - 1; i >= 0; i--) {
            int w = isOperator(tokens.get(i)) ? symbol : ui.textWidth(Calculator.format(tokens.get(i)), scale);
            if (width + w + space > right - PADDING) {
                break;
            }
            width += w + space;
            first = i;
        }
        int x = right - width + space;
        for (int i = first; i < tokens.size(); i++) {
            String t = tokens.get(i);
            if (isOperator(t)) {
                drawSymbol(t, x + symbol / 2, top + Ui.FONT_HEIGHT * scale / 2, symbol, ACCENT);
                x += symbol + space;
            } else {
                String text = Calculator.format(t);
                ui.text(x, top, text, DIM, scale);
                x += ui.textWidth(text, scale) + space;
            }
        }
    }

    private void drawKey(int index) throws Throwable {
        Key key = KEYS[index];
        int[] b = keyBounds(index);
        int fill = switch (key.kind()) {
            case DIGIT -> DIGIT;
            case FUNCTION, OPERATOR -> FUNCTION;
            case EQUALS -> EQUALS;
        };
        if (index == pressed) {
            fill = shade(fill, -18);
        } else if (index == hovered) {
            fill = shade(fill, 14);
        }
        ui.fillRoundRect(b[0], b[1], b[2], b[3], 12, fill);

        int cx = b[0] + b[2] / 2;
        int cy = b[1] + b[3] / 2;
        int size = Math.min(b[2], b[3]) * 2 / 5;
        int color = switch (key.kind()) {
            case OPERATOR -> ACCENT;
            case FUNCTION -> key.label().equals("C") ? DANGER : ACCENT;
            default -> TEXT;
        };
        String label = key.label();
        if (isOperator(label) || label.equals("back")) {
            drawSymbol(label, cx, cy, size, color);
            return;
        }
        int scale = label.length() > 1 ? 2 : Math.max(2, Math.min(3, size / 10));
        ui.text(cx - ui.textWidth(label, scale) / 2, cy - Ui.FONT_HEIGHT * scale / 2, label, color, scale);
    }

    /** The font has no maths signs, so they are drawn: +, -, x, divide and backspace. */
    private void drawSymbol(String symbol, int cx, int cy, int size, int color) throws Throwable {
        int half = size / 2;
        int t = Math.max(2, size / 8);
        switch (symbol) {
            case "+" -> {
                ui.fillRect(cx - half, cy - t / 2, size, t, color);
                ui.fillRect(cx - t / 2, cy - half, t, size, color);
            }
            case "-" -> ui.fillRect(cx - half, cy - t / 2, size, t, color);
            case "*" -> {
                int d = half * 3 / 4;
                ui.thickLine(cx - d, cy - d, cx + d, cy + d, t + 1, color);
                ui.thickLine(cx - d, cy + d, cx + d, cy - d, t + 1, color);
            }
            case "/" -> {
                ui.fillRect(cx - half, cy - t / 2, size, t, color);
                ui.fillCircle(cx, cy - half + t / 2, t - t / 3, color);
                ui.fillCircle(cx, cy + half - t / 2, t - t / 3, color);
            }
            default -> {
                int h = size * 2 / 3;
                int left = cx - half - h / 4;
                int body = cx - half + h / 4;
                int r = cx + half;
                ui.thickLine(left, cy, body, cy - h / 2, t, color);
                ui.thickLine(left, cy, body, cy + h / 2, t, color);
                ui.fillRect(body, cy - h / 2 - t / 2, r - body, t, color);
                ui.fillRect(body, cy + h / 2 - t / 2, r - body, t, color);
                ui.fillRect(r - t / 2, cy - h / 2 - t / 2, t, h + t, color);
                int x0 = body + (r - body) / 2;
                int k = h / 5;
                ui.thickLine(x0 - k, cy - k, x0 + k, cy + k, t, color);
                ui.thickLine(x0 - k, cy + k, x0 + k, cy - k, t, color);
            }
        }
    }

    private int fitScale(String text, int width, int max) throws Throwable {
        int scale = max;
        while (scale > 1 && ui.textWidth(text, scale) > width) {
            scale--;
        }
        return scale;
    }

    private static boolean isOperator(String token) {
        return token.length() == 1 && "+-*/".contains(token);
    }

    private static int shade(int color, int amount) {
        int r = clamp(((color >> 16) & 0xFF) + amount);
        int g = clamp(((color >> 8) & 0xFF) + amount);
        int b = clamp((color & 0xFF) + amount);
        return 0xFF000000 | r << 16 | g << 8 | b;
    }

    private static int clamp(int v) {
        return Math.max(0, Math.min(255, v));
    }
}
