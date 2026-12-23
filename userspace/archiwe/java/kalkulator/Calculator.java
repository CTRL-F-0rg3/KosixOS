import java.math.BigDecimal;
import java.math.MathContext;
import java.math.RoundingMode;
import java.util.ArrayList;
import java.util.List;

/** Calculator state: the expression typed so far, evaluated with the usual operator precedence. */
final class Calculator {
    static final char ADD = '+';
    static final char SUBTRACT = '-';
    static final char MULTIPLY = '*';
    static final char DIVIDE = '/';

    private static final MathContext PRECISION = MathContext.DECIMAL64;
    private static final int MAX_DIGITS = 16;
    private static final int PLAIN_LIMIT = 17;

    /** Numbers (as typed) alternating with operators; ends with an operator when not empty. */
    private final List<String> tokens = new ArrayList<>();
    private final StringBuilder entry = new StringBuilder();
    private boolean showingResult;
    private String error;

    void digit(char d) {
        startFresh();
        if (digitCount() >= MAX_DIGITS) {
            return;
        }
        if (entry.toString().equals("0")) {
            entry.setLength(0);
        } else if (entry.toString().equals("-0")) {
            entry.setLength(1);
        }
        entry.append(d);
    }

    void decimalPoint() {
        startFresh();
        if (entry.indexOf(".") >= 0) {
            return;
        }
        if (entry.isEmpty() || entry.toString().equals("-")) {
            entry.append('0');
        }
        entry.append('.');
    }

    void operator(char op) {
        if (error != null) {
            clear();
        }
        showingResult = false;
        if (entry.isEmpty() || entry.toString().equals("-")) {
            if (!tokens.isEmpty()) {
                tokens.set(tokens.size() - 1, String.valueOf(op));
                return;
            }
            entry.setLength(0);
            entry.append('0');
        }
        tokens.add(trimPoint(entry.toString()));
        tokens.add(String.valueOf(op));
        entry.setLength(0);
    }

    void negate() {
        startFresh();
        if (entry.isEmpty()) {
            entry.append('-');
        } else if (entry.charAt(0) == '-') {
            entry.deleteCharAt(0);
        } else {
            entry.insert(0, '-');
        }
    }

    void percent() {
        if (error != null || entry.isEmpty() || entry.toString().equals("-")) {
            return;
        }
        BigDecimal value = new BigDecimal(trimPoint(entry.toString())).divide(BigDecimal.valueOf(100), PRECISION);
        entry.setLength(0);
        entry.append(plain(value));
        showingResult = false;
    }

    void backspace() {
        if (error != null || showingResult) {
            clear();
            return;
        }
        if (!entry.isEmpty()) {
            entry.setLength(entry.length() - 1);
        } else if (!tokens.isEmpty()) {
            tokens.removeLast();
            entry.append(tokens.removeLast());
        }
    }

    void clear() {
        tokens.clear();
        entry.setLength(0);
        showingResult = false;
        error = null;
    }

    void equals() {
        if (error != null || tokens.isEmpty()) {
            return;
        }
        try {
            BigDecimal result = evaluate();
            clear();
            entry.append(plain(result));
            showingResult = true;
        } catch (ArithmeticException e) {
            clear();
            error = "Nie dziel przez 0";
        }
    }

    /** The expression above the main line, e.g. "12 + 3 *". */
    List<String> expression() {
        return List.copyOf(tokens);
    }

    /** The main line: the number being typed, the result or an error. */
    String display() {
        if (error != null) {
            return error;
        }
        if (entry.isEmpty()) {
            return "0";
        }
        String text = entry.toString();
        int dot = text.indexOf('.');
        boolean negative = text.startsWith("-");
        String integer = dot < 0 ? text : text.substring(0, dot);
        if (negative) {
            integer = integer.substring(1);
        }
        StringBuilder grouped = new StringBuilder();
        for (int i = 0; i < integer.length(); i++) {
            if (i > 0 && (integer.length() - i) % 3 == 0) {
                grouped.append(' ');
            }
            grouped.append(integer.charAt(i));
        }
        String fraction = dot < 0 ? "" : "," + text.substring(dot + 1);
        return (negative ? "-" : "") + grouped + fraction;
    }

    boolean hasError() {
        return error != null;
    }

    /** The value of the whole expression as typed, shown as a hint before "=". */
    String preview() {
        if (error != null || tokens.isEmpty() || entry.isEmpty() || entry.toString().equals("-")) {
            return null;
        }
        try {
            return format(evaluate());
        } catch (ArithmeticException e) {
            return null;
        }
    }

    static String format(String number) {
        return number.replace('.', ',');
    }

    private static String format(BigDecimal value) {
        return format(plain(value));
    }

    private BigDecimal evaluate() {
        List<BigDecimal> values = new ArrayList<>();
        List<Character> ops = new ArrayList<>();
        values.add(new BigDecimal(tokens.getFirst()));
        for (int i = 1; i < tokens.size(); i += 2) {
            char op = tokens.get(i).charAt(0);
            String next = i + 1 < tokens.size() ? tokens.get(i + 1) : trimPoint(entry.toString());
            BigDecimal value = new BigDecimal(next.isEmpty() || next.equals("-") ? "0" : next);
            if (op == MULTIPLY || op == DIVIDE) {
                BigDecimal left = values.removeLast();
                values.add(op == MULTIPLY ? left.multiply(value, PRECISION) : left.divide(value, PRECISION));
            } else {
                ops.add(op);
                values.add(value);
            }
        }
        BigDecimal result = values.getFirst();
        for (int i = 0; i < ops.size(); i++) {
            BigDecimal value = values.get(i + 1);
            result = ops.get(i) == ADD ? result.add(value, PRECISION) : result.subtract(value, PRECISION);
        }
        return result;
    }

    private static String plain(BigDecimal value) {
        BigDecimal rounded = value.round(PRECISION).stripTrailingZeros();
        if (rounded.signum() == 0) {
            return "0";
        }
        String text = rounded.toPlainString();
        if (text.replace("-", "").replace(".", "").length() <= PLAIN_LIMIT) {
            return text;
        }
        return rounded.round(new MathContext(12, RoundingMode.HALF_EVEN)).stripTrailingZeros().toString().replace("E+", "e").replace("E", "e");
    }

    private void startFresh() {
        if (error != null || showingResult) {
            clear();
        }
    }

    private int digitCount() {
        int n = 0;
        for (int i = 0; i < entry.length(); i++) {
            if (Character.isDigit(entry.charAt(i))) {
                n++;
            }
        }
        return n;
    }

    private static String trimPoint(String number) {
        return number.endsWith(".") ? number.substring(0, number.length() - 1) : number;
    }
}
