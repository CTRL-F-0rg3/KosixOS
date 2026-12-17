import static java.lang.foreign.ValueLayout.ADDRESS;
import static java.lang.foreign.ValueLayout.JAVA_BOOLEAN;
import static java.lang.foreign.ValueLayout.JAVA_BYTE;
import static java.lang.foreign.ValueLayout.JAVA_INT;
import static java.lang.foreign.ValueLayout.JAVA_LONG;
import static java.lang.foreign.ValueLayout.JAVA_SHORT;

import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.SymbolLookup;
import java.lang.invoke.MethodHandle;
import java.nio.file.Path;

/** A KosixOS window drawn through libkosix (kosix/ui.h, kosix/draw.h). */
final class Ui implements AutoCloseable {
    static final int EVENT_RESIZE = 1;
    static final int EVENT_KEY = 2;
    static final int EVENT_POINTER_MOVE = 3;
    static final int EVENT_POINTER_DOWN = 4;
    static final int EVENT_POINTER_UP = 5;
    static final int EVENT_CLOSE = 7;

    static final int KEY_ENTER = 0x28;
    static final int KEY_ESCAPE = 0x29;
    static final int KEY_BACKSPACE = 0x2A;
    static final int KEY_DELETE = 0x4C;
    static final int KEY_PAD_ENTER = 0x58;

    // struct kx_window: surface, shm {id, addr, len}, canvas {pixels, width, height, stride}, closed
    private static final long WINDOW_SIZE = 64;
    private static final long CANVAS = 32;
    private static final long CANVAS_WIDTH = 40;
    private static final long CANVAS_HEIGHT = 44;
    // struct kx_event: type, x, y, width, height, button, scroll, key, pressed, repeat, text, mods
    private static final long EVENT_SIZE = 64;

    private static final Linker LINKER = Linker.nativeLinker();
    private static final SymbolLookup LIBKOSIX = SymbolLookup.libraryLookup(Path.of("/usr/lib/libkosix.so"), Arena.global());

    private static final MethodHandle OPEN = function("kx_window_open", FunctionDescriptor.of(JAVA_BOOLEAN, ADDRESS, JAVA_INT, JAVA_INT, ADDRESS));
    private static final MethodHandle CLOSE = function("kx_window_close", FunctionDescriptor.ofVoid(ADDRESS));
    private static final MethodHandle PRESENT = function("kx_window_present", FunctionDescriptor.ofVoid(ADDRESS));
    private static final MethodHandle NEXT_EVENT = function("kx_ui_next_event", FunctionDescriptor.of(JAVA_BOOLEAN, ADDRESS, ADDRESS, JAVA_LONG));
    private static final MethodHandle FILL_RECT = function("kx_fill_rect", FunctionDescriptor.ofVoid(ADDRESS, JAVA_INT, JAVA_INT, JAVA_INT, JAVA_INT, JAVA_INT));
    private static final MethodHandle FILL_CIRCLE = function("kx_fill_circle", FunctionDescriptor.ofVoid(ADDRESS, JAVA_INT, JAVA_INT, JAVA_INT, JAVA_INT));
    private static final MethodHandle LINE = function("kx_line", FunctionDescriptor.ofVoid(ADDRESS, JAVA_INT, JAVA_INT, JAVA_INT, JAVA_INT, JAVA_INT));
    private static final MethodHandle TEXT = function("kx_text", FunctionDescriptor.of(JAVA_INT, ADDRESS, JAVA_INT, JAVA_INT, ADDRESS, JAVA_INT, JAVA_INT));
    private static final MethodHandle TEXT_WIDTH = function("kx_text_width", FunctionDescriptor.of(JAVA_INT, ADDRESS, JAVA_INT));

    static final int FONT_HEIGHT = 16;

    record Event(int type, int x, int y, int key, boolean pressed, int text) {}

