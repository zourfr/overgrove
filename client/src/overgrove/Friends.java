package overgrove;

import com.google.gson.*;
import com.mojang.blaze3d.platform.InputConstants;
import java.nio.file.Files;
import java.util.*;
import java.util.regex.Pattern;
import net.minecraft.SharedConstants;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.ConnectScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.client.gui.screens.multiplayer.JoinMultiplayerScreen;
import net.minecraft.client.input.CharacterEvent;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.multiplayer.resolver.ServerAddress;
import net.minecraft.network.chat.Component;

/**
 * Friends and game invites. The game never goes online for them: the launcher writes what there is into one file and
 * does what the player asked for, which is written into another. Anything on the PC can write either, so all of it is
 * checked and nothing from it is ever run or opened.
 */
final class Friends extends Screen {
    private static final Features.F list = Features.get("friends-list"), invites = Features.get("game-invites");
    private static final String FROM = "overgrove-friends.json", TO = "overgrove-requests.json";
    private static final Pattern ID = Pattern.compile("[A-Za-z0-9]{1,40}"), CODE = Pattern.compile("[A-Z0-9]{10}"),
        ADDRESS = Pattern.compile("[A-Za-z0-9.-]{1,199}(:[0-9]{1,5})?"), VERSION = Pattern.compile("[A-Za-z0-9._+ -]{1,39}");

    record Pal(String id, String name, boolean online, String playing) {}

    record Invite(String id, String name, String address, String mc, int mods) {}

    private static final List<Pal> friends = new ArrayList<>(), asks = new ArrayList<>();
    private static final List<Invite> got = new ArrayList<>();
    private static String code = "", status = "";
    private static long at, readAt, sentAt, done = -1;
    private static boolean on, ready;
    private static final List<JsonObject> waiting = new ArrayList<>();
    private static final Set<String> told = new HashSet<>();

    // ---- the files ----

    static void tick(Minecraft mc) {
        if (!list.on && !invites.on) return;
        long now = System.currentTimeMillis();
        if (now - readAt < 1000) return;
        readAt = now;
        try {
            read();
            if (!waiting.isEmpty()) {
                if (!Files.exists(Overgrove.file(TO))) waiting.clear();
                else if (now - sentAt > 10_000) status = T.t("The launcher isn't answering. Is it closed?");
            }
            tell(mc);
        } catch (Exception e) {
            fail(e);
        }
    }

    private static void fail(Exception e) {
        if (list.on) Features.fail(list, e);
        if (invites.on) Features.fail(invites, e);
    }

    private static String text(JsonObject o, String key, int max) {
        return o.get(key) instanceof JsonPrimitive p ? Overgrove.clean(p.getAsString(), max) : "";
    }

    private static String match(JsonObject o, String key, Pattern as) {
        String s = o.get(key) instanceof JsonPrimitive p ? p.getAsString() : "";
        return as.matcher(s).matches() ? s : "";
    }

    private static List<JsonObject> objects(JsonObject o, String key, int max) {
        List<JsonObject> out = new ArrayList<>();
        if (o.get(key) instanceof JsonArray a) {
            for (JsonElement e : a) {
                if (out.size() >= max) break;
                if (e instanceof JsonObject j) out.add(j);
            }
        }
        return out;
    }

    private static boolean yes(JsonObject o, String key) {
        return o.get(key) instanceof JsonPrimitive p && p.isBoolean() && p.getAsBoolean();
    }

    private static void read() {
        friends.clear();
        asks.clear();
        got.clear();
        at = 0;
        JsonObject o = Overgrove.read(FROM, 65536);
        if (o == null) return;
        try {
            at = o.get("at").getAsLong();
            on = yes(o, "on");
            ready = yes(o, "ready");
            code = match(o, "code", CODE);
            for (JsonObject f : objects(o, "friends", 100)) {
                String id = match(f, "id", ID), name = text(f, "name", 24);
                if (!id.isEmpty() && !name.isEmpty()) friends.add(new Pal(id, name, yes(f, "online"), text(f, "playing", 40)));
            }
            for (JsonObject f : objects(o, "asks", 20)) {
                String id = match(f, "id", ID), name = text(f, "name", 24);
                if (!id.isEmpty() && !name.isEmpty()) asks.add(new Pal(id, name, false, ""));
            }
            for (JsonObject f : objects(o, "invites", 10)) {
                String id = match(f, "id", ID), name = text(f, "name", 24), to = match(f, "address", ADDRESS), mc = match(f, "mc", VERSION);
                if (id.isEmpty() || name.isEmpty() || mc.isEmpty() || to.isEmpty() || !ServerAddress.isValidAddress(to)) continue;
                int mods = f.get("mods") instanceof JsonPrimitive p && p.isNumber() ? Math.clamp(p.getAsInt(), 0, 999) : 0;
                got.add(new Invite(id, name, to, mc, mods));
            }
            if (o.get("done") instanceof JsonObject d) {
                long n = d.get("n").getAsLong();
                // one left from before this game started says nothing
                if (done != n && (done != -1 || sentAt != 0)) status = words(text(d, "do", 10), text(d, "error", 20));
                done = n;
            } else if (done == -1) {
                done = 0;
            }
        } catch (Exception e) {
            // a file we cannot make sense of is the same as none
            friends.clear();
            asks.clear();
            got.clear();
            at = 0;
        }
    }

