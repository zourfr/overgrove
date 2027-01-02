package overgrove;

import com.google.gson.*;
import com.mojang.blaze3d.platform.InputConstants;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import net.minecraft.client.Camera;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.Identifier;
import net.minecraft.world.level.storage.LevelResource;
import org.joml.Matrix4f;
import org.joml.Vector4f;

public final class Overgrove {
    public static final int[] COLORS = {0xFFFFC0F5, 0xFF8FD8FF, 0xFF9CEB9C, 0xFFFFD27A, 0xFFFF8F8F, 0xFFF2F0F4};

    public static final KeyMapping.Category CATEGORY = KeyMapping.Category.register(Identifier.fromNamespaceAndPath("overgrove", "overgrove"));
    public static final KeyMapping ZOOM_KEY = key("Overgrove zoom", InputConstants.KEY_C);
    public static final KeyMapping POINT_KEY = key("Overgrove add waypoint", InputConstants.KEY_B);
    public static final KeyMapping MENU_KEY = key("Overgrove settings", InputConstants.KEY_RSHIFT);
    public static final KeyMapping STREAMER_KEY = key("Overgrove streamer mode", InputConstants.KEY_F8);
    public static final KeyMapping FREELOOK_KEY = key("Overgrove freelook", InputConstants.KEY_V);
    public static final KeyMapping WATCH_KEY = key("Overgrove stopwatch", InputConstants.UNKNOWN.getValue());
    public static final KeyMapping FRIENDS_KEY = key("Overgrove friends", InputConstants.KEY_O);
    public static final KeyMapping EMOTE_KEY = key("Overgrove emotes", InputConstants.KEY_R);
    /** The menu key is saved under its old name, so that a player's own choice of key stays; only this is shown. */
    public static String keyLabel(String name) {
        return name.equals("Overgrove settings") ? "Client" : name;
    }

    public static final KeyMapping[] KEYS = {ZOOM_KEY, POINT_KEY, MENU_KEY, STREAMER_KEY, WATCH_KEY, FREELOOK_KEY, FRIENDS_KEY, EMOTE_KEY};

    private static KeyMapping key(String name, int code) {
        return new KeyMapping(name, InputConstants.Type.KEYBOARD, code, CATEGORY);
    }

    static {
        Features.init();
    }

    // ---- files ----

    static Path file(String name) {
        return Minecraft.getInstance().gameDirectory.toPath().resolve("config").resolve(name);
    }

    static JsonObject read(String name, int max) {
        try {
            Path p = file(name);
            if (!Files.isRegularFile(p) || Files.size(p) > max) return null;
            return JsonParser.parseString(Files.readString(p)).getAsJsonObject();
        } catch (Exception | StackOverflowError e) {
            return null;
        }
    }

    static void write(String name, JsonObject o) {
        try {
            Path p = file(name), part = file(name + ".part");
            Files.createDirectories(p.getParent());
            Files.writeString(part, new GsonBuilder().setPrettyPrinting().create().toJson(o), StandardCharsets.UTF_8);
            Files.move(part, p, StandardCopyOption.REPLACE_EXISTING);
        } catch (IOException e) {
            System.err.println("[overgrove] could not save " + name + ": " + e);
        }
    }

    // ---- waypoints ----

    public static final class Point {
        public String name = "";
        public int x, y, z, color;
        public boolean shown = true;
        private int metres = -1;
        private String label = "";

        public String label(int now) {
            if (now != metres) {
                metres = now;
                label = name + "  " + now + " m";
            }
            return label;
        }

        public void rename(String to) {
            name = clean(to, 32);
            metres = -1;
        }
    }

    private static Map<String, List<Point>> points;

    private static Map<String, List<Point>> all() {
        if (points != null) return points;
        points = new LinkedHashMap<>();
        JsonObject o = read("overgrove-waypoints.json", 1 << 20);
        if (o == null) return points;
        for (Map.Entry<String, JsonElement> world : o.entrySet()) {
            try {
                List<Point> list = new ArrayList<>();
                for (JsonElement e : world.getValue().getAsJsonArray()) {
                    JsonObject j = e.getAsJsonObject();
                    Point p = new Point();
                    p.rename(j.get("name").getAsString());
                    p.x = j.get("x").getAsInt();
                    p.y = j.get("y").getAsInt();
                    p.z = j.get("z").getAsInt();
                    p.color = Math.floorMod(j.get("color").getAsInt(), COLORS.length);
                    p.shown = j.get("shown").getAsBoolean();
                    if (list.size() < 200) list.add(p);
                }
                points.put(world.getKey(), list);
            } catch (Exception e) {
                // one broken world does not lose the others
            }
        }
        return points;
    }

