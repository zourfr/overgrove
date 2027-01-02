package overgrove;

import java.nio.file.Files;
import java.nio.file.Path;
import java.time.LocalDate;
import java.util.*;
import net.minecraft.SharedConstants;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.AbstractButton;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.components.PlayerFaceExtractor;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.narration.NarrationElementOutput;
import net.minecraft.client.gui.screens.ConnectScreen;
import net.minecraft.client.gui.screens.PauseScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.client.input.InputWithModifiers;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.multiplayer.ServerList;
import net.minecraft.client.multiplayer.resolver.ServerAddress;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.contents.TranslatableContents;
import net.minecraft.world.entity.player.PlayerSkin;
import overgrove.mixin.ScreenInvoker;

/**
 * Our title screen and pause menu: one panel on the left, laid out as at 1280x720. Minecraft's own screen stays, with its
 * buttons hidden; ours press them, so that everything they guard (demo, disabled multiplayer, leaving a world) happens
 * as before.
 */
public final class Menus {
    private static final int PICTURE = 0, MAIN = 1, ROW = 2, ICON = 3, LEAVE = 4, LINK = 5;
    /** The panel, and the two edges everything in it starts and ends at. */
    private static final float PANEL = 24, WIDE = 392, LEFT = 48, RIGHT = 392;

    /** Where things were drawn, for the layout check of the test mod: name, parent, role, x, y, w, h, size, cap middle. */
    public static final List<Object[]> drawn = Boolean.getBoolean("og.layout") ? new ArrayList<>() : null;

    private static Screen screen;
    private static final List<Item> items = new ArrayList<>(), extras = new ArrayList<>();
    private static long shownAt;
    private static boolean introDone, broken, covered;
    private static java.util.function.Supplier<PlayerSkin> skin;
    private static long joined;
    private static Still picture, panorama;
    private static float swayX, swayY;

    /** Set while the startup flight still covers the menu. */
    public static void covering(boolean yes) {
        covered = yes;
    }

    private static void mark(String name, String parent, String role, float x, float y, float w, float h, float size, float middle) {
        if (drawn != null) drawn.add(new Object[] {name, parent, role, x, y, w, h, size, middle});
    }

    /** A color at a part of its own alpha. */
    private static int soft(int color, float a) {
        return Ui.alpha(color, (color >>> 24) / 255f * a);
    }

    /** Text from x (or up to it, when to the right) with the middle of its capitals at cy. */
    private static void write(String name, String parent, String role, String s, float x, float cy, float w, float size, int weight, int color, boolean toLeft) {
        var font = Draw.font(weight, size);
        while (s.length() > 1 && font.width(s) / Draw.u > w) s = s.substring(0, s.length() - (s.endsWith("\u2026") ? 2 : 1)) + "\u2026";
        float wide = font.width(s) / Draw.u;
        if (toLeft) x -= wide;
        Draw.mid(s, x, cy, size, weight, color);
        mark(name, parent, role, x, cy - size * 0.364f, wide, size * 0.727f, size, cy);
    }

    /** One of our buttons; a real widget, so the keyboard and the narrator work as everywhere. */
    private static final class Item extends AbstractButton {
        final int kind;
        final String label, sub, glyph, right;
        final AbstractButton original;
        private final Runnable run;
        float ux, uy, uw, uh;
        private float hover;
        private long last, pressedAt;

        Item(int kind, String label, String sub, String glyph, String right, AbstractButton original, Runnable run) {
            super(0, 0, 1, 1, Component.literal(sub == null || sub.isEmpty() ? label : label + ", " + sub));
            this.kind = kind;
            this.label = label;
            this.sub = sub;
            this.glyph = glyph;
            this.right = right;
            this.original = original;
            this.run = run;
        }

        void place(float x, float y, float w, float h) {
            ux = x;
            uy = y;
            uw = w;
            uh = h;
            float k = Draw.u / Draw.guiScale();
            setRectangle(Math.round(w * k), Math.round(h * k), Math.round(x * k), Math.round(y * k));
        }

        @Override
        public void onPress(InputWithModifiers input) {
            pressedAt = System.nanoTime();
            if (run != null) run.run();
            else original.onPress(input);
        }