    private static String words(String what, String error) {
        return switch (error) {
            case "" -> switch (what) {
                case "add" -> T.t("Request sent. You are friends once both of you said yes.");
                case "yes" -> T.t("You are now friends.");
                case "invite" -> T.t("Invite sent. It can take a minute or two to show up.");
                default -> T.t("Done.");
            };
            case "no code" -> T.t("Nobody has that friend code.");
            case "self" -> T.t("That is your own code.");
            case "full" -> T.t("One of you has too many friends or open requests.");
            case "slow" -> T.t("That was a lot at once. Try again in a minute.");
            case "unknown" -> T.t("That friend isn't there any more.");
            case "net" -> T.t("The launcher couldn't reach the friends service.");
            case "closed" -> T.t("No address to invite to. Open your world to friends with e4mc first.");
            default -> T.t("That didn't work.");
        };
    }

    private static boolean closed() {
        return System.currentTimeMillis() / 1000 - at > 30;
    }

    /** Why nothing can be done right now, or null. */
    private static String blocked() {
        if (closed()) return T.t("The Overgrove launcher is closed. Open it to use friends.");
        if (!on) return T.t("Turn on friends in the launcher, under Play with friends.");
        if (!ready) return T.t("The launcher is looking for your friends.");
        return null;
    }

    private static void ask(String what, String key, String value, String address) {
        if (!Files.exists(Overgrove.file(TO))) waiting.clear();
        if (waiting.size() >= 10) return;
        JsonObject r = new JsonObject();
        r.addProperty("do", what);
        r.addProperty(key, value);
        if (address != null) r.addProperty("address", address);
        waiting.add(r);
        JsonObject o = new JsonObject();
        o.addProperty("at", System.currentTimeMillis() / 1000);
        JsonArray a = new JsonArray();
        waiting.forEach(a::add);
        o.add("requests", a);
        Overgrove.write(TO, o);
        sentAt = System.currentTimeMillis();
        status = T.t("Sending...");
    }

    private static void invite(Minecraft mc, Pal p) {
        String address = null;
        var own = mc.getSingleplayerServer();
        if (own != null) {
            if (!own.isPublished()) {
                status = T.t("Open your world to friends first: press Escape, then Open to LAN.");
                return;
            }
        } else if (mc.level != null && mc.getCurrentServer() != null) {
            address = mc.getCurrentServer().ip;
        }
        ask("invite", "id", p.id, address);
    }

    private static String shown(String name) {
        return Features.streamer ? T.t("A friend") : name;
    }

    /** One chat line for each new invite or request, once the player is in a world. */
    private static void tell(Minecraft mc) {
        if (mc.player == null) return;
        if (told.size() > 200) told.clear();
        String key = Overgrove.FRIENDS_KEY.getTranslatedKeyMessage().getString();
        if (invites.on) for (Invite i : got) {
            if (told.add("i " + i.id + " " + i.address)) Overgrove.say(mc, T.t("%s invites you to play. Press %s to answer.", shown(i.name), key));
        }
        if (list.on) for (Pal p : asks) {
            if (told.add("a " + p.id)) Overgrove.say(mc, T.t("%s wants to be your friend. Press %s to answer.", shown(p.name), key));
        }
    }

    private static void join(Invite i) {
        Minecraft mc = Minecraft.getInstance();
        ask("drop", "id", i.id, null);
        if (mc.level != null) mc.disconnectFromWorld(ClientLevel.DEFAULT_QUIT_MESSAGE);
        ServerData data = new ServerData(i.name, i.address, ServerData.Type.OTHER);
        ConnectScreen.startConnecting(new JoinMultiplayerScreen(new TitleScreen()), mc, ServerAddress.parseString(i.address), data, false, null);
    }

    // ---- the screen ----

