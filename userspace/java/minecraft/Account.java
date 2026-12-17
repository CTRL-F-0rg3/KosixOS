import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermissions;
import java.util.Map;
import java.util.Properties;
import java.util.UUID;

/**
 * Microsoft account sign-in with the device code flow (the code is typed
 * on another device), then Xbox Live, XSTS and Minecraft services. Only an
 * account that owns Minecraft gets a profile.
 */
final class Account {
    private static final String MS = "https://login.microsoftonline.com/consumers/oauth2/v2.0/";
    private static final String SCOPE = "XboxLive.signin offline_access";
    private static final long REFRESH_MARGIN_S = 600;

    String name;
    String uuid;
    String xuid;
    String token;
    long expires;
    String refresh;
    boolean offline;

    /** Local profile for singleplayer without signing in; the UUID matches what servers in offline mode compute. */
    static Account offline(String name) {
        Account a = new Account();
        a.name = name;
        a.uuid = UUID.nameUUIDFromBytes(("OfflinePlayer:" + name).getBytes(StandardCharsets.UTF_8)).toString().replace("-", "");
        a.xuid = "";
        a.token = "0";
        a.expires = Long.MAX_VALUE;
        a.refresh = "";
        a.offline = true;
        return a;
    }

    static boolean validName(String name) {
        return name.matches("[A-Za-z0-9_]{3,16}");
    }

    static Path file(Path game) {
        return game.resolve("kosix-konto.properties");
    }

    static Account load(Path game) throws IOException {
        Path f = file(game);
        if (!Files.isRegularFile(f)) {
            return null;
        }
        Properties p = new Properties();
        try (InputStream in = Files.newInputStream(f)) {
            p.load(in);
        }
        Account a = new Account();
        a.name = p.getProperty("name");
        a.uuid = p.getProperty("uuid");
        a.xuid = p.getProperty("xuid", "");
        a.token = p.getProperty("token");
        a.expires = Long.parseLong(p.getProperty("expires", "0"));
        a.refresh = p.getProperty("refresh", "");
        a.offline = Boolean.parseBoolean(p.getProperty("offline", "false"));
        return a.name == null || a.token == null ? null : a;
    }