        @Override
        protected void extractContents(GuiGraphicsExtractor g) {
            Draw.scene = true;
            Draw.begin(g);
            try {
                long now = System.nanoTime();
                float to = active && (isHovered() || isFocused()) ? 1 : 0, by = Ui.motion() ? Math.min(1, (now - last) / 200e6f) : 1;
                last = now;
                hover = to > hover ? Math.min(to, hover + by) : Math.max(to, hover - by);
                float in = intro(kind == PICTURE ? 60 : 0), x = ux + (kind == LINK ? 0 : -16 * (1 - in));
                Ui.fade = in;
                if (now - pressedAt < 100_000_000L) {
                    float mx = Draw.px(x + uw / 2), my = Draw.px(uy + uh / 2);
                    g.pose().translate(mx, my);
                    g.pose().scale(0.97f);
                    g.pose().translate(-mx, -my);
                }
                float cy = uy + uh / 2, eased = 1 - (1 - hover) * (1 - hover);
                int text = active ? Ui.theme.text() : Ui.alpha(Ui.theme.muted(), 0.5f);
                String id = kind + ":" + label;
                mark(id, "panel", kind == LINK ? "free" : "button" + kind, ux, uy, uw, uh, 0, cy);
                switch (kind) {
                    case PICTURE -> card(g, x, id, eased);
                    case MAIN -> {
                        if (isFocused()) Draw.leaf(x - 3, uy - 3, uw + 6, uh + 6, 25, 11, 0xFFFFFFFF);
                        Draw.leaf(x, uy, uw, uh, 22, 8, Draw.mix(Ui.theme.accent(), 0xFFFFFFFF, eased * 0.25f));
                        float wide = Draw.width(label, 16, true) + 28, from = x + (uw - wide) / 2;
                        Draw.icon(glyph, from, cy - 10, 20, Ui.theme.onAccent());
                        write(id + ".text", id, "row", label, from + 28, cy, uw - 60, 16, Fonts.SEMIBOLD, Ui.theme.onAccent(), false);
                    }
                    case ROW, LEAVE -> {
                        ring(x, cy);
                        if (hover > 0) Draw.box(x, uy, uw, uh, 12, soft(Ui.theme.sunk(), eased));
                        int colour = kind == LEAVE && hover > 0.5f ? 0xFFFF9A8F : text;
                        Draw.icon(glyph, x + 12, cy - 10, 20, colour);
                        mark(id + ".icon", id, "icon", ux + 12, cy - 10, 20, 20, 0, cy);
                        write(id + ".text", id, "row", label, x + 48, cy, uw - 110, 16, Fonts.MEDIUM, hover > 0.5f && kind != LEAVE ? 0xFFFFFFFF : colour, false);
                        if (right != null) write(id + ".right", id, "soft", right, x + uw - 12, cy, 60, 13, Fonts.REGULAR, Ui.theme.muted(), true);
                    }
                    case ICON -> {
                        ring(x, cy);
                        if (hover > 0) Draw.box(x, uy, uw, uh, 12, soft(Ui.theme.sunk(), eased));
                        Draw.icon(glyph, x + uw / 2 - 10, cy - 10, 20, text);
                        mark(id + ".icon", id, "icon", ux + uw / 2 - 10, cy - 10, 20, 20, 0, cy);
                    }
                    default -> {
                        // one real pixel of shadow keeps it readable on a bright sky
                        int white = isHovered() || isFocused() ? 0xFFFFFFFF : 0xB3FFFFFF;
                        g.pose().translate(1, 1);
                        Draw.mid(label, x, cy, 12, Fonts.FIXED, 0xC0000000);
                        g.pose().translate(-1, -1);
                        write(id + ".text", id, "fine", label, x, cy, uw + 4, 12, Fonts.FIXED, white, false);
                    }
                }
            } finally {
                Ui.fade = 1;
                Draw.end();
                Draw.scene = false;
            }
        }

        private void ring(float x, float cy) {
            if (!isFocused()) return;
            Draw.box(x - 4, uy - 4, uw + 8, uh + 8, 16, Ui.theme.accent());
            Draw.box(x - 2, uy - 2, uw + 4, uh + 4, 14, Ui.theme.solid());
        }