    static void open(Screen back) {
        if (!list.on && !invites.on) return;
        readAt = 0;
        status = "";
        Minecraft mc = Minecraft.getInstance();
        tick(mc);
        mc.gui.setScreen(new Friends(back));
    }

    private record Hit(float x, float y, float w, float h, Runnable run) {}

    private final Screen back;
    private final List<Hit> hits = new ArrayList<>();
    private String typed = "", sure = "";
    private int scroll, tall, view;

    private Friends(Screen back) {
        super(Component.literal("Friends"));
        this.back = back;
    }

    @Override
    public void extractBackground(GuiGraphicsExtractor g) {
        if (minecraft.level == null) extractPanorama(g);
        if (Background.themed() || Background.blur) extractBlurredBackground(g);
        g.fill(0, 0, width, height, Background.themed() ? 0x73080B14 : Palette.VEIL);
    }

    @Override
    public boolean isPauseScreen() {
        return false;
    }

    /** A button ending at right; returns its left edge. */
    private float button(String label, float right, float y, boolean main, Runnable run) {
        float tw = Draw.width(label, 14, true), w = Math.max(72, (float) Math.ceil(tw) + 28), x = right - w;
        double mx = Draw.mouseX(), my = Draw.mouseY();
        boolean live = run != null, hover = live && mx >= x && mx < right && my >= y && my < y + 32;
        Draw.saw("button", label, x, y, w, 32, y + 16);
        Draw.box(x, y, w, 32, 12, main && live ? Ui.theme.accent() : hover ? Ui.theme.off() : Ui.theme.hover());
        Draw.mid(label, x + (w - tw) / 2, y + 16, 14, true, !live ? Ui.theme.muted() : main ? Ui.theme.onAccent() : Ui.theme.text());
        // a row scrolled out of sight takes no click
        if (live && y + 16 > Draw.clipTop && y + 16 < Draw.clipBottom) hits.add(new Hit(x, y, w, 32, run));
        return x;
    }

    private void row(String name, String sub, float x, float y, float right) {
        Draw.fit(name, x, y + 4, right - x - 8, 15, true, Ui.theme.text());
        Draw.fit(sub, x, y + 26, right - x - 8, 13, false, Ui.theme.muted());
    }

    @Override
    public void extractRenderState(GuiGraphicsExtractor graphics) {
        Draw.begin(graphics);
        try {
            if (Draw.seen != null) Draw.seen.clear();
            hits.clear();
            String why = blocked();
            int count = (invites.on ? got.size() : 0) + (list.on ? asks.size() : 0) + friends.size();
            // the panel ends after a whole row
            float top = 88 + (list.on ? 80 : 0), room = Math.min(540, Draw.height() - 32) - top - 16;
            float body = 48 * Math.max(1, Math.min(count, (int) (room / 48)));
            float w = 480, h = why != null ? 150 : top + body + 16, x = Math.round((Draw.width() - w) / 2), y = Math.round((Draw.height() - h) / 2);
            float left = x + 24, right = x + w - 24, cy = y + 64;
            Background.panel(x, y, w, h, false);
            Draw.icon("friends", left, y + 22, 24, Ui.theme.accent());
            Draw.mid(T.t("Friends"), left + 34, y + 34, 22, true, Ui.theme.text());
            button(T.t("Done"), right, y + 18, false, this::onClose);
            if (why != null) {
                Draw.wrap(why, left, cy, right - left, 15, 3, Ui.theme.text());
                return;
            }
            if (list.on) {
                String mine = code.isEmpty() ? "" : code.substring(0, 5) + "-" + code.substring(5);
                Draw.mid(Features.streamer ? T.t("Your code is hidden in streamer mode") : T.t("Your friend code: %s", mine), left, cy + 16, 15, false, Ui.theme.text());
                button(T.t("Copy"), right, cy, false, () -> {
                    minecraft.keyboardHandler.setClipboard(mine);
                    status = T.t("Code copied.");
                });
                cy += 40;
                float end = button(T.t("Add"), right, cy, true, typed.isBlank() ? null : this::add) - 8;
                Draw.box(left, cy, end - left, 32, 12, Ui.theme.sunk());
                Draw.mid(typed.isEmpty() ? T.t("Type a friend's code") : typed + "|", left + 12, cy + 16, 14, false, typed.isEmpty() ? Ui.theme.muted() : Ui.theme.text());
                cy += 40;
            }
            Draw.fit(status, left, cy, right - left, 13, false, Ui.theme.accent());
            cy += 24;
            view = (int) body;
            Draw.clipTop = cy;
            Draw.clipBottom = cy + view;
            graphics.enableScissor(Draw.px(left), Draw.px(cy), Draw.px(right), Draw.px(cy + view));
            try {
                rows(left, cy - scroll, right, cy - scroll);
            } finally {
                graphics.disableScissor();
                Draw.clipTop = 0;
                Draw.clipBottom = 100000;
            }
        } catch (Exception e) {
            fail(e);
            onClose();
        } finally {
            Draw.end();
        }
    }

