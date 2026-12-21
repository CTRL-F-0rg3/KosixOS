import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;

/**
 * Minecraft: Java Edition launcher for KosixOS. Signs in with a Microsoft
 * account that owns the game, downloads the game from Mojang and starts it
 * with KosixOS builds of SDL3 (window through loom) and OpenAL.
 */
public final class Minecraft {
    private static final String[] CONFIGS = {"/etc/sys/minecraft.conf", ".config/kosix/minecraft.conf"};
    private static final String HELP = """
            minecraft                uruchom grę (bez logowania gra w trybie offline)
            minecraft login          zaloguj się kontem Microsoft z kupioną grą
            minecraft offline <nick> graj bez logowania (tylko świat jednoosobowy i serwery offline)
            minecraft logout         usuń zapisane logowanie
            minecraft wersje         pokaż wydania gry
            minecraft pobierz [wersja]  tylko pobierz grę (bez uruchamiania)
            minecraft <wersja>       uruchom konkretną wersję, np. minecraft 26.4
            Ustawienia: ~/.config/kosix/minecraft.conf (man minecraft)
            """;
    private static final String DEFAULT_OPTIONS = """
            preferredGraphicsBackend:"opengl"
            lang:pl_pl
            renderDistance:4
            simulationDistance:5
            maxFps:30
            enableVsync:false
            graphicsMode:0
            renderClouds:"false"
            particles:2
            entityShadows:false
            biomeBlendRadius:0
            mipmapLevels:0
            ao:false
            """;

    private final Map<String, String> config = new LinkedHashMap<>();
    private final Path game;
    private final Path libs;

    private Minecraft() throws IOException {
        Path home = Path.of(System.getProperty("user.home"));
        for (String c : CONFIGS) {
            Path p = c.startsWith("/") ? Path.of(c) : home.resolve(c);
            if (Files.isRegularFile(p)) {
                for (String line : Files.readAllLines(p)) {
                    int eq = line.indexOf('=');
                    if (eq > 0 && !line.startsWith("#")) {
                        config.put(line.substring(0, eq).strip(), line.substring(eq + 1).strip());
                    }
                }
            }
        }
        game = Path.of(config.getOrDefault("katalog", home.resolve(".minecraft").toString()));
        libs = Path.of(config.getOrDefault("biblioteki", "/usr/lib/minecraft"));
    }

    public static void main(String[] args) {
        Minecraft launcher = null;
        try {
            launcher = new Minecraft();
            System.exit(launcher.run(args));
        } catch (IOException e) {
            System.err.println("minecraft: " + e.getMessage());
            if (launcher != null) {
                launcher.logError(e);
            }
            System.exit(1);
        } catch (InterruptedException e) {
            System.exit(130);
        }
    }

    /** Started from the dock there is no terminal: keep the reason on disk. */
    private void logError(IOException e) {
        try {
            Path log = game.resolve("logs").resolve("launcher.log");
            Files.createDirectories(log.getParent());
            Files.writeString(log, java.time.LocalDateTime.now() + " minecraft: " + e.getMessage() + "\n",
                    java.nio.file.StandardOpenOption.CREATE, java.nio.file.StandardOpenOption.APPEND);
        } catch (IOException ignored) {
            // nothing more to do without a writable home
        }
    }

    private int run(String[] args) throws IOException, InterruptedException {
        String cmd = args.length == 0 ? "" : args[0];
        switch (cmd) {
            case "help", "-h", "--help", "pomoc" -> System.out.print(HELP);
            case "login" -> login();
            case "offline" -> {
                String nick = args.length > 1 ? args[1] : defaultNick();
                if (!Account.validName(nick)) {
                    throw new IOException("nick musi mieć 3-16 znaków: litery, cyfry, _");
                }
                Account.offline(nick).save(game);
                System.out.println("profil offline: " + nick + " (uruchom: minecraft)");
            }
            case "logout" -> {
                Files.deleteIfExists(Account.file(game));
                System.out.println("wylogowano");
            }
            case "wersje" -> versions();
            case "pobierz" -> {
                Install in = Install.prepare(game, args.length > 1 ? args[1] : config.getOrDefault("wersja", "najnowsza"));
                writeOptions();
                System.out.println("pobrano Minecraft " + in.id + " do " + game);
            }
            default -> {
                return play(cmd.isEmpty() ? config.getOrDefault("wersja", "najnowsza") : cmd);
            }
        }
        return 0;
    }

    private String clientId() throws IOException {
        String id = config.get("client_id");
        if (id == null || id.isEmpty()) {
            throw new IOException("brak client_id w /etc/sys/minecraft.conf ani ~/.config/kosix/minecraft.conf (zobacz: man minecraft)");
        }
        return id;
    }

    private void login() throws IOException, InterruptedException {
        try {
            Account a = Account.login(clientId());
            a.save(game);
            System.out.println("zalogowano jako " + a.name);
        } catch (IOException e) {
            throw new IOException(e.getMessage() + "\nbez logowania: minecraft offline <nick>");
        }
    }

    private String defaultNick() {
        String nick = config.getOrDefault("nick", System.getProperty("user.name", "Gracz"));
        return Account.validName(nick) ? nick : "Gracz";
    }

    private void versions() throws IOException {
        Object m = Install.manifest();
        System.out.println("najnowsze wydanie: " + Json.string(Json.at(m, "latest", "release")));
        Json.list(Json.at(m, "versions")).stream()
                .filter(v -> "release".equals(Json.string(Json.at(v, "type"))))
                .limit(15)
                .forEach(v -> System.out.println("  " + Json.string(Json.at(v, "id"))));
    }

