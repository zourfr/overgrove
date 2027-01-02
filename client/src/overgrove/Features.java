package overgrove;

import com.google.gson.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import net.minecraft.client.Minecraft;

/** Every feature from features.json, and whether it is on right now. */
final class Features {
    static final class F {
        final String id, name, about, category;
        final boolean def, careful, ready, hud, global;
        final JsonObject meta;
        private final boolean backDefault;
        int index;
        /** on is what counts; userOn is the player's switch; ruleOff and carefulOff are the server's doing. */
        boolean on, userOn, ruleOff, carefulOff, broken, back, shadow;
        float x, y, size, opacity;
        /** 0 means the theme's text colour. */
        int color;

        boolean backDefault() {
            return backDefault;
        }

        F(JsonObject m) {
            meta = m;
            id = m.get("id").getAsString();
            name = T.t(m.get("name").getAsString());
            about = T.t(m.get("about").getAsString());
            category = m.get("category").getAsString();
            def = m.get("default").getAsBoolean();
            careful = m.get("careful").getAsBoolean();
            ready = !m.has("ready") || m.get("ready").getAsBoolean();
            hud = m.get("kind").getAsString().equals("hud");
            // these belong to the player, not to a server's profile
            backDefault = !m.has("back") || m.get("back").getAsBoolean();
            global = category.equals("Comfort") || id.equals("startup-screen") || id.equals("title-screen") || id.equals("watermark") || id.equals("streamer");
        }
    }

    private static final String FILE = "overgrove-client.json";
    static final List<F> all = new ArrayList<>();
    static final List<String> categories = new ArrayList<>();
    private static final Map<String, F> byId = new HashMap<>();
    static Config config;
    /** The server the player is on (null in own worlds and menus), and the profile in use (null is the default). */
    static String server, profile;
    static Rules.Entry entry;
    static boolean bigText, lessMotion, streamer;
    /** Goes up whenever a setting may have changed. */
    static int version;
    private static FileTime read;
    private static boolean changed;

    private record FileTime(long at, long length) {}

    static {
        try {
            JsonObject o = resource("features.json");
            for (JsonElement c : o.getAsJsonArray("categories")) categories.add(c.getAsString());
            for (JsonElement e : o.getAsJsonArray("features")) {
                F f = new F(e.getAsJsonObject());
                f.index = all.size();
                all.add(f);
                byId.put(f.id, f);
            }
        } catch (Exception e) {
            System.err.println("[overgrove] features.json: " + e);
        }
        load();
    }

    /** Reading anything of this class loads it; this only says so. */
    static void init() {}

    static F get(String id) {
        F f = byId.get(id);
        if (f != null) return f;
        // a missing entry must not crash the game: it is simply off
        JsonObject m = new JsonObject();
        for (String k : new String[] {"name", "about"}) m.addProperty(k, id);
        m.addProperty("id", id);
        m.addProperty("category", "Game");
        m.addProperty("kind", "other");
        m.addProperty("default", false);
        m.addProperty("careful", false);
        m.addProperty("ready", false);
        byId.put(id, f = new F(m));
        return f;
    }

    private static JsonObject resource(String name) throws IOException {
        try (InputStream in = Features.class.getResourceAsStream("/assets/overgrove/" + name)) {
            if (in == null) throw new IOException(name + " is missing");
            return JsonParser.parseReader(new InputStreamReader(in, StandardCharsets.UTF_8)).getAsJsonObject();
        }
    }

    private static FileTime stamp() {
        try {
            Path p = Overgrove.file(FILE);
            return new FileTime(Files.getLastModifiedTime(p).toMillis(), Files.size(p));
        } catch (Exception e) {
            return null;
        }
    }

    private static void load() {
        read = stamp();
        JsonObject o = Overgrove.read(FILE, 1 << 20);
        // a file we cannot read is set aside before it would be written over
        if (o == null && read != null) {
            try {
                Files.copy(Overgrove.file(FILE), Overgrove.file(FILE + ".bad"), StandardCopyOption.REPLACE_EXISTING);
            } catch (Exception e) {
                System.err.println("[overgrove] could not keep the old settings: " + e);
            }
        }
        config = new Config(o);
        if (profile != null && !config.profiles().contains(profile)) profile = null;
        refresh();
    }

    /** Takes over what the launcher wrote while the game was running. */
    static void reload() {
        if (!changed && !Objects.equals(stamp(), read)) load();
    }

    static void save() {
        if (!changed) return;
        Overgrove.write(FILE, config.root);
        read = stamp();
        changed = false;
    }

