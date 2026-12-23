import static java.lang.foreign.ValueLayout.ADDRESS;
import static java.lang.foreign.ValueLayout.JAVA_INT;
import static java.lang.foreign.ValueLayout.JAVA_LONG;
import static java.lang.foreign.ValueLayout.JAVA_SHORT;

import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.io.PrintStream;
import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemorySegment;
import java.lang.invoke.MethodHandle;
import java.nio.charset.StandardCharsets;

/** The terminal in raw mode: keys arrive one by one and are not echoed. */
final class Terminal implements AutoCloseable {
    private static final int STDIN = 0;
    private static final int STDOUT = 1;
    private static final int TERMIOS_SIZE = 60;
    private static final long LOCAL_FLAGS = 12;
    private static final int ICANON = 2;
    private static final int ECHO = 8;
    private static final int TCSANOW = 0;
    private static final long TIOCGWINSZ = 0x5413;

    private static final Linker LINKER = Linker.nativeLinker();
    private static final MethodHandle TCGETATTR = libc("tcgetattr", FunctionDescriptor.of(JAVA_INT, JAVA_INT, ADDRESS));
    private static final MethodHandle TCSETATTR = libc("tcsetattr", FunctionDescriptor.of(JAVA_INT, JAVA_INT, JAVA_INT, ADDRESS));
    private static final MethodHandle IOCTL = LINKER.downcallHandle(
            LINKER.defaultLookup().find("ioctl").orElseThrow(),
            FunctionDescriptor.of(JAVA_INT, JAVA_INT, JAVA_LONG, ADDRESS),
            Linker.Option.firstVariadicArg(2));

    private final Arena arena = Arena.ofConfined();
    private final MemorySegment saved = arena.allocate(TERMIOS_SIZE, 8);
    private final PrintStream out = new PrintStream(new FileOutputStream(FileDescriptor.out), false, StandardCharsets.UTF_8);

    private static MethodHandle libc(String name, FunctionDescriptor signature) {
        return LINKER.downcallHandle(LINKER.defaultLookup().find(name).orElseThrow(), signature);
    }

    Terminal() throws Throwable {
        int ignored = (int) TCGETATTR.invokeExact(STDIN, saved);
        MemorySegment raw = arena.allocate(TERMIOS_SIZE, 8);
        raw.copyFrom(saved);
        int flags = raw.get(JAVA_INT, LOCAL_FLAGS);
        raw.set(JAVA_INT, LOCAL_FLAGS, flags & ~(ICANON | ECHO));
        ignored = (int) TCSETATTR.invokeExact(STDIN, TCSANOW, raw);
        out.print("\033[?1049h\033[?25l");
    }

    /** Columns and rows of the window. */
    int[] size() throws Throwable {
        MemorySegment winsize = arena.allocate(8, 8);
        int result = (int) IOCTL.invokeExact(STDOUT, TIOCGWINSZ, winsize);
        if (result != 0) {
            return new int[] {80, 24};
        }
        return new int[] {winsize.get(JAVA_SHORT, 2), winsize.get(JAVA_SHORT, 0)};
    }

    void draw(CharSequence frame) {
        out.print(frame);
        out.flush();
    }

    @Override
    public void close() throws Exception {
        out.print("\033[0m\033[?25h\033[?1049l");
        out.flush();
        try {
            int ignored = (int) TCSETATTR.invokeExact(STDIN, TCSANOW, saved);
        } catch (Throwable e) {
            throw new Exception(e);
        }
        arena.close();
    }
}