    private Account account() throws IOException {
        Account a = Account.load(game);
        if (a == null) {
            System.out.println("brak logowania, gra offline (minecraft login, żeby się zalogować)");
            return Account.offline(defaultNick());
        }
        if (!a.fresh()) {
            System.out.println("odświeżanie logowania…");
            try {
                a.renew(clientId());
                a.save(game);
            } catch (IOException e) {
                System.out.println(e.getMessage() + "; gra offline jako " + a.name);
                return Account.offline(a.name);
            }
        }
        return a;
    }

    private int play(String version) throws IOException, InterruptedException {
        Account account = account();
        Install in = Install.prepare(game, version);
        writeOptions();
        Path natives = game.resolve("versions").resolve(in.id).resolve("natives");
        Files.createDirectories(natives);
        Map<String, String> vars = new LinkedHashMap<>();
        vars.put("auth_player_name", account.name);
        vars.put("version_name", in.id);
        vars.put("game_directory", game.toString());
        vars.put("assets_root", game.resolve("assets").toString());
        vars.put("assets_index_name", Json.string(Json.at(in.version, "assetIndex", "id")));
        vars.put("auth_uuid", account.uuid);
        vars.put("auth_access_token", account.token);
        vars.put("auth_xuid", account.xuid);
        vars.put("clientid", config.getOrDefault("client_id", ""));
        vars.put("user_type", account.offline ? "legacy" : "msa");
        vars.put("version_type", Json.string(Json.at(in.version, "type")));
        vars.put("natives_directory", natives.toString());
        vars.put("launcher_name", "kosix");
        vars.put("launcher_version", "1");
        vars.put("library_directory", game.resolve("libraries").toString());
        vars.put("classpath_separator", ":");
        vars.put("classpath", in.classpath.stream().map(Path::toString).collect(Collectors.joining(":")));

        List<String> cmd = new ArrayList<>();
        cmd.add(Path.of(System.getProperty("java.home"), "bin", "java").toString());
        cmd.add("-Xmx" + config.getOrDefault("pamiec", "2G"));
        cmd.add("-XX:+UseG1GC");
        // LWJGL knows only Linux by name; KosixOS runs the same musl binaries
        cmd.add("-Dos.name=Linux");
        cmd.add("-Dorg.lwjgl.opengl.contextAPI=EGL");
        cmd.add("-Dorg.lwjgl.sdl.libname=" + libs.resolve("libSDL3.so"));
        cmd.add("-Dorg.lwjgl.openal.libname=" + libs.resolve("libopenal.so"));
        cmd.add("-Dorg.lwjgl.system.allocator=system");
        cmd.addAll(arguments(Json.at(in.version, "arguments", "jvm"), vars));
        cmd.add(Json.string(Json.at(in.version, "mainClass")));
        cmd.addAll(arguments(Json.at(in.version, "arguments", "game"), vars));

        Path argfile = game.resolve("kosix-uruchom.args");
        Files.writeString(argfile, cmd.subList(1, cmd.size()).stream().map(Minecraft::argQuote).collect(Collectors.joining("\n")) + "\n");
        ProcessBuilder pb = new ProcessBuilder(cmd.getFirst(), "@" + argfile).directory(game.toFile()).inheritIO();
        Map<String, String> env = pb.environment();
        env.put("LD_PRELOAD", libs.resolve("libglibc-shim.so").toString());
        env.put("LD_LIBRARY_PATH", libs + (env.containsKey("LD_LIBRARY_PATH") ? ":" + env.get("LD_LIBRARY_PATH") : ""));
        env.putIfAbsent("SDL_VIDEO_DRIVER", "kosix");
        env.putIfAbsent("ALSOFT_CONF", libs.resolve("alsoft.conf").toString());
        env.putIfAbsent("EGL_PLATFORM", "surfaceless");
        env.putIfAbsent("LIBGL_ALWAYS_SOFTWARE", "1");
        env.putIfAbsent("GALLIUM_DRIVER", "llvmpipe");
        env.putIfAbsent("XDG_RUNTIME_DIR", "/tmp");
        System.out.println("uruchamianie Minecraft " + in.id + " jako " + account.name + (account.offline ? " (offline)" : "") + "…");
        return pb.start().waitFor();
    }

    private static List<String> arguments(Object list, Map<String, String> vars) {
        List<String> out = new ArrayList<>();
        for (Object a : Json.list(list)) {
            if (a instanceof String s) {
                out.add(substitute(s, vars));
            } else if (Install.allowed(Json.at(a, "rules"))) {
                Object v = Json.at(a, "value");
                if (v instanceof String s) {
                    out.add(substitute(s, vars));
                } else {
                    Json.list(v).forEach(x -> out.add(substitute(Json.string(x), vars)));
                }
            }
        }
        return out;
    }

    private static String substitute(String s, Map<String, String> vars) {
        for (Map.Entry<String, String> e : vars.entrySet()) {
            s = s.replace("${" + e.getKey() + "}", e.getValue() == null ? "" : e.getValue());
        }
        return s;
    }

    private static String argQuote(String a) {
        return "\"" + a.replace("\\", "\\\\").replace("\"", "\\\"") + "\"";
    }

    /** Settings that keep software rendering playable, only on first start. */
    private void writeOptions() throws IOException {
        Path options = game.resolve("options.txt");
        if (!Files.exists(options)) {
            Files.createDirectories(game);
            Files.writeString(options, DEFAULT_OPTIONS);
        }
    }
}