    public static void savePoints() {
        JsonObject o = new JsonObject();
        all().forEach((world, list) -> {
            JsonArray a = new JsonArray();
            for (Point p : list) {
                JsonObject j = new JsonObject();
                j.addProperty("name", p.name);
                j.addProperty("x", p.x);
                j.addProperty("y", p.y);
                j.addProperty("z", p.z);
                j.addProperty("color", p.color);
                j.addProperty("shown", p.shown);
                a.add(j);
            }
            if (!a.isEmpty()) o.add(world, a);
        });
        write("overgrove-waypoints.json", o);
    }

    private static Object worldLevel;
    private static String worldKey;

    /** The waypoints of the world and dimension the player is in, or null outside a world. */
    public static List<Point> here() {
        Minecraft mc = Minecraft.getInstance();
        if (mc.level == null) return null;
        if (mc.level != worldLevel) {
            String where;
            if (mc.getSingleplayerServer() != null) {
                where = "world:" + mc.getSingleplayerServer().getWorldPath(LevelResource.ROOT).toAbsolutePath().normalize().getFileName();
            } else {
                ServerData s = mc.getCurrentServer();
                where = "server:" + (s == null ? "other" : s.ip.toLowerCase(Locale.ROOT));
            }
            worldKey = where + "|" + mc.level.dimension().identifier();
            worldLevel = mc.level;
        }
        return all().computeIfAbsent(worldKey, k -> new ArrayList<>());
    }

    // ---- friends ----

    private static final List<String> friends = new ArrayList<>();
    private static long friendsRead, friendsAt;