    private void rows(float left, float y, float right, float from) {
        String version = SharedConstants.getCurrentVersion().name();
        if (invites.on) for (Invite i : got) {
            float end = button(T.t("Not now"), right, y + 6, false, () -> ask("drop", "id", i.id, null)) - 8;
            boolean fits = i.mc.equals(version);
            if (fits) end = button(T.t("Join"), end, y + 6, true, () -> join(i)) - 8;
            String sub = !fits ? T.t("Invites you. Needs Minecraft %s.", i.mc) : i.mods > 0 ? T.t("Invites you to play. Uses %d mods.", i.mods) : T.t("Invites you to play");
            row(shown(i.name), sub, left, y, end);
            y += 48;
        }
        if (list.on) for (Pal p : asks) {
            float end = button(T.t("Decline"), right, y + 6, false, () -> ask("remove", "id", p.id, null)) - 8;
            end = button(T.t("Accept"), end, y + 6, true, () -> ask("yes", "id", p.id, null)) - 8;
            row(shown(p.name), T.t("Wants to be your friend"), left, y, end);
            y += 48;
        }
        for (Pal p : friends) {
            float end = right;
            // two presses to remove
            if (list.on) end = button(sure.equals(p.id) ? T.t("Really remove?") : T.t("Remove"), end, y + 6, false, () -> {
                if (sure.equals(p.id)) ask("remove", "id", p.id, null);
                sure = sure.equals(p.id) ? "" : p.id;
            }) - 8;
            if (invites.on && p.online) end = button(T.t("Invite"), end, y + 6, true, () -> invite(minecraft, p)) - 8;
            String sub = !p.online ? T.t("Offline") : p.playing.isEmpty() ? T.t("Online") : T.t("Playing %s", p.playing);
            row(shown(p.name), sub, left, y, end);
            y += 48;
        }
        tall = (int) (y - from);
        if (tall == 0) Draw.wrap(T.t("No friends here yet. Send someone your code, or add theirs."), left, y + 4, right - left, 14, 3, Ui.theme.muted());
        scroll = Math.clamp(scroll, 0, Math.max(0, tall - view));
    }

    private void add() {
        String want = typed.replace("-", "").replace(" ", "").toUpperCase(Locale.ROOT);
        if (!CODE.matcher(want).matches()) {
            status = T.t("A friend code has 10 letters and numbers.");
            return;
        }
        ask("add", "code", want, null);
        typed = "";
    }

    private void type(String s) {
        for (char c : s.toCharArray()) if (typed.length() < 12 && (c < 128 && Character.isLetterOrDigit(c) || c == '-')) typed += Character.toUpperCase(c);
    }

    @Override
    public boolean charTyped(CharacterEvent e) {
        if (!list.on) return false;
        type(e.codepointAsString());
        return true;
    }

    @Override
    public boolean keyPressed(KeyEvent e) {
        if (list.on && e.isPaste()) {
            type(minecraft.keyboardHandler.getClipboard().trim());
            return true;
        }
        if (e.key() == InputConstants.KEY_BACKSPACE && !typed.isEmpty()) {
            typed = typed.substring(0, typed.length() - 1);
            return true;
        }
        if (e.key() == InputConstants.KEY_RETURN && !typed.isEmpty() && blocked() == null) {
            add();
            return true;
        }
        return super.keyPressed(e);
    }

    @Override
    public boolean mouseClicked(MouseButtonEvent e, boolean again) {
        if (e.button() != InputConstants.MOUSE_BUTTON_LEFT) return false;
        double x = e.x() * Draw.guiScale() / Draw.u, y = e.y() * Draw.guiScale() / Draw.u;
        for (Hit hit : hits) {
            if (x >= hit.x && x < hit.x + hit.w && y >= hit.y && y < hit.y + hit.h) {
                hit.run.run();
                break;
            }
        }
        return true;
    }

    @Override
    public boolean mouseScrolled(double x, double y, double sx, double sy) {
        scroll = Math.clamp(scroll - (int) (sy * 48), 0, Math.max(0, tall - view));
        return true;
    }

    @Override
    public void onClose() {
        minecraft.gui.setScreen(back);
    }
}