        /** The last world or server as a picture, all of it one button. */
        private void card(GuiGraphicsExtractor g, float x, String id, float eased) {
            int x0 = Draw.px(x), y0 = Draw.px(uy), w = Draw.px(x + uw) - x0, h = Draw.px(uy + uh) - y0, big = Draw.px(72), small = Draw.px(14);
            if (isFocused()) Draw.leaf(x - 3, uy - 3, uw + 6, uh + 6, 75, 17, 0xFFFFFFFF);
            Still shown = picture != null ? picture : panorama;
            int white = Ui.faded(Draw.mix(0xFFE6E6E6, 0xFFFFFFFF, eased));
            if (shown != null) shown.draw(g, x0, y0, w, h, big, small, 0.5f, 0.5f, 1 + 0.05f * eased, white);
            else Draw.leaf(x, uy, uw, uh, 72, 14, Ui.theme.sunk());
            // darker over the lower part, where the words are, row by row so that the shade keeps the shape too
            int low = Math.round(h * 0.55f);
            Still.shape(w, h, big, small, (from, to, xa, xb, cover) -> {
                for (int row = Math.max(from, low); row < to; row++) {
                    int alpha = Math.round(0xD8 * cover * (row - low) / (h - low));
                    g.fill(x0 + xa, y0 + row, x0 + xb, y0 + row + 1, Ui.faded(alpha << 24 | (Background.themed() ? 0x0A0E1A : 0x0E0E0E)));
                }
            });
            float round = x + uw - 16 - 48, top = uy + uh - 16 - 48;
            write(id + ".name", id, "card-name", label, x + 16, uy + uh - 46, uw - 96, 20, Fonts.SEMIBOLD, 0xFFFFFFFF, false);
            if (sub != null) write(id + ".sub", id, "card-sub", sub, x + 16, uy + uh - 22, uw - 96, 13, Fonts.REGULAR, Background.themed() ? 0xFFD5DBEA : Palette.SOFT, false);
            Draw.box(round, top, 48, 48, 24, Draw.mix(Ui.theme.accent(), 0xFFFFFFFF, eased * 0.4f));
            // a triangle looks centred a little right of the middle of its box
            Draw.icon("play", round + 12, top + 12, 24, Ui.theme.onAccent());
            mark(id + ".play", id, "round", round, top, 48, 48, 0, top + 24);
        }

        @Override
        protected void updateWidgetNarration(NarrationElementOutput out) {
            defaultButtonNarrationText(out);
        }
    }

    /** 0 to 1 over 220 ms after the menu first showed. */
    private static float intro(int after) {
        if (introDone || !Ui.motion() || !(screen instanceof TitleScreen)) return 1;
        if (shownAt == 0) return 0;
        float t = Math.clamp(((System.nanoTime() - shownAt) / 1e6f - after) / 220, 0, 1);
        return 1 - (1 - t) * (1 - t) * (1 - t);
    }

    private static Features.F feature() {
        return Features.get("title-screen");
    }

    private static boolean wanted(Screen s) {
        Features.F f = feature();
        if (!f.on || broken) return false;
        return s instanceof TitleScreen ? Features.flag(f, "title", true) : s instanceof PauseScreen p && p.showsPauseMenu() && Features.flag(f, "pause", true);
    }

    public static boolean owns(Screen s) {
        return s == screen && !broken;
    }

    private static String key(AbstractWidget w) {
        return w.getMessage().getContents() instanceof TranslatableContents t ? t.getKey() : "";
    }

    public static void init(Screen s) {
        screen = null;
        items.clear();
        extras.clear();
        List<AbstractButton> vanilla = new ArrayList<>();
        List<AbstractWidget> all = new ArrayList<>();
        try {
            if (!wanted(s)) return;
            for (var c : s.children()) {
                if (c instanceof AbstractWidget w && w.isVisible()) {
                    all.add(w);
                    if (w instanceof AbstractButton b) vanilla.add(b);
                }
            }
            if (s instanceof TitleScreen) {
                title(s, vanilla);
                ready();
            }
            else pause(vanilla);
            if (items.isEmpty()) return;
            ScreenInvoker add = (ScreenInvoker) s;
            for (Item i : items) add.overgrove$add(i);
            for (Item i : extras) {
                add.overgrove$add(i);
                i.setVisible(false);
            }
            for (AbstractWidget w : all) w.setVisible(false);
            screen = s;
            layout();
        } catch (Exception | LinkageError e) {
            fail(e);
            for (AbstractWidget w : all) w.setVisible(true);
        }
    }

