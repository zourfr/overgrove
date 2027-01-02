package overgrove;

import java.util.*;
import net.minecraft.client.CloudStatus;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.screens.DisconnectedScreen;
import net.minecraft.client.gui.screens.ConnectScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.client.gui.screens.multiplayer.JoinMultiplayerScreen;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.multiplayer.resolver.ServerAddress;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.contents.TranslatableContents;
import net.minecraft.resources.Identifier;
import net.minecraft.server.level.ParticleStatus;
import net.minecraft.server.packs.repository.Pack;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.levelgen.WorldgenRandom;
import overgrove.mixin.ScreenInvoker;

/** The small helpers around the game: hits, the session, slow frames, reconnecting, sounds, places and packs. */
public final class Tools {
    private static final Features.F comboF = Features.get("combo"), summary = Features.get("session-summary"), slow = Features.get("low-fps-helper"),
        again = Features.get("reconnect"), mixer = Features.get("sound-mixer");
    public static boolean hits, session, lowFps, reconnect, soundMixer;

    static void refresh() {
        hits = comboF.on;
        session = summary.on;
        lowFps = slow.on;
        reconnect = again.on;
        soundMixer = mixer.on;
        volumes.clear();
    }

    // ---- hits, kills, blocks ----

    static int combo;
    static long lastHit;
    private static int broken, placed, kills, deaths;
    private static final Map<Integer, Long> struck = new HashMap<>();

    /** The server says that something was hurt, and by whom. */
    public static void damaged(int entity, int cause) {
        Minecraft mc = Minecraft.getInstance();
        if (!hits && !session || mc.player == null || mc.level == null) return;
        if (entity == mc.player.getId()) {
            combo = 0;
        } else if (cause == mc.player.getId() && mc.level.getEntity(entity) instanceof LivingEntity) {
            combo++;
            lastHit = System.nanoTime();
            if (struck.size() > 256) struck.clear();
            struck.put(entity, lastHit);
        }
    }

    public static void died(Entity e) {
        if (!session || e == null) return;
        Long at = struck.remove(e.getId());
        if (at != null && System.nanoTime() - at < 5_000_000_000L) kills++;
    }

    public static void broke() {
        if (session) broken++;
    }

    public static void placed() {
        if (session) placed++;
    }

    // ---- once a tick ----

    private static long joined;
    private static boolean dead;

    static void tick(Minecraft mc) {
        if (mc.level != null) {
            if (joined == 0) {
                joined = System.nanoTime();
                broken = placed = kills = deaths = combo = slowTicks = 0;
                card = null;
                struck.clear();
                dead = false;
            }
            boolean now = mc.player != null && mc.player.isDeadOrDying();
            if (now && !dead) deaths++;
            dead = now;
            // a connection that has held for a while earns its five tries back
            if (tries > 0 && System.nanoTime() - joined > 30_000_000_000L) tries = 0;
        } else if (joined != 0 && mc.getConnection() == null) {
            if (session) left((System.nanoTime() - joined) / 1_000_000_000L);
            joined = 0;
            suggestion = null;
        }
        slow(mc);
        countdown(mc);
    }

    // ---- session summary ----

    private static String[] card;
    private static long cardAt;

    private static void left(long s) {
        card = new String[] {T.t("Your session"), T.t("Played %s", s >= 3600 ? s / 3600 + " h " + s / 60 % 60 + " min" : s / 60 + " min " + s % 60 + " s"),
            T.t("Blocks broken: %d", broken), T.t("Blocks placed: %d", placed), T.t("Kills: %d", kills), T.t("Deaths: %d", deaths), T.t("Click to close")};
        cardAt = System.nanoTime();
    }

    // ---- low FPS ----

    private static int slowTicks;
    private static String suggestion;
    private static boolean dismissed;

    /** What could make the game faster, as it is set now. */
    static List<String> suggestions() {
        var o = Minecraft.getInstance().options;
        List<String> list = new ArrayList<>();
        if (o.renderDistance().get() > 8) list.add(T.t("Lower render distance to 8"));
        if (o.particles().get() != ParticleStatus.MINIMAL) list.add(T.t("Show fewer particles"));
        if (o.cloudStatus().get() != CloudStatus.OFF) list.add(T.t("Turn off clouds"));
        if (o.entityShadows().get()) list.add(T.t("Turn off entity shadows"));
        return list;
    }