    void save(Path game) throws IOException {
        Files.createDirectories(game);
        Properties p = new Properties();
        p.setProperty("name", name);
        p.setProperty("uuid", uuid);
        p.setProperty("xuid", xuid);
        p.setProperty("token", token);
        p.setProperty("expires", Long.toString(expires));
        p.setProperty("refresh", refresh);
        p.setProperty("offline", Boolean.toString(offline));
        Path f = file(game);
        Files.deleteIfExists(f);
        Files.createFile(f, PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rw-------")));
        try (OutputStream out = Files.newOutputStream(f)) {
            p.store(out, "konto Minecraft (KosixOS)");
        }
    }

    boolean fresh() {
        return offline || System.currentTimeMillis() / 1000 + REFRESH_MARGIN_S < expires;
    }

    static Account login(String clientId) throws IOException, InterruptedException {
        Http.Reply r = Http.postForm(MS + "devicecode", Map.of("client_id", clientId, "scope", SCOPE));
        if (!r.ok()) {
            throw new IOException("Microsoft odrzucił prośbę o kod: " + describe(r));
        }
        Object code = r.json();
        System.out.println();
        System.out.println("Otwórz na telefonie lub komputerze: " + Json.string(Json.at(code, "verification_uri")));
        System.out.println("i wpisz kod: " + Json.string(Json.at(code, "user_code")));
        System.out.println();
        long interval = Math.max(1, Json.number(Json.at(code, "interval")));
        long deadline = System.currentTimeMillis() + Json.number(Json.at(code, "expires_in")) * 1000;
        while (System.currentTimeMillis() < deadline) {
            Thread.sleep(interval * 1000);
            Http.Reply t = Http.postForm(MS + "token", Map.of(
                    "grant_type", "urn:ietf:params:oauth:grant-type:device_code",
                    "client_id", clientId,
                    "device_code", Json.string(Json.at(code, "device_code"))));
            if (t.ok()) {
                return fromMicrosoft(t.json());
            }
            String error = Json.string(Json.at(t.json(), "error"));
            if ("slow_down".equals(error)) {
                interval += 5;
            } else if (!"authorization_pending".equals(error)) {
                throw new IOException("logowanie przerwane: " + error);
            }
        }
        throw new IOException("kod wygasł, spróbuj jeszcze raz");
    }

    void renew(String clientId) throws IOException {
        Http.Reply r = Http.postForm(MS + "token", Map.of(
                "grant_type", "refresh_token",
                "client_id", clientId,
                "scope", SCOPE,
                "refresh_token", refresh));
        if (!r.ok()) {
            throw new IOException("sesja Microsoft wygasła, zaloguj się ponownie: minecraft login");
        }
        Account a = fromMicrosoft(r.json());
        name = a.name;
        uuid = a.uuid;
        xuid = a.xuid;
        token = a.token;
        expires = a.expires;
        refresh = a.refresh;
    }

    private static Account fromMicrosoft(Object ms) throws IOException {
        String msToken = Json.string(Json.at(ms, "access_token"));
        Http.Reply xbl = Http.postJson("https://user.auth.xboxlive.com/user/authenticate",
                "{\"Properties\":{\"AuthMethod\":\"RPS\",\"SiteName\":\"user.auth.xboxlive.com\",\"RpsTicket\":"
                        + Json.quote("d=" + msToken) + "},\"RelyingParty\":\"http://auth.xboxlive.com\",\"TokenType\":\"JWT\"}");
        if (!xbl.ok()) {
            throw new IOException("Xbox Live odrzucił logowanie: " + describe(xbl));
        }
        Http.Reply xsts = Http.postJson("https://xsts.auth.xboxlive.com/xsts/authorize",
                "{\"Properties\":{\"SandboxId\":\"RETAIL\",\"UserTokens\":[" + Json.quote(Json.string(Json.at(xbl.json(), "Token")))
                        + "]},\"RelyingParty\":\"rp://api.minecraftservices.com/\",\"TokenType\":\"JWT\"}");
        if (!xsts.ok()) {
            throw new IOException("brak dostępu do Xbox Live (konto dziecka albo bez profilu Xbox?): " + describe(xsts));
        }
        Object claims = Json.list(Json.at(xsts.json(), "DisplayClaims", "xui")).getFirst();
        String uhs = Json.string(Json.at(claims, "uhs"));
        Http.Reply mc = Http.postJson("https://api.minecraftservices.com/authentication/login_with_xbox",
                "{\"identityToken\":" + Json.quote("XBL3.0 x=" + uhs + ";" + Json.string(Json.at(xsts.json(), "Token"))) + "}");
        if (!mc.ok()) {
            throw new IOException("usługi Minecraft odrzuciły logowanie (czy identyfikator aplikacji ma zgodę Mojang?): " + describe(mc));
        }
        Account a = new Account();
        a.token = Json.string(Json.at(mc.json(), "access_token"));
        a.expires = System.currentTimeMillis() / 1000 + Json.number(Json.at(mc.json(), "expires_in"));
        a.refresh = Json.string(Json.at(ms, "refresh_token"));
        a.xuid = Json.string(Json.at(claims, "xid")) != null ? Json.string(Json.at(claims, "xid")) : "";
        Http.Reply profile = Http.get("https://api.minecraftservices.com/minecraft/profile", a.token);
        if (profile.status() == 404) {
            throw new IOException("to konto nie ma kupionego Minecraft: Java Edition");
        }
        if (!profile.ok()) {
            throw new IOException("nie można pobrać profilu: " + describe(profile));
        }
        a.name = Json.string(Json.at(profile.json(), "name"));
        a.uuid = Json.string(Json.at(profile.json(), "id"));
        return a;
    }

    private static String describe(Http.Reply r) {
        String body = r.body() == null ? "" : r.body().strip();
        return "HTTP " + r.status() + (body.isEmpty() ? "" : " " + body.substring(0, Math.min(body.length(), 300)));
    }
}