    /** The letters of both screens are read now, not when the game is first paused. */
    private static void ready() {
        Draw.scene = true;
        Draw.measure();
        for (float size : new float[] {13, 16, 22}) {
            for (int weight : new int[] {Fonts.REGULAR, Fonts.MEDIUM, Fonts.SEMIBOLD}) Draw.font(weight, size).width("Back to game, Options: 0123456789");
        }
        Draw.scene = false;
    }

    private static void fail(Throwable why) {
        broken = true;
        screen = null;
        Features.fail(feature(), why);
    }

    private static AbstractButton take(List<AbstractButton> list, String... keys) {
        for (String k : keys) {
            for (AbstractButton b : list) {
                if (key(b).equals(k)) {
                    list.remove(b);
                    return b;
                }
            }
        }
        return null;
    }

    private static Item item(int kind, String glyph, String label, String right, AbstractButton original, Runnable run) {
        Item i = new Item(kind, label != null ? label : original.getMessage().getString(), null, glyph, right, original, run);
        if (kind == ICON) i.setTooltip(Tooltip.create(Component.literal(i.label)));
        items.add(i);
        return i;
    }

    private static void card(String label, String sub, AbstractButton original, Runnable run) {
        items.add(new Item(PICTURE, label, sub, "play", null, original, run));
    }

    /** "played 2 hours ago" */
    private static String ago() {
        long at;
        try {
            at = Long.parseLong(Features.text("lastAt", ""));
        } catch (NumberFormatException e) {
            return T.t("played before");
        }
        long minutes = Math.max(0, System.currentTimeMillis() - at) / 60000;
        if (minutes < 2) return T.t("played just now");
        if (minutes < 60) return T.t("played %d minutes ago", minutes);
        if (minutes < 120) return T.t("played an hour ago");
        if (minutes < 60 * 24) return T.t("played %d hours ago", minutes / 60);
        long days = java.time.temporal.ChronoUnit.DAYS.between(java.time.Instant.ofEpochMilli(at).atZone(java.time.ZoneId.systemDefault()).toLocalDate(), LocalDate.now());
        return days <= 1 ? T.t("played yesterday") : T.t("played %d days ago", days);
    }

