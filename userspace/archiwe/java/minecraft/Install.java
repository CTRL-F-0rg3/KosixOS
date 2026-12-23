import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.atomic.AtomicInteger;

/** Fetches a game version from Mojang: its JSON, client, libraries and assets. */
final class Install {
    static final String MANIFEST = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
    private static final int THREADS = 8;

    final Path game;
    final Object version;
    final String id;
    final List<Path> classpath = new ArrayList<>();

    private Install(Path game, Object version) {
        this.game = game;
        this.version = version;
        this.id = Json.string(Json.at(version, "id"));
    }

    static Object manifest() throws IOException {
        return Http.getJson(MANIFEST);
    }

    /** "najnowsza" or empty picks the latest release. */
    static Install prepare(Path game, String wanted) throws IOException {
        Path versions = game.resolve("versions");
        Object manifest;
        try {
            manifest = manifest();
        } catch (IOException e) {
            Path local = wanted.isEmpty() || wanted.equals("najnowsza") ? newestInstalled(versions) : versions.resolve(wanted).resolve(wanted + ".json");
            if (local != null && Files.isRegularFile(local)) {
                System.out.println("brak sieci, używam pobranej wersji " + local.getFileName().toString().replace(".json", ""));
                return complete(game, Json.parse(Files.readString(local)));
            }
            throw new IOException("brak sieci i brak pobranej wersji (" + e.getMessage() + ")");
        }
        String id = wanted.isEmpty() || wanted.equals("najnowsza") ? Json.string(Json.at(manifest, "latest", "release")) : wanted;
        Object entry = Json.list(Json.at(manifest, "versions")).stream()
                .filter(v -> id.equals(Json.string(Json.at(v, "id"))))
                .findFirst()
                .orElseThrow(() -> new IOException("nie ma wersji " + id));
        Path json = versions.resolve(id).resolve(id + ".json");
        Http.download(Json.string(Json.at(entry, "url")), json, Json.string(Json.at(entry, "sha1")));
        return complete(game, Json.parse(Files.readString(json)));
    }

    /** The installed version with the latest release time, for offline play. */
    private static Path newestInstalled(Path versions) throws IOException {
        if (!Files.isDirectory(versions)) {
            return null;
        }
        Path best = null;
        String bestTime = "";
        try (var dirs = Files.list(versions)) {
            for (Path dir : dirs.toList()) {
                String id = dir.getFileName().toString();
                Path json = dir.resolve(id + ".json");
                if (!Files.isRegularFile(json) || !Files.isRegularFile(dir.resolve(id + ".jar"))) {
                    continue;
                }
                String time = Json.string(Json.at(Json.parse(Files.readString(json)), "releaseTime"));
                if (time != null && time.compareTo(bestTime) > 0) {
                    best = json;
                    bestTime = time;
                }
            }
        }
        return best;
    }

    private static Install complete(Path game, Object version) throws IOException {
        Install in = new Install(game, version);
        in.fetch();
        return in;
    }

    static boolean allowed(Object rules) {
        List<Object> list = Json.list(rules);
        if (list.isEmpty()) {
            return true;
        }
        boolean allow = false;
        for (Object r : list) {
            if (!Json.object(Json.at(r, "features")).isEmpty()) {
                continue;
            }
            Object os = Json.at(r, "os");
            boolean match = os == null || (matches(Json.string(Json.at(os, "name")), "linux") && matches(Json.string(Json.at(os, "arch")), "x86_64"));
            if (match) {
                allow = "allow".equals(Json.string(Json.at(r, "action")));
            }
        }
        return allow;
    }

    private static boolean matches(String want, String have) {
        return want == null || want.equals(have) || (have.equals("x86_64") && want.equals("x64"));
    }

    private void fetch() throws IOException {
        List<Job> jobs = new ArrayList<>();
        Path client = game.resolve("versions").resolve(id).resolve(id + ".jar");
        jobs.add(new Job(Json.string(Json.at(version, "downloads", "client", "url")), client, Json.string(Json.at(version, "downloads", "client", "sha1"))));
        Path libraries = game.resolve("libraries");
        for (Object lib : Json.list(Json.at(version, "libraries"))) {
            String name = Json.string(Json.at(lib, "name"));
            if (!allowed(Json.at(lib, "rules")) || name.contains("aarch_64") || name.contains("arm64")) {
                continue;
            }
            Object art = Json.at(lib, "downloads", "artifact");
            if (art == null) {
                continue;
            }
            Path path = libraries.resolve(Json.string(Json.at(art, "path")));
            jobs.add(new Job(Json.string(Json.at(art, "url")), path, Json.string(Json.at(art, "sha1"))));
            classpath.add(path);
        }
        classpath.add(client);
        Object index = Json.at(version, "assetIndex");
        Path indexFile = game.resolve("assets").resolve("indexes").resolve(Json.string(Json.at(index, "id")) + ".json");
        Http.download(Json.string(Json.at(index, "url")), indexFile, Json.string(Json.at(index, "sha1")));
        Path objects = game.resolve("assets").resolve("objects");
        for (Map.Entry<String, Object> e : Json.object(Json.at(Json.parse(Files.readString(indexFile)), "objects")).entrySet()) {
            String hash = Json.string(Json.at(e.getValue(), "hash"));
            String sub = hash.substring(0, 2) + "/" + hash;
            jobs.add(new Job("https://resources.download.minecraft.net/" + sub, objects.resolve(sub), hash));
        }
        run(jobs);
    }

    private record Job(String url, Path dest, String sha1) {}

    private void run(List<Job> jobs) throws IOException {
        List<Job> missing = jobs.stream().filter(j -> !Files.isRegularFile(j.dest)).toList();
        if (missing.isEmpty()) {
            return;
        }
        System.out.println("pobieranie wersji " + id + ": " + missing.size() + " plików");
        AtomicInteger done = new AtomicInteger();
        try (ExecutorService pool = Executors.newFixedThreadPool(THREADS)) {
            List<Future<?>> futures = new ArrayList<>();
            for (Job j : missing) {
                futures.add(pool.submit(() -> {
                    Http.download(j.url, j.dest, j.sha1);
                    int n = done.incrementAndGet();
                    if (n % 200 == 0 || n == missing.size()) {
                        System.out.println("  " + n + "/" + missing.size());
                    }
                    return null;
                }));
            }
            for (Future<?> f : futures) {
                f.get();
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            throw new IOException("przerwano");
        } catch (java.util.concurrent.ExecutionException e) {
            throw e.getCause() instanceof IOException io ? io : new IOException(e.getCause());
        }
    }
}