    /** Only ever called by a click. */
    static void apply(String what) {
        var o = Minecraft.getInstance().options;
        if (what.equals(T.t("Lower render distance to 8"))) o.renderDistance().set(8);
        else if (what.equals(T.t("Show fewer particles"))) o.particles().set(ParticleStatus.MINIMAL);
        else if (what.equals(T.t("Turn off clouds"))) o.cloudStatus().set(CloudStatus.OFF);
        else o.entityShadows().set(false);
        o.save();
        suggestion = null;
        slowTicks = 0;
    }

    private static void slow(Minecraft mc) {
        if (!lowFps) {
            suggestion = null;
            return;
        }
        if (mc.level == null || mc.gui.screen() != null || dismissed || suggestion != null) return;
        slowTicks = mc.getFps() < Features.number(slow, "fps", 30, 15, 60) ? slowTicks + 1 : 0;
        // ten seconds in a row, not a stutter
        if (slowTicks >= 200) {
            var list = suggestions();
            if (!list.isEmpty()) suggestion = list.getFirst();
            slowTicks = 0;
        }
    }

    // ---- cards ----

    private static final int W = 176;
    private static int cardX, cardH, fpsX, fpsY = -100;

    public static void cards(GuiGraphicsExtractor g) {
        cardH = 0;
        fpsY = -100;
        if (card != null && (!session || System.nanoTime() - cardAt > 20_000_000_000L)) card = null;
        if (card == null && suggestion == null) return;
        var font = Fonts.hud(1);
        Minecraft mc = Minecraft.getInstance();
        int x = g.guiWidth() - W - 4, y = 4;
        if (card != null) {
            cardX = x;
            cardH = 10 + 11 * card.length;
            Ui.round(g, x, y, W, cardH, 5, Ui.alpha(Ui.hud(), 0.94f));
            for (int i = 0; i < card.length; i++) g.text(font, card[i], x + 8, y + 7 + 11 * i, i == 0 ? Ui.theme.accent() : i == card.length - 1 ? Ui.theme.muted() : Ui.theme.text());
            y += cardH + 4;
        }
        if (suggestion != null) {
            fpsX = x;
            fpsY = y;
            Ui.round(g, x, y, W, 48, 5, Ui.alpha(Ui.hud(), 0.94f));
            g.text(font, mc.gui.screen() == null ? T.t("Low FPS. Open chat to click.") : T.t("Low FPS"), x + 8, y + 6, Ui.theme.accent());
            g.text(font, suggestion, x + 8, y + 17, Ui.theme.text());
            Ui.round(g, x + 6, y + 28, 80, 15, 3, Ui.theme.hover());
            Ui.round(g, x + 90, y + 28, 80, 15, 3, Ui.theme.hover());
            g.text(font, T.t("Apply"), x + 46 - font.width(T.t("Apply")) / 2, y + 32, Ui.theme.text());
            g.text(font, T.t("Not now"), x + 130 - font.width(T.t("Not now")) / 2, y + 32, Ui.theme.text());
        }
    }

    /** A left click in screen units; true when a card or the chat tabs took it. */
    public static boolean click(double mx, double my) {
        if (Chat.click(mx, my)) return true;
        if (card != null && mx >= cardX && mx < cardX + W && my >= 4 && my < 4 + cardH) {
            card = null;
            return true;
        }
        if (suggestion != null && mx >= fpsX && mx < fpsX + W && my >= fpsY && my < fpsY + 48) {
            if (my >= fpsY + 28) {
                if (mx < fpsX + 88) apply(suggestion);
                else {
                    dismissed = true;
                    suggestion = null;
                }
            }
            return true;
        }
        return false;
    }

    // ---- reconnect ----

    static final int TRIES = 5;
    private static ServerData last;
    private static boolean refused, ours;
    static int tries;
    private static Screen waiting;
    private static Button join, cancel;
    private static int ticks;

    public static void connecting(ServerData server) {
        last = server;
        refused = false;
        if (!ours) tries = 0;
        ours = false;
    }

    /** The server itself ended the connection: a kick or a ban, unless it only shut down. */
    public static void refused(Component reason) {
        refused = !(reason.getContents() instanceof TranslatableContents t && t.getKey().equals("multiplayer.disconnect.server_shutdown"));
    }

    public static void disconnected(Screen screen) {
        if (!reconnect || last == null || refused) return;
        if (screen != waiting) {
            waiting = screen;
            ticks = 100;
        }
        boolean spent = tries >= TRIES;
        var add = (ScreenInvoker) screen;
        join = add.overgrove$add(Button.builder(Component.literal(""), b -> ticks = 0).bounds(screen.width / 2 - 100, screen.height - 52, 200, 20).build());
        cancel = add.overgrove$add(Button.builder(Component.literal(T.t("Cancel")), b -> {
            ticks = -1;
            join.setVisible(false);
            b.setVisible(false);
        }).bounds(screen.width / 2 - 100, screen.height - 28, 200, 20).build());
        join.active = !spent;
        join.setVisible(ticks >= 0);
        cancel.setVisible(ticks >= 0);
        if (spent) cancel.setVisible(false);
        label();
    }