    private static void title(Screen s, List<AbstractButton> left) {
        Minecraft mc = Minecraft.getInstance();
        AbstractButton worlds = take(left, "menu.singleplayer"), demo = take(left, "menu.playdemo"), reset = take(left, "menu.resetdemo"),
            servers = take(left, "menu.multiplayer"), realms = take(left, "menu.online"), options = take(left, "menu.options"), quit = take(left, "menu.quit"),
            language = take(left, "options.language"), access = take(left, "options.accessibility"), credits = take(left, "title.credits");
        // without the two ways in, this is not a screen we know
        if (options == null || quit == null || worlds == null && demo == null) return;
        String kind = Features.text("lastKind", ""), id = Features.text("lastId", ""), name = Features.text("lastName", "");
        String mode = Features.text("lastMode", "");
        String played = mode.isEmpty() ? ago() : mode + ", " + ago();
        int worldCount = 0;
        // the world played last, by the files, for when we have not seen one ourselves
        String newest = "";
        long newestAt = 0;
        try (var saves = Files.list(mc.gameDirectory.toPath().resolve("saves"))) {
            for (Path p : (Iterable<Path>) saves::iterator) {
                Path level = p.resolve("level.dat");
                if (!Files.isRegularFile(level)) continue;
                worldCount++;
                long at = Files.getLastModifiedTime(level).toMillis();
                if (at > newestAt) {
                    newestAt = at;
                    newest = p.getFileName().toString();
                }
            }
        } catch (Exception e) {
            // no saves folder yet
        }
        ServerList list = new ServerList(mc);
        list.load();
        int serverCount = list.size();
        close();
        panorama = Still.panorama();
        boolean world = kind.equals("world") && mc.getLevelSource().levelExists(id);
        boolean server = kind.equals("server") && servers != null && servers.active;
        if (!world && !server && !newest.isEmpty()) {
            id = name = newest;
            played = T.t("your world");
            world = true;
        }
        if (demo != null) {
            card(demo.getMessage().getString(), "", demo, null);
        } else if (world && worlds.active) {
            String open = id;
            picture(mc, id);
            card(name, played, null, () -> mc.createWorldOpenFlows().openWorld(open, () -> mc.gui.setScreen(s)));
        } else if (server) {
            ServerData known = list.get(id);
            String address = id, called = name;
            picture(mc, "server:" + id);
            card(Features.streamer ? T.t("Last server") : name, ago(), null, () -> {
                ServerData data = known != null ? known : new ServerData(called, address, ServerData.Type.OTHER);
                ConnectScreen.startConnecting(s, mc, ServerAddress.parseString(address), data, false, null);
            });
        } else if (worlds != null && worldCount == 0) {
            card(T.t("Create your first world"), "", null, () -> worlds.onPress(new KeyEvent(com.mojang.blaze3d.platform.InputConstants.KEY_RETURN, 0, 0, false)));
        }
        if (worlds != null) item(ROW, "cube", T.t("Worlds"), worldCount > 0 ? Integer.toString(worldCount) : null, worlds, null);
        if (servers != null) item(ROW, "server", T.t("Servers"), serverCount > 0 ? Integer.toString(serverCount) : null, servers, null);
        if (realms != null) item(ROW, "realms", T.t("Realms"), null, realms, null);
        if (reset != null) item(ROW, "reset", null, null, reset, null);
        item(ROW, "options", T.t("Options"), null, options, null);
        item(ROW, "edit", T.t("Client"), null, null, () -> mc.gui.setScreen(new Settings()));
        if (language != null) item(ICON, "language", null, null, language, null);
        if (access != null) item(ICON, "access", null, null, access, null);
        if (!left.isEmpty()) item(ICON, "more", T.t("More"), null, null, Menus::more);
        item(ICON, "quit", T.t("Quit Game"), null, quit, null);
        if (credits != null) item(LINK, "", null, null, credits, null);
        for (AbstractButton b : left) extras.add(new Item(ROW, b.getMessage().getString(), null, "more", null, b, null));
    }

    private static void more() {
        for (Item i : extras) i.setVisible(!i.isVisible());
    }

    private static void pause(List<AbstractButton> left) {
        Minecraft mc = Minecraft.getInstance();
        AbstractButton back = take(left, "menu.returnToGame"), options = take(left, "menu.options"), leave = take(left, "menu.returnToMenu", "menu.disconnect");
        if (back == null || leave == null) return;
        item(MAIN, "play", null, null, back, null);
        if (options != null) item(ROW, "options", null, null, options, null);
        item(ROW, "edit", T.t("Client"), null, null, () -> mc.gui.setScreen(new Settings()));
        String[][] rows = {{"gui.advancements", "star"}, {"gui.stats", "stats"}, {"menu.shareToLan", "lan"}, {"menu.multiplayer", "server"},
            {"options.worldOptions.button", "globe"}, {"menu.playerReporting", "report"}};
        for (String[] r : rows) {
            AbstractButton b = take(left, r[0]);
            if (b != null) item(ROW, r[1], null, null, b, null);
        }
        item(LEAVE, "quit", null, null, leave, null);
        // links, feedback, friends and what other mods add
        if (!left.isEmpty()) item(ICON, "more", T.t("More"), null, null, Menus::more);
        for (AbstractButton b : left) extras.add(new Item(ROW, b.getMessage().getString(), null, "more", null, b, null));
        remember(mc);
    }