    static void touched() {
        changed = true;
        refresh();
    }

    static JsonElement value(F f, String key) {
        return config.get(f.global ? null : profile, f.id, key);
    }

    static boolean flag(F f, String key, boolean def) {
        JsonElement v = value(f, key);
        return v != null && v.isJsonPrimitive() && v.getAsJsonPrimitive().isBoolean() ? v.getAsBoolean() : def;
    }

    static float number(F f, String key, float def, float min, float max) {
        JsonElement v = value(f, key);
        if (v == null || !v.isJsonPrimitive() || !v.getAsJsonPrimitive().isNumber()) return def;
        float n = v.getAsFloat();
        return n >= min && n <= max ? n : n > max ? max : min;
    }

    static void set(F f, String key, Object v) {
        JsonElement e = v instanceof Boolean b ? new JsonPrimitive(b) : v instanceof Number n ? new JsonPrimitive(n) : new JsonPrimitive(v.toString());
        config.set(f.global ? null : profile, f.id, key, e);
        // switching a broken feature on again gives it another try
        if (key.equals("on")) f.broken = false;
        touched();
    }

    static String text(String key, String def) {
        return config.root.get(key) instanceof JsonPrimitive p ? p.getAsString() : def;
    }

    static void put(String key, String v) {
        config.root.addProperty(key, v);
        touched();
    }

    private static int colour(JsonElement v) {
        try {
            if (v != null) return 0xFF000000 | Integer.parseInt(v.getAsString().replace("#", ""), 16);
        } catch (Exception e) {
            // not a colour: the theme's is used
        }
        return 0;
    }

    static void refresh() {
        version++;
        for (F f : all) {
            f.userOn = flag(f, "on", f.def);
            f.ruleOff = entry != null && entry.off().contains(f.id);
            f.carefulOff = Rules.careful(f.careful, server, entry, config.allowed(server, f.id));
            f.on = f.ready && f.userOn && !f.ruleOff && !f.carefulOff && !f.broken && !(Safe.active() && Safe.holds(f));
            float dx = f.meta.has("x") ? f.meta.get("x").getAsFloat() : 0, dy = f.meta.has("y") ? f.meta.get("y").getAsFloat() : 0;
            f.x = number(f, "x", dx, 0, 1);
            f.y = number(f, "y", dy, 0, 1);
            f.size = number(f, "size", 1, 0.5f, 3);
            f.back = flag(f, "back", f.backDefault());
            f.opacity = number(f, "opacity", 0.7f, 0, 1);
            f.shadow = flag(f, "shadow", true);
            f.color = colour(value(f, "color"));
        }
        bigText = get("big-text").on;
        lessMotion = get("less-motion").on;
        streamer = get("streamer").on;
        Brand.startup = get("startup-screen").on;
        Brand.watermark = get("watermark").on;
        Ui.theme(text("theme", "grove"));
        Extras.refresh();
    }

    static void fail(F f, Throwable why) {
        System.err.println("[overgrove] " + f.id + " was switched off: " + why);
        f.broken = true;
        f.on = false;
    }

    // ---- servers ----

    private static List<Rules.Entry> rules() {
        try {
            JsonObject own = Overgrove.read("overgrove-rules.json", 1 << 20);
            if (own != null) return Rules.parse(own);
        } catch (Exception e) {
            System.err.println("[overgrove] overgrove-rules.json: " + e);
        }
        try {
            return Rules.parse(resource("rules.json"));
        } catch (Exception e) {
            System.err.println("[overgrove] rules.json: " + e);
            return List.of();
        }
    }

    /** Called when the player comes to another server, or leaves (null). Returns the line to show, if any. */
    static String join(String host) {
        save();
        server = host;
        entry = host == null ? null : Rules.find(rules(), host, null);
        profile = config.profileFor(host);
        refresh();
        return said();
    }

    /** The server's brand name has arrived: entries that name it count from now. Returns the line to show, if any. */
    static String brand(String brand) {
        if (server == null) return null;
        Rules.Entry now = Rules.find(rules(), server, brand);
        if (now == null || entry != null && entry.off().containsAll(now.off())) return null;
        entry = now;
        refresh();
        return said();
    }

    private static String said() {
        if (entry == null) return null;
        List<String> off = new ArrayList<>();
        for (F f : all) if (f.ready && f.ruleOff && f.userOn) off.add(f.name);
        return off.isEmpty() ? null : T.t("Overgrove turned off here: %s. %s", String.join(", ", off), entry.why());
    }
}