    private final Arena arena = Arena.ofConfined();
    private final MemorySegment window = arena.allocate(WINDOW_SIZE, 8);
    private final MemorySegment canvas = window.asSlice(CANVAS);
    private final MemorySegment event = arena.allocate(EVENT_SIZE, 8);

    private static MethodHandle function(String name, FunctionDescriptor signature) {
        return LINKER.downcallHandle(LIBKOSIX.find(name).orElseThrow(), signature);
    }

    Ui(int width, int height, String title) throws Throwable {
        boolean opened = (boolean) OPEN.invokeExact(window, width, height, arena.allocateFrom(title));
        if (!opened) {
            throw new IllegalStateException("nie można otworzyć okna (czy działa serwer okien?)");
        }
    }

    int width() {
        return window.get(JAVA_INT, CANVAS_WIDTH);
    }

    int height() {
        return window.get(JAVA_INT, CANVAS_HEIGHT);
    }

    /** Waits up to timeoutMs for an event of this window; null when none came. */
    Event next(long timeoutMs) throws Throwable {
        boolean got = (boolean) NEXT_EVENT.invokeExact(window, event, timeoutMs);
        if (!got) {
            return null;
        }
        return new Event(
                event.get(JAVA_INT, 0),
                event.get(JAVA_INT, 4),
                event.get(JAVA_INT, 8),
                Short.toUnsignedInt(event.get(JAVA_SHORT, 28)),
                event.get(JAVA_BYTE, 30) != 0,
                event.get(JAVA_INT, 32));
    }

    void present() throws Throwable {
        PRESENT.invokeExact(window);
    }

    void fillRect(int x, int y, int w, int h, int color) throws Throwable {
        FILL_RECT.invokeExact(canvas, x, y, w, h, color);
    }

    void fillCircle(int cx, int cy, int r, int color) throws Throwable {
        FILL_CIRCLE.invokeExact(canvas, cx, cy, r, color);
    }

    void line(int x0, int y0, int x1, int y1, int color) throws Throwable {
        LINE.invokeExact(canvas, x0, y0, x1, y1, color);
    }

    void fillRoundRect(int x, int y, int w, int h, int r, int color) throws Throwable {
        r = Math.min(r, Math.min(w, h) / 2);
        fillRect(x + r, y, w - 2 * r, h, color);
        fillRect(x, y + r, r, h - 2 * r, color);
        fillRect(x + w - r, y + r, r, h - 2 * r, color);
        fillCircle(x + r, y + r, r, color);
        fillCircle(x + w - r - 1, y + r, r, color);
        fillCircle(x + r, y + h - r - 1, r, color);
        fillCircle(x + w - r - 1, y + h - r - 1, r, color);
    }

    /** A line `thickness` pixels wide. */
    void thickLine(int x0, int y0, int x1, int y1, int thickness, int color) throws Throwable {
        boolean steep = Math.abs(y1 - y0) > Math.abs(x1 - x0);
        for (int i = -thickness / 2; i < thickness - thickness / 2; i++) {
            if (steep) {
                line(x0 + i, y0, x1 + i, y1, color);
            } else {
                line(x0, y0 + i, x1, y1 + i, color);
            }
        }
    }

    int text(int x, int y, String text, int color, int scale) throws Throwable {
        try (Arena local = Arena.ofConfined()) {
            return (int) TEXT.invokeExact(canvas, x, y, local.allocateFrom(text), color, scale);
        }
    }

    int textWidth(String text, int scale) throws Throwable {
        try (Arena local = Arena.ofConfined()) {
            return (int) TEXT_WIDTH.invokeExact(local.allocateFrom(text), scale);
        }
    }

    @Override
    public void close() {
        try {
            CLOSE.invokeExact(window);
        } catch (Throwable e) {
            throw new IllegalStateException(e);
        } finally {
            arena.close();
        }
    }

    static int rgb(int rgb) {
        return 0xFF000000 | rgb;
    }
}