    private static void layout() {
        Draw.scene = true;
        Draw.measure();
        boolean title = screen instanceof TitleScreen;
        float w = Draw.width(), h = Draw.height(), y = title ? 318 : 176;
        int rows = 0;
        for (Item i : items) if (i.kind == ROW) rows++;
        // the same step on both screens, closer only if the list would not fit above the footer's line
        float step = Math.min(60, (620 - y) / Math.max(1, rows)), rowHigh = Math.min(52, step - 4);
        int small = 0, extra = 0;
        for (Item i : items) if (i.kind == ICON) small++;
        float at = RIGHT - small * 36 - Math.max(0, small - 1) * 4;
        for (Item i : items) {
            switch (i.kind) {
                case PICTURE -> i.place(LEFT, 104, RIGHT - LEFT, 194);
                case MAIN -> i.place(LEFT, 104, RIGHT - LEFT, 56);
                case ROW -> {
                    i.place(LEFT, y, RIGHT - LEFT, rowHigh);
                    y += step;
                }
                case ICON -> {
                    // title: in the footer; pause: at the end of the header
                    i.place(title ? at : RIGHT - 36, 638, 36, 36);
                    at += 40;
                }
                case LEAVE -> i.place(LEFT, 632, RIGHT - LEFT - (small > 0 ? 44 : 0), 48);
                default -> {
                    float wide = Draw.font(Fonts.FIXED, 12).width(i.label) / Draw.u;
                    i.place(w - 24 - wide, 24 + 672 - 4 - 14, wide, 16);
                }
            }
        }
        for (Item i : extras) i.place(PANEL + WIDE + 16, (title ? 318 : 176) + extra++ * 52, 280, 48);
        Draw.scene = false;
    }

    public static boolean draw(Screen s, GuiGraphicsExtractor g) {
        if (!owns(s)) return false;
        try {
            Minecraft mc = Minecraft.getInstance();
            ScreenInvoker it = (ScreenInvoker) s;
            boolean title = s instanceof TitleScreen;
            if (title && shownAt == 0 && !covered) shownAt = System.nanoTime();
            if (shownAt != 0 && System.nanoTime() - shownAt > 400_000_000L) introDone = true;
            if (drawn != null) drawn.clear();
            layout();
            if (title) backdrop(mc, it, g);
            if (title && Panorama.blurred()) g.blurBeforeThisStratum();
            else if (!Background.themed() && Background.blur) {
                float x = -16 * (1 - intro(0));
                int left = Draw.px(PANEL + x), top = Draw.px(PANEL);
                Background.blurOnly(left, top, Draw.px(PANEL + x + WIDE) - left, Draw.px(PANEL + 672) - top, Draw.px(22));
                g.blurBeforeThisStratum();
            }
            if (!title) g.fill(0, 0, s.width, s.height, Background.themed() ? 0x40080B14 : 0x40101010);
            Draw.scene = true;
            Draw.begin(g);
            try {
                panel(mc, g, title);
                if (title) season();
            } finally {
                Ui.fade = 1;
                Draw.end();
                Draw.scene = false;
            }
            for (var c : s.children()) {
                if (!(c instanceof AbstractWidget w) || !(c instanceof Item item)) continue;
                // what the hidden button may do can change while the screen is open
                if (item.original != null) w.active = item.original.active;
                w.extractRenderState(g);
            }
            return true;
        } catch (Exception | LinkageError e) {
            Draw.scene = false;
            fail(e);
            return false;
        }
    }

    /** The panorama, moved a little by the mouse, with a few things of the season drifting by. */
    private static void backdrop(Minecraft mc, ScreenInvoker it, GuiGraphicsExtractor g) {
        boolean living = Features.flag(feature(), "living", true) && Ui.motion();
        var window = mc.getWindow();
        float tx = living ? (float) (0.5 - mc.mouseHandler.getScaledXPos(window) / Math.max(1, window.getGuiScaledWidth())) : 0;
        float ty = living ? (float) (0.5 - mc.mouseHandler.getScaledYPos(window) / Math.max(1, window.getGuiScaledHeight())) : 0;
        swayX += (Math.clamp(tx, -0.5f, 0.5f) - swayX) * 0.06f;
        swayY += (Math.clamp(ty, -0.5f, 0.5f) - swayY) * 0.06f;
        var pose = g.pose();
        pose.pushMatrix();
        if (living) {
            int w = g.guiWidth(), h = g.guiHeight();
            pose.translate(w / 2f + swayX * 0.03f * w, h / 2f + swayY * 0.03f * h);
            pose.scale(1.03f);
            pose.translate(-w / 2f, -h / 2f);
        }
        float swing = living ? 25 * (float) Math.sin(System.nanoTime() / 1e9 / 14) : 0;
        ((overgrove.mixin.PanoramaAccessor) mc.gameRenderer.panorama()).overgrove$spin(5 + swing);
        it.overgrove$panorama(g);
        pose.popMatrix();
        if (!living) return;
    }