    static String clean(String s, int max) {
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < s.length() && b.length() < max; i++) {
            char c = s.charAt(i);
            if (c == '\u00a7') i++;
            else if (c >= ' ' && !Character.isISOControl(c) && Character.getType(c) != Character.FORMAT) b.append(c);
        }
        return b.toString();
    }

    static List<String> friends() {
        long now = System.currentTimeMillis();
        if (now - friendsRead >= 5000) {
            friendsRead = now;
            friends.clear();
            friendsAt = 0;
            JsonObject o = read("overgrove-friends.json", 65536);
            try {
                if (o != null) {
                    friendsAt = o.get("at").getAsLong();
                    int seen = 0;
                    for (JsonElement e : o.getAsJsonArray("friends")) {
                        if (++seen > 50) break;
                        JsonObject f = e.getAsJsonObject();
                        if (!f.get("online").getAsBoolean()) continue;
                        String name = clean(f.get("name").getAsString(), 24);
                        JsonElement p = f.get("playing");
                        String playing = p == null || p.isJsonNull() ? "" : clean(p.getAsString(), 32);
                        if (!name.isEmpty() && friends.size() < 10) friends.add(playing.isEmpty() ? name : name + " - " + playing);
                    }
                }
            } catch (Exception e) {
                friends.clear();
            }
        }
        if (now / 1000 - friendsAt > 300) return List.of();
        return friends;
    }

    // ---- zoom ----

    private static final Features.F zoom = Features.get("zoom"), waypoints = Features.get("waypoints"), streamer = Features.get("streamer");
    private static float factor = 1, strength = 3;
    private static long zoomAt;

    public static boolean zooming() {
        Minecraft mc = Minecraft.getInstance();
        return zoom.on && mc.level != null && mc.gui.screen() == null && ZOOM_KEY.isDown();
    }

    /** Called once a frame with the camera's own field of view. */
    public static float zoomed(float fov) {
        long now = System.nanoTime();
        float dt = Math.min((now - zoomAt) / 1e9f, 0.1f);
        zoomAt = now;
        boolean z = zooming();
        if (!z) strength = Features.number(zoom, "strength", 3, 1.5f, 12);
        float target = z ? 1 / strength : 1;
        factor += (target - factor) * (1 - (float) Math.exp(-14 * dt));
        if (Math.abs(target - factor) < 0.001f) factor = target;
        return fov * factor;
    }

    public static float factor() {
        return factor;
    }

    public static void scroll(double by) {
        if (by != 0) strength = Math.clamp(strength * (by > 0 ? 1.2f : 1 / 1.2f), 1.5f, 12);
    }

    private static final Component hidden = Component.literal("Player");
    private static final Features.F potions = Features.get("potions");

    /** What to call other players while streaming, else null. */
    public static Component hiddenName() {
        return Features.streamer ? hidden : null;
    }

    /** Our own list of effects takes the place of Minecraft's icons. */
    public static boolean hidesEffects() {
        return potions.on;
    }

    // ---- keys and servers ----

    private static String address, message, brand;

    public static void tick() {
        Minecraft mc = Minecraft.getInstance();
        // an old world must not be kept in memory after leaving it
        if (mc.level == null) worldLevel = null;
        server(mc);
        Menus.tick(mc);
        Extras.tick(mc);
        Tools.tick(mc);
        Lights.tick(mc);
        Card.tick(mc);
        Friends.tick(mc);
        while (FRIENDS_KEY.consumeClick()) if (mc.gui.screen() == null) Friends.open(null);
        Emotes.tick(mc);
        while (MENU_KEY.consumeClick()) if (mc.gui.screen() == null) mc.gui.setScreen(new Settings());
        while (POINT_KEY.consumeClick()) {
            if (waypoints.on && mc.gui.screen() == null && mc.player != null) mc.gui.setScreen(new NewPoint());
        }
        while (STREAMER_KEY.consumeClick()) {
            Features.set(streamer, "on", !streamer.userOn);
            Features.save();
            if (mc.player != null) say(mc, streamer.on ? T.t("Streamer mode is on") : T.t("Streamer mode is off"));
        }
        while (WATCH_KEY.consumeClick()) Hud.watch();
    }

    public static void clicked(InputConstants.Key key) {
        try {
            Features.F cps = Features.get("cps");
            if (cps.on) Hud.click(key);
        } catch (Exception e) {
            Features.fail(Features.get("cps"), e);
        }
    }

    static void say(Minecraft mc, String s) {
        mc.gui.hud.getChat().addClientSystemMessage(Component.literal("\u00a7d" + s));
    }

    private static void server(Minecraft mc) {
        try {
            // the server keeps counting while the game reconfigures and has no world for a moment
            if (mc.level == null && mc.getConnection() != null) return;
            ServerData s = mc.level == null || mc.getSingleplayerServer() != null ? null : mc.getCurrentServer();
            String now = mc.level == null || mc.getSingleplayerServer() != null ? null : s == null ? "other" : s.ip;
            if (!Objects.equals(now, address)) {
                address = now;
                brand = null;
                message = Features.join(now == null ? null : Rules.host(now));
            }
            // the brand comes a little after the address
            if (address != null && mc.getConnection() != null && mc.getConnection().serverBrand() != null
                && !mc.getConnection().serverBrand().equals(brand)) {
                String more = Features.brand(brand = mc.getConnection().serverBrand());
                if (more != null) message = more;
            }
            if (message != null && mc.player != null) {
                say(mc, message);
                message = null;
            }
        } catch (Exception e) {
            if (!failed) System.err.println("[overgrove] server rules: " + e);
            failed = true;
        }
    }

    // ---- drawing ----

    private static final Matrix4f matrix = new Matrix4f();
    private static final Vector4f clip = new Vector4f();
    private static boolean failed;

    public static void hud(GuiGraphicsExtractor g, boolean hidden) {
        Minecraft mc = Minecraft.getInstance();
        if (hidden || mc.player == null || mc.level == null || mc.debugEntries.isOverlayVisible()
            || mc.gui.screen() instanceof Editor
            // the pause panel covers them, and they would shine through it
            || Menus.owns(mc.gui.screen())) return;
        if (waypoints.on) {
            try {
                markers(g, mc);
            } catch (Exception e) {
                Features.fail(waypoints, e);
            }
        }
        Hud.draw(g, mc, false);
        // over a screen it is drawn by the screen, on top of it
        if (mc.gui.screen() == null) {
            Shot.draw(g);
            Tools.cards(g);
        }
    }

    private static void markers(GuiGraphicsExtractor g, Minecraft mc) {
        List<Point> list = here();
        if (list == null || list.isEmpty()) return;
        Camera camera = mc.gameRenderer.mainCamera();
        camera.getViewRotationProjectionMatrix(matrix);
        var eye = camera.position();
        int w = g.guiWidth(), h = g.guiHeight();
        for (int i = 0; i < list.size(); i++) {
            Point p = list.get(i);
            if (!p.shown) continue;
            float dx = (float) (p.x + 0.5 - eye.x), dy = (float) (p.y + 1 - eye.y), dz = (float) (p.z + 0.5 - eye.z);
            matrix.transform(clip.set(dx, dy, dz, 1));
            float ahead = Math.max(Math.abs(clip.w), 0.001f);
            float nx = clip.x / ahead, ny = clip.y / ahead;
            float out = Math.max(Math.abs(nx), Math.abs(ny));
            if (clip.w <= 0 && out < 0.001f) {
                ny = -1;
                out = 1;
            }
            if (clip.w <= 0 || out > 1) {
                nx /= out;
                ny /= out;
            }
            int sx = Math.clamp(Math.round((nx + 1) / 2 * w), 8, Math.max(8, w - 8));
            int sy = Math.clamp(Math.round((1 - ny) / 2 * h), 8, Math.max(8, h - 20));
            int metres = (int) Math.round(Math.sqrt(dx * dx + dy * dy + dz * dz));
            // a waypoint's name can give away a place or a person
            String label = Features.streamer ? metres + " m" : p.label(metres);
            var font = Fonts.hud(1);
            int tw = font.width(label);
            int tx = Math.clamp(sx - tw / 2, 3, Math.max(3, w - tw - 3));
            Ui.round(g, sx - 3, sy - 3, 6, 6, 2, COLORS[p.color]);
            Ui.round(g, tx - 3, sy + 5, tw + 6, 12, 2, Ui.alpha(Ui.hud(), 0.7f));
            g.text(font, label, tx, sy + 7, Ui.theme.text());
        }
    }
}