    private static void label() {
        join.setMessage(Component.literal(tries >= TRIES ? T.t("Stopped after %d tries", TRIES)
            : T.t("Reconnect in %d s (try %d of %d)", (ticks + 19) / 20, tries + 1, TRIES)));
    }

    private static void countdown(Minecraft mc) {
        if (waiting == null) return;
        if (mc.gui.screen() != waiting) {
            waiting = null;
            return;
        }
        if (!reconnect || refused || ticks < 0 || tries >= TRIES) return;
        if (--ticks > 0) {
            if (ticks % 20 == 0) label();
            return;
        }
        waiting = null;
        tries++;
        ours = true;
        ConnectScreen.startConnecting(new JoinMultiplayerScreen(new TitleScreen()), mc, ServerAddress.parseString(last.ip), last, false, null);
    }

    // ---- sounds ----

    static final Deque<String> heard = new ArrayDeque<>();
    private static final Map<Identifier, Float> volumes = new HashMap<>();

    public static void played(Identifier id) {
        if (!soundMixer) return;
        String s = id.toString();
        if (heard.contains(s)) return;
        heard.addFirst(s);
        if (heard.size() > 12) heard.removeLast();
    }

    public static float volume(Identifier id, float volume) {
        if (!soundMixer) return volume;
        Float k = volumes.get(id);
        if (k == null) volumes.put(id, k = Features.number(mixer, "s:" + id, 1, 0, 2));
        return Math.min(1, volume * k);
    }

    // ---- coordinates ----

    static String place() {
        var p = Minecraft.getInstance().player;
        return p == null ? null : p.getBlockX() + " " + p.getBlockY() + " " + p.getBlockZ();
    }

    /** The same spot on the other side of a Nether portal, or null in the End. */
    static String across() {
        Minecraft mc = Minecraft.getInstance();
        if (mc.player == null) return null;
        int x = mc.player.getBlockX(), z = mc.player.getBlockZ();
        if (mc.level.dimension() == Level.OVERWORLD) return T.t("In the Nether: %d %d", Math.floorDiv(x, 8), Math.floorDiv(z, 8));
        if (mc.level.dimension() == Level.NETHER) return T.t("In the Overworld: %d %d", x * 8, z * 8);
        return null;
    }

    /** Slime chunks come from the seed, so only the player's own single-player world can answer. */
    static String slime() {
        Minecraft mc = Minecraft.getInstance();
        var own = mc.getSingleplayerServer();
        if (own == null || mc.player == null || mc.level.dimension() != Level.OVERWORLD) return T.t("Slime chunks: only in your own worlds");
        long seed = own.overworld().getSeed();
        int cx = mc.player.getBlockX() >> 4, cz = mc.player.getBlockZ() >> 4;
        for (int r = 0; r <= 16; r++) {
            for (int dx = -r; dx <= r; dx++) {
                for (int dz = -r; dz <= r; dz++) {
                    if (Math.max(Math.abs(dx), Math.abs(dz)) != r || WorldgenRandom.seedSlimeChunk(cx + dx, cz + dz, seed, 987234911L).nextInt(10) != 0) continue;
                    return r == 0 ? T.t("This is a slime chunk") : T.t("Nearest slime chunk: %d %d", (cx + dx) * 16 + 8, (cz + dz) * 16 + 8);
                }
            }
        }
        return T.t("No slime chunk nearby");
    }

    // ---- resource packs ----

    static List<Pack> packs() {
        List<Pack> list = new ArrayList<>();
        for (Pack p : Minecraft.getInstance().getResourcePackRepository().getAvailablePacks()) if (!p.isRequired() && !p.getId().equals("vanilla")) list.add(p);
        return list;
    }

    static boolean packOn(Pack p) {
        return Minecraft.getInstance().getResourcePackRepository().getSelectedIds().contains(p.getId());
    }

    /** Switches one pack and loads the change; the game remembers it as its own pack screen would. */
    static void flip(Pack p) {
        Minecraft mc = Minecraft.getInstance();
        var repository = mc.getResourcePackRepository();
        if (packOn(p)) repository.removePack(p.getId());
        else repository.addPack(p.getId());
        mc.options.updateResourcePacks(repository);
    }
}