    /** A few things of the season, beside the panel: snow in winter, petals in spring, leaves in autumn. */
    private static void season() {
        if (!Features.flag(feature(), "living", true) || !Ui.motion()) return;
        int month = LocalDate.now().getMonthValue();
        int colour = month == 12 || month <= 2 ? 0xFFFFFF : month <= 5 ? 0xFFC9E4 : month >= 9 ? 0xD98A3D : 0;
        if (colour == 0) return;
        float wide = Draw.width() - PANEL - WIDE - 12, high = Draw.height();
        float seconds = System.nanoTime() / 1_000_000 % 3_600_000 / 1000f;
        for (int i = 0; i < 24; i++) {
            int kind = i % 3, size = kind == 0 ? 2 : kind == 1 ? 3 : 5;
            float speed = 0.018f + kind * 0.012f;
            float fall = (i * 0.137f + seconds * speed) % 1;
            // falling gathers speed, so more of it is seen near the top
            float y = (float) Math.pow(fall, 1.35) * (high + 10) - 6;
            float side = (i * 0.618f + seconds * 0.004f * (kind + 1) + 0.012f * (float) Math.sin(seconds * 0.6f + i)) % 1;
            int alpha = 89 + i * 37 % 116;
            Draw.box(PANEL + WIDE + 6 + side * wide, y, size, size, size / 2f, alpha << 24 | colour);
        }
    }

    private static void panel(Minecraft mc, GuiGraphicsExtractor g, boolean title) {
        float in = intro(0), x = -16 * (1 - in);
        Ui.fade = in;
        Background.panel(PANEL + x, PANEL, WIDE, 672, true);
        // "More" opens beside the panel, over the sharp picture, so it gets a box of its own
        int open = 0;
        for (Item i : extras) if (i.isVisible()) open++;
        if (open > 0) Draw.box(PANEL + WIDE + 8, (title ? 318 : 176) - 8, 296, open * 52 + 12, 16, Ui.theme.solid());
        // a thin light line just inside the edge
        Draw.fill(PANEL + x + 22, PANEL + 1, WIDE - 44, 1, 0x0FFFFFFF);
        Draw.fill(PANEL + x + 22, PANEL + 670, WIDE - 44, 1, 0x0FFFFFFF);
        Draw.fill(PANEL + x + 1, PANEL + 22, 1, 628, 0x0FFFFFFF);
        Draw.fill(PANEL + x + WIDE - 2, PANEL + 22, 1, 628, 0x0FFFFFFF);
        mark("panel", "window", "panel", PANEL, PANEL, WIDE, 672, 0, 360);
        Draw.fill(LEFT + x, 624, RIGHT - LEFT, 1, 0x14FFFFFF);
        if (title) {
            float wide = Art.logo(g, Draw.px(LEFT + x), Draw.px(66), 32 * Draw.u, Ui.faded(Ui.theme.accent()), Ui.faded(Ui.theme.text())) / Draw.u;
            mark("wordmark", "panel", "head", LEFT + x, 50, wide, 32, 0, 66);
            write("version", "panel", "fine", SharedConstants.getCurrentVersion().name(), RIGHT + x, 66, 80, 12, Fonts.REGULAR, Ui.theme.muted(), true);
            if (skin == null) skin = mc.getSkinManager().createLookup(mc.getGameProfile(), false);
            PlayerFaceExtractor.extractRenderState(g, skin.get(), Draw.px(LEFT + x), Draw.px(640), Draw.px(32));
            mark("head", "panel", "icon", LEFT, 640, 32, 32, 0, 656);
            write("player", "panel", "name", Features.streamer ? T.t("Player") : mc.getUser().getName(), LEFT + x + 42, 656, 140, 14, Fonts.MEDIUM, Ui.theme.text(), false);
            return;
        }
        String where, when;
        if (mc.getSingleplayerServer() != null) where = mc.getSingleplayerServer().getWorldData().getLevelName();
        else if (Features.streamer || mc.getCurrentServer() == null) where = T.t("On a server");
        else where = mc.getCurrentServer().name;
        long minutes = joined == 0 ? 0 : (System.nanoTime() - joined) / 60_000_000_000L;
        var own = mc.getSingleplayerServer();
        if (own != null && mc.player != null) {
            // what the world's statistics say, over all its sessions
            var me = own.getPlayerList().getPlayer(mc.player.getUUID());
            if (me != null) minutes = me.getStats().getValue(net.minecraft.stats.Stats.CUSTOM.get(net.minecraft.stats.Stats.PLAY_TIME)) / 1200;
        }
        String played = minutes < 60 ? minutes + " min" : minutes / 60 + " h " + minutes % 60 + " min";
        long day = mc.level == null ? 0 : mc.level.getOverworldClockTime() / 24000 + 1;
        when = T.t("Day %d, played %s", day, played);
        Art.mark(g, Draw.px(RIGHT - 24), Draw.px(59), Draw.px(24), Ui.faded(Ui.theme.accent()));
        mark("mark", "panel", "icon", RIGHT - 24, 59, 24, 24, 0, 71);
        write("where", "panel", "head", where, LEFT, 58, 290, 22, Fonts.SEMIBOLD, Ui.theme.text(), false);
        write("when", "panel", "card-sub", when, LEFT, 84, 290, 13, Fonts.REGULAR, Ui.theme.muted(), false);
    }

    // ---- the last world or server ----

    private static void close() {
        if (picture != null) picture.close();
        if (panorama != null) panorama.close();
        picture = panorama = null;
    }

    private static Path shot(Minecraft mc, String id) {
        // a folder name is safe as it is; anything else becomes a number
        String name = id.startsWith("server:") || id.contains("/") || id.contains("\\") ? "server-" + Integer.toHexString(id.hashCode()) : id;
        return mc.gameDirectory.toPath().resolve("overgrove/worlds/" + name + ".png");
    }

    /** What was last seen there, as kept by us. Without that the panorama is shown, never an icon. */
    private static void picture(Minecraft mc, String id) {
        picture = Still.of(Still.bytes(shot(mc, id)), false);
    }

    private static Object level;

    /** Remembers when the player came in, and the world or server for the title screen. */
    static void tick(Minecraft mc) {
        if (mc.level == null) {
            if (mc.getConnection() == null) level = null;
            return;
        }
        boolean fresh = level == null;
        level = mc.level;
        if (!fresh) return;
        joined = System.nanoTime();
        try {
            var own = mc.getSingleplayerServer();
            ServerData server = mc.getCurrentServer();
            String kind, id, name;
            if (own != null && !mc.isDemo()) {
                kind = "world";
                id = own.getWorldPath(net.minecraft.world.level.storage.LevelResource.ROOT).toAbsolutePath().normalize().getFileName().toString();
                name = own.getWorldData().getLevelName();
            } else if (own == null && server != null && !server.isRealm() && !server.isLan()) {
                kind = "server";
                id = server.ip;
                name = server.name;
            } else {
                return;
            }
            String mode = mc.gameMode == null || kind.equals("server") ? "" : mc.gameMode.getPlayerMode().getShortDisplayName().getString();
            Features.put("lastKind", kind);
            Features.put("lastId", id);
            Features.put("lastName", name);
            Features.put("lastMode", mode);
            Features.put("lastAt", Long.toString(System.currentTimeMillis()));
            Features.save();
        } catch (Exception e) {
            System.err.println("[overgrove] last played: " + e);
        }
    }

    /** When the game is paused, the world behind it becomes that world's picture. */
    private static void remember(Minecraft mc) {
        String id = Features.text("lastId", "");
        if (id.isEmpty() || mc.isDemo() || !feature().on) return;
        Still.save(shot(mc, Features.text("lastKind", "").equals("server") ? "server:" + id : id));
    }
}
