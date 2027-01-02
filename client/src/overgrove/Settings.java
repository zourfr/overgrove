package overgrove;

import com.mojang.blaze3d.platform.InputConstants;
import java.util.*;
import java.util.function.DoubleConsumer;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.options.controls.KeyBindsScreen;
import net.minecraft.client.input.CharacterEvent;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

/** The menu: categories on the left, screen pieces as cards, everything else as a list, settings sliding in on the right. */
public final class Settings extends Screen {
    private record Hit(float x, float y, float w, float h, DoubleConsumer at, boolean slides) {}

    private static final String[] MORE = {"Waypoints", "Profiles", "Themes", "Keys"};
    private static final String[] MORE_ICONS = {"pin", "user", "palette", "key"};

    /** A place the keyboard can go to, with where it is when nothing is cut off. */
    private record Stop(float y, float h, Runnable enter, Runnable right, java.util.function.IntConsumer step) {}

    private final List<Stop> stops = new ArrayList<>();
    private int focus = -1;
    private float pressX, pressY;
    private long pressAt, closingAt;
    private final long opened = System.nanoTime();
    private final List<Hit> hits = new ArrayList<>();
    private long changed = System.nanoTime(), detailAt;
    private String page = "HUD", search = "";
    private Features.F detail;
    private int scroll, tall, view, side, sideTall, sideView;
    private Hit sliding;
    private record Slide(Features.F f, String text, String key, float min, float max, float x, float y, float w) {}

    private final Map<Hit, Slide> slides = new HashMap<>();
    private Slide held;
    private long releasedAt;
    /** The text being typed somewhere else than the search field, and what takes it. */
    private String typed;
    private java.util.function.Consumer<String> typedTo;
    private Object renaming, deleting;
    private final float[] knob = new float[Features.all.size()];
    private long frame;
    private float step;
    // of the current picture, in our own units
    private double mx, my;
    private float px, py, pw, ph, rail, cx, cy, cw, ch, dx, dw;
    /** Where the mouse can reach: the scrolled part, or the whole panel. */
    private float top, bottom;
    /** Set while the part under the open settings panel is drawn. */
    private boolean covered;

    public Settings() {
        super(Component.literal("Overgrove"));
        Features.reload();
        for (Features.F f : Features.all) knob[f.index] = f.userOn ? 1 : 0;
        if (!Features.categories.contains(page)) page = Features.categories.getFirst();
    }

    /** Opens on one feature's settings. */
    Settings(Features.F on) {
        this();
        detail = on;
        page = on.category;
        detailAt = System.nanoTime();
    }

    private static boolean in(double mx, double my, float x, float y, float w, float h) {
        return mx >= x && mx < x + w && my >= y && my < y + h;
    }

    private boolean over(float x, float y, float w, float h) {
        return !covered && in(mx, my, x, y, w, h) && my >= top && my < bottom;
    }

    /** A clickable area, cut to what shows of it. */
    private void hit(float x, float y, float w, float h, Runnable run) {
        float a = Math.max(y, top), b = Math.min(y + h, bottom);
        if (b > a && !covered) hits.add(new Hit(x, a, w, b - a, at -> run.run(), false));
    }

    /** Registers a keyboard stop and, when it has the focus, draws its ring behind what comes next. */
    private void stop(float x, float y, float w, float h, float r, Runnable enter, Runnable right, java.util.function.IntConsumer step) {
        if (focus == stops.size()) {
            Draw.box(x - 4, y - 4, w + 8, h + 8, r + 4, Ui.theme.accent());
            Draw.box(x - 2, y - 2, w + 4, h + 4, r + 2, Ui.theme.solid());
        }
        stops.add(new Stop(y, h, enter, right, step));
    }

    /** How far a box is drawn in while it is being pressed: 3% for a tenth of a second. */
    private float pressed(float x, float y, float w, float h) {
        return System.nanoTime() - pressAt < 100_000_000L && in(pressX, pressY, x, y, w, h) ? 0.015f : 0;
    }

    private void box(float x, float y, float w, float h, float r, int color) {
        float k = pressed(x, y, w, h);
        Draw.box(x + w * k, y + h * k, w * (1 - 2 * k), h * (1 - 2 * k), r, color);
    }

    /** Runs a change so that Ctrl+Z can take it back. */
    private static void change(Runnable run) {
        Editor.keep();
        run.run();
    }

    private static int soft(int color, float a) {
        return Ui.alpha(color, a * (color >>> 24) / 255f);
    }

    /** Never narrower than its words need; returns how wide it became, for what stands beside it. */
    private float button(String label, String icon, float x, float y, float w, boolean main, Runnable run) {
        w = Math.max(w, needed(label, icon, main));
        boolean hover = over(x, y, w, 32);
        box(x, y, w, 32, 12, main ? Ui.theme.accent() : hover ? Ui.theme.off() : Ui.theme.hover());
        int color = main ? Ui.theme.onAccent() : Ui.theme.text();
        float tw = Draw.width(label, 14, true) + (icon == null ? 0 : 24), at = x + (w - tw) / 2;
        Draw.saw("button", label, x, y, w, 32, y + 16);
        Draw.saw("inner", label, at, y + 6, tw, 20, y + 16);
        if (icon != null) Draw.icon(icon, at, y + 8, 16, color);
        Draw.mid(label, at + (icon == null ? 0 : 24), y + 16, 14, true, color);
        hit(x, y, w, 32, run);
        return w;
    }

    private static float needed(String label, String icon, boolean main) {
        return (float) Math.ceil(Draw.width(label, 14, true)) + (icon == null ? 24 : 48);
    }

    /** A button whose right edge is given; returns its left edge, where the next one ends. */
    private float buttonBefore(String label, float right, float y, float least, boolean main, Runnable run) {
        float w = Math.max(least, needed(label, null, main));
        button(label, null, right - w, y, w, main, run);
        return right - w;
    }

    /** Text with its middle at cy, cut to fit. */
    private static void line(String text, float x, float cy, float room, float size, boolean strong, int color) {
        Draw.mid(Draw.cut(text, room, size, strong), x, cy, size, strong, color);
    }

    private void go(String to, Features.F feature) {
        stopTyping();
        if (!to.equals(page)) {
            scroll = 0;
            changed = System.nanoTime();
        }
        if (feature != null && feature != detail) {
            detailAt = System.nanoTime();
            side = 0;
        }
        page = to;
        detail = feature;
        deleting = null;
    }

    private static float eased(long since, float ms) {
        if (!Ui.motion()) return 1;
        float t = Math.min(1, (System.nanoTime() - since) / (ms * 1e6f));
        return 1 - (1 - t) * (1 - t) * (1 - t);
    }

    @Override
    public void extractBackground(GuiGraphicsExtractor g) {
        // while a slider is held the real pieces behind must be seen
        if (sliding != null && held != null) return;
        if (minecraft.level == null) extractPanorama(g);
        if (Background.themed() || Background.blur) extractBlurredBackground(g);
        g.fill(0, 0, width, height, Background.themed() ? 0x73080B14 : Palette.VEIL);
    }

    @Override
    public void extractRenderState(GuiGraphicsExtractor graphics) {
        long now = System.nanoTime();
        step = Ui.motion() ? Math.min(1, (now - frame) / 170e6f) : 1;
        frame = now;
        Draw.begin(graphics);
        try {
            picture();
        } finally {
            Ui.fade = 1;
            Draw.end();
        }
    }

    private void picture() {
        var g = Draw.g;
        if (Draw.seen != null) Draw.seen.clear();
        Draw.clipTop = 0;
        Draw.clipBottom = 100000;
        int sw = Draw.width(), sh = Draw.height();
        mx = Draw.mouseX();
        my = Draw.mouseY();
        pw = Math.min(1120, sw - 32);
        ph = Math.min(680, sh - 32);
        px = Math.round((sw - pw) / 2);
        py = Math.round((sh - ph) / 2);
        rail = pw < 880 ? 172 : 208;
        cx = px + rail + 24;
        cw = pw - rail - 48;
        cy = py + 76;
        ch = ph - 76;
        dw = Math.min(360, pw - rail);
        if (sliding != null && held != null) {
            holding();
            return;
        }
        hits.clear();
        slides.clear();
        stops.clear();
        top = 0;
        bottom = sh;
        float open = detail == null ? 0 : eased(detailAt, 200);
        dx = px + pw - dw * open;
        covered = false;
        float in = eased(opened, 160), out = closingAt == 0 ? 0 : eased(closingAt, 110);
        float seen = in * (1 - out) * (releasedAt == 0 ? 1 : eased(releasedAt, 120)), grow = 0.98f + 0.02f * in - 0.02f * out;
        g.pose().translate(Draw.px(sw) * (1 - grow) / 2, Draw.px(sh) * (1 - grow) / 2);
        g.pose().scale(grow);
        Ui.fade = seen;
        Background.panel(px, py, pw, ph, false);
        // the panel stays over the list, so nothing under it answers
        covered = detail != null && mx >= dx && mx < px + pw && my >= py && my < py + ph;
        rail();
        header();
        Ui.fade = seen * eased(changed, 90);
        top = cy;
        bottom = cy + ch;
        Draw.clipTop = cy;
        Draw.clipBottom = cy + ch;
        g.enableScissor(Draw.px(cx), Draw.px(cy), Draw.px(cx + cw), Draw.px(cy + ch));
        try {
            float from = cy - scroll;
            if (!search.isEmpty()) tall = (int) rows(found(), from, true);
            else if (page.equals("Waypoints")) tall = (int) waypoints(from);
            else if (page.equals("Profiles")) tall = (int) profiles(from);
            else if (page.equals("Themes")) tall = (int) themes(from);
            else if (page.equals("Keys")) tall = (int) keys(from);
            else tall = (int) category(from);
            // the list runs to the panel's edge; this is the room left under its last thing
            tall += 16;
        } finally {
            g.disableScissor();
        }
        Ui.fade = seen;
        Draw.clipTop = 0;
        Draw.clipBottom = 100000;
        view = (int) ch;
        // what goes on below fades out instead of being cut
        if (scroll < tall - view) Art.shade(g, Draw.px(cx), Draw.px(cy + ch - 24), Draw.px(cx + cw) - Draw.px(cx), Draw.px(cy + ch) - Draw.px(cy + ch - 24), Ui.faded(Ui.theme.panel()));
        scroll = Math.clamp(scroll, 0, Math.max(0, tall - view));
        if (tall > view) Draw.box(px + pw - 9, cy + scroll * ch / tall, 4, ch * ch / tall, 2, soft(Ui.theme.muted(), 0.35f));
        covered = false;
        if (detail != null) {
            // what the panel covers is not there for the check either
            if (Draw.seen != null) Draw.seen.removeIf(e -> (float) e[2] >= dx);
            stops.clear();
            detailPanel();
        }
        if (closingAt != 0 && out >= 1) closingAt = -1;
    }

    private static int on(String category) {
        int n = 0;
        for (Features.F f : Features.all) if (f.ready && f.userOn && f.category.equals(category)) n++;
        return n;
    }

    private void rail() {
        top = 0;
        bottom = Draw.height();
        // round outer corners, straight where it meets the rest
        Draw.g.enableScissor(Draw.px(px), Draw.px(py), Draw.px(px + rail), Draw.px(py + ph));
        Draw.box(px, py, rail + 22, ph, 22, Ui.theme.side());
        Draw.g.disableScissor();
        // at this size the logo starts where the icons below do, and its name where their texts do
        Art.logo(Draw.g, Draw.px(px + 24), Draw.px(py + 38), 20.4f * Draw.u, Ui.theme.accent(), Ui.theme.text());
        List<String> cats = new ArrayList<>();
        for (String c : Features.categories) {
            String g = group(c);
            if (entries(g) > 0 && !cats.contains(g)) cats.add(g);
        }
        // rounded once, so that every row is the same number of pixels apart
        float row = (float) Math.floor(Math.min(40, (ph - 64 - 12 - 52) / (cats.size() + MORE.length)) * Draw.u) / Draw.u, y = py + 64;
        for (int i = 0; i < cats.size() + MORE.length; i++) {
            boolean more = i >= cats.size();
            String name = more ? MORE[i - cats.size()] : cats.get(i);
            if (i == cats.size()) {
                y += 12;
                Draw.fill(px + 12, y - 6, rail - 24, 1, soft(Ui.theme.muted(), 0.2f));
            }
            boolean chosen = name.equals(page) && search.isEmpty(), hover = over(px + 12, y, rail - 24, row - 2);
            if (chosen) Draw.leaf(px + 12, y, rail - 24, row - 2, 14, 6, Ui.theme.hover());
            else if (hover) Draw.box(px + 12, y, rail - 24, row - 2, 12, soft(Ui.theme.hover(), 0.6f));
            int color = chosen || hover ? Ui.theme.text() : Ui.theme.muted();
            float mid = y + row / 2 - 1;
            String icon = more ? MORE_ICONS[i - cats.size()] : name.startsWith("Comfort and") ? "comfort" : name.toLowerCase(Locale.ROOT);
            Draw.icon(icon, px + 22, mid - 10, 20, chosen ? Ui.theme.accent() : color);
            String n = more ? "" : Integer.toString(entries(name));
            float counted = more ? 0 : Draw.width(n, 12.5f, false) + 16;
            // the long name of the shared page is shortened where the rail is narrow
            String shown = T.t(name);
            if (Draw.width(shown, 14, chosen) > rail - 64 - counted) shown = name.startsWith("Comfort and") ? T.t("Comfort") : shown;
            line(shown, px + 52, mid, rail - 64 - counted, 14, chosen, color);
            if (!more) Draw.mid(n, px + rail - 20 - Draw.width(n, 12.5f, false), mid, 12.5f, false, soft(color, 0.7f));
            hit(px + 12, y, rail - 24, row - 2, () -> {
                search = "";
                go(name, null);
            });
            y += row;
        }
        button(T.t("Edit HUD"), "edit", px + 12, py + ph - 44, rail - 24, false, () -> minecraft.gui.setScreen(new Editor()));
    }

    private void header() {
        String title = search.isEmpty() ? T.t(page) : T.t("Search");
        float w = Math.min(240, cw - 180), x = cx + cw - w, cy0 = py + 38;
        line(title, cx, cy0, x - cx - 12, 26, true, Ui.theme.text());
        float left = cx + Math.min(x - cx - 12, Draw.width(title, 26, true)) + 14;
        int running = 0;
        for (Features.F f : Features.all) if (f.ready && f.userOn && group(f.category).equals(page)) running++;
        if (search.isEmpty() && running > 0) {
            String on = T.t("%d on", running);
            if (left + Draw.width(on, 14, false) < x - 12) Draw.mid(on, left, cy0, 14, false, Ui.theme.muted());
            left += Draw.width(on, 14, false) + 14;
        }
        Draw.box(x, cy0 - 18, w, 36, 12, Ui.theme.sunk());
        Draw.icon("search", x + 12, cy0 - 8, 16, Ui.theme.muted());
        boolean blink = typed == null && System.nanoTime() / 500_000_000L % 2 == 0;
        line(search.isEmpty() ? T.t("Type to search") : search + (blink ? "|" : ""), x + 38, cy0, w - 50, 14, false, search.isEmpty() ? Ui.theme.muted() : Ui.theme.text());
        hit(x, cy0 - 18, w, 36, this::stopTyping);
        if (Features.profile != null && x - left > 80) line(T.t("Profile: %s", Features.profile), left, cy0, x - left - 12, 12.5f, false, Ui.theme.muted());
    }

    /** Servers and Comfort share a page until each has enough on it to stand alone. */
    private static String group(String category) {
        if (!category.equals("Servers") && !category.equals("Comfort")) return category;
        int servers = 0, comfort = 0;
        for (Features.F f : Features.all) {
            if (f.ready && f.category.equals("Servers")) servers++;
            if (f.ready && f.category.equals("Comfort")) comfort++;
        }
        return servers >= 4 && comfort >= 4 ? category : "Comfort and servers";
    }

    private static int entries(String page) {
        int n = 0;
        for (Features.F f : Features.all) if (f.ready && group(f.category).equals(page)) n++;
        return n;
    }

    private void toggle(Features.F f, float x, float y) {
        float to = f.userOn ? 1 : 0;
        knob[f.index] = to > knob[f.index] ? Math.min(to, knob[f.index] + step) : Math.max(to, knob[f.index] - step);
        Draw.toggle(x, y, knob[f.index]);
        hit(x - 6, y - 6, 50, 34, () -> change(() -> Features.set(f, "on", !f.userOn)));
    }

    /** The piece as it looks, over a picture of the world, made smaller if it does not fit. */
    private Still behind;

    private void preview(Features.F f, float x, float y, float w, float h) {
        var g = Draw.g;
        still();
        if (behind != null) {
            int round = Draw.px(12), at = Math.floorMod(f.id.hashCode(), 97);
            behind.draw(g, Draw.px(x), Draw.px(y), Draw.px(x + w) - Draw.px(x), Draw.px(y + h) - Draw.px(y), round, round,
                at % 10 / 9f, 0.3f + at % 7 / 10f, 2.2f, Ui.faded(0xFFB8B8B8));
        }
        Hud.Piece piece = Hud.piece(f);
        try {
            if (!piece.update(minecraft, f, true) || piece.w <= 0) return;
            // letters between 15 and 24 units high, as large as the card takes in between, on whole pixels
            float most = Math.min((Draw.px(w) - 8) / (float) piece.w, (Draw.px(h) - 6) / (float) piece.h);
            float fit = Math.min(Draw.px(w) * 0.8f / piece.w, Draw.px(h) * 0.86f / piece.h);
            float scale = Math.min(most, Math.clamp(fit, Draw.px(15) / 9f, Draw.px(24) / 9f));
            scale = Math.max(1, (float) Math.floor(scale * 9) / 9);
            Fonts.preview = scale;
            piece.update(minecraft, f, true);
            Hud.at(g, minecraft, f, Math.round(Draw.px(x) + (Draw.px(w) - piece.w * scale) / 2), Math.round(Draw.px(y) + (Draw.px(h) - piece.h * scale) / 2), scale);
        } catch (Exception | LinkageError e) {
            Draw.centred(T.t("No preview"), x, y + h / 2 - 9, w, 14, false, 0xFF1A1420);
        } finally {
            Fonts.preview = 0;
        }
    }

    /** The crosshair over the picture of the world, twice as large as in the game. */
    private void crosshairPreview(float x, float y, float w, float h) {
        var g = Draw.g;
        still();
        int round = Draw.px(12);
        if (behind != null) behind.draw(g, Draw.px(x), Draw.px(y), Draw.px(x + w) - Draw.px(x), Draw.px(y + h) - Draw.px(y), round, round, 0.5f, 0.5f, 2.2f, Ui.faded(0xFFB8B8B8));
        var pose = g.pose();
        pose.pushMatrix();
        pose.translate(Draw.px(x + w / 2), Draw.px(y + h / 2));
        pose.scale(2 * Draw.guiScale());
        Extras.crosshair(g, 0, 0);
        pose.popMatrix();
    }

    /** Why a switched-on feature is not running, or null. */
    private String held(Features.F f) {
        if (f.broken) return T.t("Turned off after an error");
        if (f.ruleOff) return T.t("Not allowed on this server");
        if (f.carefulOff) return T.t("Off on this server");
        if (Safe.active() && Safe.holds(f)) return T.t("Off for this start after a crash");
        return null;
    }

    private static boolean hasSettings(Features.F f) {
        return f.hud || f.careful || switch (f.id) {
            case "zoom", "waypoints", "title-screen", "crosshair", "block-outline", "hit-color", "hurt-shake", "time", "weather", "low-fire", "particles", "tooltips", "nick-hider",
                "chat", "tab-list", "pack-switcher", "sound-mixer", "coord-tools", "reconnect", "fog", "low-shield", "low-fps-helper",
                "freelook", "motion-blur", "panorama", "shaders", "safe-start", "tour", "friends-list", "game-invites", "capes", "hats", "wings", "emotes", "replays", "voice-chat" -> true;
            default -> false;
        };
    }

    private List<Features.F> found() {
        String want = search.toLowerCase(Locale.ROOT);
        List<Features.F> list = new ArrayList<>();
        for (Features.F f : Features.all) {
            if (f.ready && (f.name + " " + f.about).toLowerCase(Locale.ROOT).contains(want)) list.add(f);
        }
        return list;
    }

    private float category(float from) {
        List<Features.F> on = new ArrayList<>(), off = new ArrayList<>(), plain = new ArrayList<>();
        for (Features.F f : Features.all) {
            if (!f.ready || !group(f.category).equals(page)) continue;
            if (f.hud && Hud.piece(f) != null) (f.userOn ? on : off).add(f);
            else plain.add(f);
        }
        float y = from;
        if (page.equals("HUD")) y = presets(y);
        y = group(T.t("On"), on, y);
        y = group(T.t("Off"), off, y);
        if (!plain.isEmpty()) y += rows(plain, y, false);
        return y - from;
    }

    private boolean usedPreset, asked;

    /** What lies behind the previews: the world the player is in, or the title panorama. */
    private void still() {
        if (behind == null) behind = Still.panorama();
        if (asked || minecraft.level == null) return;
        asked = true;
        Still.grab(world -> {
            if (minecraft.gui.screen() != this) {
                world.close();
                return;
            }
            if (behind != null) behind.close();
            behind = world;
        });
    }

    /** Five ready arrangements and the player's own, each as a small screen with the real pieces on it. */
    private float presets(float y) {
        Draw.text(T.t("Presets"), cx, y, 14, true, Ui.theme.text());
        if (usedPreset && !Editor.undo.isEmpty()) {
            Runnable back = () -> {
                Editor.back(Editor.undo, Editor.redo);
                usedPreset = false;
            };
            float wide = needed(T.t("Undo"), "undo", false), x = cx + cw - wide;
            stop(x, y - 7, wide, 32, 12, back, null, null);
            button(T.t("Undo"), "undo", x, y - 7, wide, false, back);
        }
        y += 31;
        var mine = Features.config.root.get("myPreset") instanceof com.google.gson.JsonObject o ? o : null;
        int n = Places.PRESETS.length + (mine != null ? 2 : 1);
        float w = (cw - 8 * (n - 1)) / n, pw = w - 12, ph = pw * 9 / 16, h = ph + 36;
        still();
        for (int i = 0; i < n; i++) {
            Places.Preset p = i < Places.PRESETS.length ? Places.PRESETS[i] : null;
            boolean save = i == n - 1;
            float x = cx + i * (w + 8);
            Runnable use = save ? this::saveMine : p != null ? () -> use(p) : this::useMine;
            boolean hover = over(x, y, w, h), now = !save && inUse(p, mine);
            stop(x, y, w, h, 12, use, null, null);
            if (now) {
                Draw.box(x - 2, y - 2, w + 4, h + 4, 14, Ui.theme.accent());
                Draw.box(x, y, w, h, 12, Ui.theme.solid());
            }
            box(x, y, w, h, 12, hover ? Ui.theme.hover() : Ui.theme.sunk());
            if (save) {
                Draw.mid("+", x + w / 2 - Draw.width("+", 26, false) / 2, y + 6 + ph / 2, 26, false, Ui.theme.text());
            } else {
                screen(p, mine, x + 6, y + 6, pw, ph, hover);
            }
            String name = save ? T.t("Save mine") : p != null ? T.t(p.name()) : T.t("Mine");
            Draw.mid(Draw.cut(name, pw - (now ? 18 : 0), 14, false), x + 6, y + ph + 21, 14, Fonts.MEDIUM, Ui.theme.text());
            if (now) Draw.icon("check", x + w - 20, y + ph + 14, 14, Ui.theme.accent());
            hit(x, y, w, h, use);
        }
        return y + h + 20;
    }

    /** A 427 by 240 screen made small: the picture, the hotbar and the pieces where the arrangement puts them. */
    private void screen(Places.Preset p, com.google.gson.JsonObject mine, float x, float y, float w, float h, boolean hover) {
        var g = Draw.g;
        int left = Draw.px(x), top = Draw.px(y), wide = Draw.px(x + w) - left, high = Draw.px(y + h) - top, round = Draw.px(6);
        float k = wide / 427f;
        if (behind != null) behind.draw(g, left, top, wide, high, round, round, 0.5f, 0.5f, 1, Ui.faded(hover ? 0xFFFFFFFF : 0xFFC4C4C4));
        // Recording is the clean picture
        if (p != null && p.name().equals("Recording")) return;
        for (int i = 0; i < 9; i++) {
            int slot = left + Math.round((213 - 90 + i * 20) * k);
            g.fill(slot, top + high - Math.round(21 * k), slot + Math.max(1, Math.round(19 * k)), top + high - Math.round(2 * k), Ui.faded(0xB0101014));
        }
        List<int[]> taken = Places.blocked(427, 240);
        for (Features.F f : Hud.shown) {
            float fx, fy, size;
            int j = p == null ? -1 : Arrays.asList(p.ids()).indexOf(f.id);
            var own = p == null && mine.get(f.id) instanceof com.google.gson.JsonObject o ? o : null;
            if (j >= 0) {
                fx = p.at()[j][0];
                fy = p.at()[j][1];
                size = p.at()[j][2];
            } else if (own != null) {
                fx = own.get("x").getAsFloat();
                fy = own.get("y").getAsFloat();
                size = own.get("size").getAsFloat();
            } else {
                continue;
            }
            try {
                Fonts.preview = k * size;
                Hud.Piece piece = Hud.piece(f);
                if (!piece.update(minecraft, f, true) || piece.w <= 0) continue;
                int pw = (int) Math.ceil(piece.w * size), ph = (int) Math.ceil(piece.h * size);
                int[] at;
                if (own == null) {
                    at = Places.find(427, 240, Hud.MARGIN, taken, pw, ph, fx, fy);
                } else {
                    at = new int[] {Math.round(Hud.MARGIN + fx * Math.max(0, 427 - 2 * Hud.MARGIN - pw)), Math.round(Hud.MARGIN + fy * Math.max(0, 240 - 2 * Hud.MARGIN - ph))};
                }
                taken.add(new int[] {at[0], at[1], pw, ph});
                Hud.at(g, minecraft, f, left + at[0] * k, top + at[1] * k, k * size);
            } catch (Exception | LinkageError e) {
                Features.fail(f, e);
            } finally {
                Fonts.preview = 0;
            }
        }
    }

    /** Whether what is on and where is still what this arrangement set. */
    private static boolean inUse(Places.Preset p, com.google.gson.JsonObject mine) {
        for (Features.F f : Hud.shown) {
            if (!Hud.arranged(f)) continue;
            int j = p == null ? -1 : Arrays.asList(p.ids()).indexOf(f.id);
            var own = p == null && mine.get(f.id) instanceof com.google.gson.JsonObject o ? o : null;
            if (f.userOn != (j >= 0 || own != null)) return false;
            if (j >= 0 && (Hud.moved(f) || Features.number(f, "ax", -1, 0, 1) != p.at()[j][0] || f.size != p.at()[j][2])) return false;
            if (own != null && (Math.abs(f.x - own.get("x").getAsFloat()) > 0.001f || f.size != own.get("size").getAsFloat())) return false;
        }
        return true;
    }

    private static void clear(Features.F f) {
        for (String key : new String[] {"x", "y", "ax", "ay", "size"}) Features.config.remove(profile(f), f.id, key);
    }

    private void use(Places.Preset p) {
        change(() -> {
            List<String> ids = Arrays.asList(p.ids());
            for (Features.F f : Hud.shown) {
                if (!Hud.arranged(f)) continue;
                int i = ids.indexOf(f.id);
                Features.set(f, "on", i >= 0);
                if (i < 0) continue;
                clear(f);
                Features.set(f, "ax", p.at()[i][0]);
                Features.set(f, "ay", p.at()[i][1]);
            }
            Features.touched();
        });
        usedPreset = true;
    }

    private void useMine() {
        if (!(Features.config.root.get("myPreset") instanceof com.google.gson.JsonObject mine)) return;
        change(() -> {
            for (Features.F f : Hud.shown) {
                if (!Hud.arranged(f)) continue;
                var v = mine.get(f.id) instanceof com.google.gson.JsonObject o ? o : null;
                Features.set(f, "on", v != null);
                if (v == null) continue;
                clear(f);
                for (String key : new String[] {"x", "y", "size"}) Features.set(f, key, v.get(key).getAsFloat());
            }
            Features.touched();
        });
        usedPreset = true;
    }

    private void saveMine() {
        var mine = new com.google.gson.JsonObject();
        for (Features.F f : Hud.shown) {
            Hud.Piece piece = Hud.piece(f);
            if (!f.userOn || !Hud.arranged(f)) continue;
            var v = new com.google.gson.JsonObject();
            float x = f.x, y = f.y;
            // where it is seen now, as fractions of the room there is
            if (piece.w > 0) {
                x = (Hud.x(f, width) - Hud.MARGIN) / (float) Math.max(1, width - 2 * Hud.MARGIN - Hud.width(f));
                y = (Hud.y(f, height) - Hud.MARGIN) / (float) Math.max(1, height - 2 * Hud.MARGIN - Hud.height(f));
            }
            v.addProperty("x", Math.clamp(x, 0, 1));
            v.addProperty("y", Math.clamp(y, 0, 1));
            v.addProperty("size", f.size);
            mine.add(f.id, v);
        }
        Features.config.root.add("myPreset", mine);
        Features.touched();
    }

    private float group(String title, List<Features.F> list, float y) {
        if (list.isEmpty()) return y;
        Draw.text(title, cx, y, 14, true, Ui.theme.text());
        Draw.text(Integer.toString(list.size()), cx + Draw.width(title, 14, true) + 8, y, 14, false, soft(Ui.theme.muted(), 0.6f));
        return y + 39 + cards(list, y + 39) + 20;
    }

    private float cards(List<Features.F> list, float from) {
        int cols = cw < 560 ? 2 : 3;
        float w = (cw - 12 * (cols - 1)) / cols, h = 184;
        for (int i = 0; i < list.size(); i++) {
            Features.F f = list.get(i);
            float x = cx + i % cols * (w + 12), y = from + i / cols * (h + 12);
            stop(x, y, w, h, 16, () -> change(() -> Features.set(f, "on", !f.userOn)), () -> go(page, f), null);
            if (y + h < cy || y > cy + ch) continue;
            boolean hover = over(x, y, w, h);
            box(x, y, w, h, 16, hover ? Ui.theme.hover() : Ui.theme.sunk());
            hit(x, y, w, h, () -> go(page, f));
            preview(f, x + 8, y + 8, w - 16, 128);
            if (!f.userOn) Draw.box(x + 8, y + 8, w - 16, 128, 12, soft(Ui.theme.deep(), 0.65f));
            String why = f.userOn ? held(f) : null;
            if (hover) {
                Draw.box(x + 8, y + 8, w - 16, 128, 12, soft(Ui.theme.deep(), 0.94f));
                Draw.wrap(f.about, x + 20, y + 20, w - 40, 12.5f, 5, Ui.theme.text());
            }
            String label = f.meta.has("short") ? T.t(f.meta.get("short").getAsString()) : f.name;
            float size = Draw.width(label, 16, true) > w - 74 ? 14 : 16;
            Draw.fit(label, x + 16, y + (why == null ? 150 : 142), w - 74, size, true, Ui.theme.text());
            if (why != null) {
                Draw.icon(f.broken ? "report" : "lock", x + 16, y + 164, 14, Ui.theme.muted());
                Draw.fit(why, x + 34, y + 162, w - 96, 12.5f, false, Ui.theme.muted());
            }
            toggle(f, x + w - 54, y + 149);
        }
        return (list.size() + cols - 1) / cols * (h + 12) - 12;
    }

    /** One grouped list; with a search, the matching letters stand out. */
    private float rows(List<Features.F> list, float from, boolean searching) {
        if (list.isEmpty()) {
            Draw.icon("search", cx + cw / 2 - 20, cy + ch / 2 - 56, 40, soft(Ui.theme.muted(), 0.6f));
            Draw.centred(Draw.cut(T.t("Nothing called \u201c%s\u201d", search), cw - 32, 16, true), cx, cy + ch / 2 - 4, cw, 16, true, Ui.theme.text());
            Draw.centred(T.t("Try a shorter word."), cx, cy + ch / 2 + 24, cw, 14, false, Ui.theme.muted());
            return 0;
        }
        float h = 56;
        Draw.box(cx, from, cw, list.size() * h, 16, Ui.theme.sunk());
        for (int i = 0; i < list.size(); i++) {
            Features.F f = list.get(i);
            float y = from + i * h;
            boolean more = hasSettings(f);
            Runnable flip = () -> change(() -> Features.set(f, "on", !f.userOn));
            stop(cx + 4, y + 4, cw - 8, h - 8, 12, flip, more ? () -> go(page, f) : null, null);
            if (focus == stops.size() - 1) Draw.box(cx + 4, y + 4, cw - 8, h - 8, 12, Ui.theme.sunk());
            if (y + h < cy || y > cy + ch) continue;
            if (over(cx, y, cw, h)) Draw.box(cx + 4, y + 4, cw - 8, h - 8, 12, Ui.theme.hover());
            else if (i > 0) Draw.fill(cx + 52, y, cw - 68, 1, soft(Ui.theme.muted(), 0.15f));
            hit(cx, y, cw, h, () -> {
                if (more) go(page, f);
                else flip.run();
            });
            Draw.icon(rowIcon(f), cx + 18, y + 18, 20, Ui.theme.muted());
            float room = cw - 52 - 100;
            String why = f.userOn ? held(f) : null;
            name(f.name, cx + 52, y + 9, room, searching);
            Draw.fit(why != null ? why : f.about, cx + 52, y + 31, room, 12.5f, false, Ui.theme.muted());
            toggle(f, cx + cw - 78, y + 17);
            if (more) Draw.icon("chevron", cx + cw - 30, y + 20, 16, Ui.theme.muted());
        }
        return list.size() * h;
    }

    private static String rowIcon(Features.F f) {
        return switch (f.id) {
            case "title-screen" -> "hud";
            case "startup-screen" -> "play";
            case "watermark" -> "star";
            case "zoom" -> "search";
            case "waypoints", "death-waypoint" -> "pin";
            case "streamer" -> "look";
            case "big-text" -> "language";
            case "less-motion" -> "reset";
            case "chat" -> "chat";
            case "chat-heads" -> "user";
            case "screenshots" -> "camera";
            case "pack-switcher", "block-outline" -> "cube";
            case "session-summary" -> "stats";
            case "tab-list" -> "friends";
            case "sound-mixer" -> "sound";
            case "coord-tools" -> "globe";
            case "reconnect" -> "redo";
            case "music" -> "sound";
            case "safe-start" -> "shield";
            case "tour" -> "info";
            case "friends-list" -> "friends";
            case "game-invites" -> "lan";
            case "chunk-borders" -> "grid";
            case "hitboxes" -> "box";
            case "tooltips" -> "info";
            case "shulker-preview" -> "chest";
            case "nick-hider" -> "lock";
            case "low-fps-helper" -> "gauge";
            case "crosshair" -> "crosshair";
            case "hit-color" -> "palette";
            case "hurt-shake" -> "comfort";
            case "time" -> "clock";
            case "weather" -> "cloud";
            case "fog" -> "fog";
            case "full-brightness" -> "sun";
            case "low-fire" -> "flame";
            case "low-shield" -> "shield";
            case "particles" -> "sparkle";
            case "item-physics" -> "arrow-down";
            case "combo" -> "star";
            case "armor-warning" -> "helmet";
            case "ammo-counter" -> "arrow";
            case "cooldowns" -> "clock";
            case "boss-bar" -> "shield";
            case "titles" -> "edit";
            case "freelook", "skin-layers" -> "look";
            case "minimap" -> "pin";
            case "replays" -> "play";
            case "voice-chat" -> "sound";
            case "motion-blur", "shaders" -> "sparkle";
            case "dynamic-lights" -> "sun";
            case "panorama" -> "globe";
            case "capes" -> "user";
            case "hats" -> "helmet";
            case "wings" -> "sparkle";
            case "emotes" -> "play";
            default -> f.category.toLowerCase(Locale.ROOT);
        };
    }

    /** One weight for every name; a search hit shows by its colour. */
    private void name(String name, float x, float y, float w, boolean searching) {
        int at = searching ? name.toLowerCase(Locale.ROOT).indexOf(search.toLowerCase(Locale.ROOT)) : -1;
        float mid = y + 16 * 0.69f;
        if (at < 0) {
            Draw.mid(Draw.cut(name, w, 16, false), x, mid, 16, Fonts.MEDIUM, Ui.theme.text());
            return;
        }
        for (String[] part : new String[][] {{name.substring(0, at), ""}, {name.substring(at, at + search.length()), "hit"}, {name.substring(at + search.length()), ""}}) {
            Draw.mid(part[0], x, mid, 16, Fonts.MEDIUM, part[1].isEmpty() ? Ui.theme.text() : Ui.theme.accent());
            x += Draw.font(Fonts.MEDIUM, 16).width(part[0]) / Draw.u;
        }
    }

    // ---- one feature ----

    /** A setting's row is 44 high, a slider's 56; the words sit at the same place in both. */
    private float label(String label, float x, float y) {
        line(label, x, y + 22, dw - 130, 14, false, Ui.theme.text());
        return y + 44;
    }

    private static String profile(Features.F f) {
        return f.global ? null : Features.profile;
    }

    /** The small arrow that puts one setting back, shown once it was changed. */
    private void back(Features.F f, String key, boolean differs, float x, float y) {
        if (!differs || !Features.config.has(profile(f), f.id, key)) return;
        if (over(x, y, 32, 32)) Draw.box(x, y, 32, 32, 12, Ui.theme.hover());
        Draw.icon("undo", x + 8, y + 8, 16, Ui.theme.muted());
        hit(x, y, 32, 32, () -> change(() -> {
            Features.config.remove(profile(f), f.id, key);
            Features.touched();
        }));
    }

    private float option(Features.F f, String text, String key, boolean def, float x, float y) {
        boolean on = Features.flag(f, key, def);
        Runnable flip = () -> change(() -> Features.set(f, key, !on));
        stop(x - 8, y + 4, dw - 32, 36, 12, flip, null, null);
        Draw.toggle(x + dw - 86, y + 11, on ? 1 : 0);
        hit(x, y + 4, dw - 40, 36, flip);
        back(f, key, on != def, x + dw - 126, y + 6);
        return label(text, x, y);
    }

    private float slider(Features.F f, String text, String key, float value, float min, float max, float by, float def, String shown, float x, float y) {
        float w = dw - 48, shownWidth = Draw.width(shown, 14, false), at = Math.clamp((value - min) / (max - min), 0, 1);
        stop(x - 8, y + 6, w + 16, 48, 12, null, null, n -> change(() -> Features.set(f, key, Math.round(Math.clamp(value + n * by, min, max) * 100) / 100.0)));
        Draw.mid(text, x, y + 22, 14, false, Ui.theme.text());
        Draw.mid(shown, x + w - shownWidth, y + 22, 14, false, Ui.theme.muted());
        back(f, key, Math.abs(value - def) > 0.001f, x + w - shownWidth - 40, y + 6);
        Draw.box(x, y + 42, w, 4, 2, Ui.theme.off());
        Draw.box(x, y + 42, w * at, 4, 2, Ui.theme.accent());
        Draw.box(x + (w - 16) * at, y + 36, 16, 16, 8, 0xFFFFFFFF);
        if (y + 30 >= top && y + 54 <= bottom) {
            Hit hit = new Hit(x - 4, y + 28, w + 8, 32, mouse -> {
                float v = min + (float) Math.clamp((mouse - x - 8) / (w - 16), 0, 1) * (max - min);
                Features.set(f, key, Math.round(Math.round(v / by) * by * 100) / 100.0);
            }, true);
            hits.add(hit);
            slides.put(hit, new Slide(f, text, key, min, max, x, y, w));
        }
        return y + 56;
    }

    /** Only the held slider, on its own strip, and an outline round the piece it changes. */
    private void holding() {
        Slide a = held;
        float value = a.key.equals("size") ? a.f.size : a.key.equals("opacity") ? a.f.opacity : Features.number(a.f, a.key, 3, a.min, a.max);
        String shown = shown(a.key, value);
        float at = Math.clamp((value - a.min) / (a.max - a.min), 0, 1);
        Draw.box(a.x - 16, a.y, a.w + 32, 64, 16, Ui.theme.solid());
        Draw.mid(a.text, a.x, a.y + 22, 14, false, Ui.theme.text());
        Draw.mid(shown, a.x + a.w - Draw.width(shown, 14, false), a.y + 22, 14, false, Ui.theme.muted());
        Draw.box(a.x, a.y + 42, a.w, 4, 2, Ui.theme.off());
        Draw.box(a.x, a.y + 42, a.w * at, 4, 2, Ui.theme.accent());
        Draw.box(a.x + (a.w - 16) * at, a.y + 36, 16, 16, 8, 0xFFFFFFFF);
        Hud.Piece p = a.f.hud ? Hud.piece(a.f) : null;
        if (p == null || !a.f.on || p.w <= 0) return;
        float s = Draw.guiScale() / Draw.u;
        float x = Hud.x(a.f, width) * s, y = Hud.y(a.f, height) * s, w = Hud.width(a.f) * s, h = Hud.height(a.f) * s, t = 2 / Draw.u;
        Draw.fill(x - t * 2, y - t * 2, w + t * 4, t, Ui.theme.accent());
        Draw.fill(x - t * 2, y + h + t, w + t * 4, t, Ui.theme.accent());
        Draw.fill(x - t * 2, y - t, t, h + t * 2, Ui.theme.accent());
        Draw.fill(x + w + t, y - t, t, h + t * 2, Ui.theme.accent());
    }

    /** A slider's value in words. */
    private static String shown(String key, float value) {
        return switch (key) {
            case "strength" -> value + "x";
            case "timeout" -> Math.round(value) + " s";
            case "history", "rows", "fps" -> Integer.toString(Math.round(value));
            case "length", "gap", "thick", "width" -> Integer.toString(Math.round(value));
            case "view" -> Math.round(value) + "°";
            case "hour" -> String.format("%02d:%02d", (int) value % 24, Math.round(value % 1 * 60));
            default -> Math.round(value * 100) + "%";
        };
    }

    /** A slider for a setting of a feature, whose value in words follows from its key. */
    private float slider(Features.F f, String text, String key, float def, float min, float max, float by, float x, float y) {
        float value = Features.number(f, key, def, min, max);
        return slider(f, text, key, value, min, max, by, def, shown(key, value), x, y);
    }

    /** One button for each choice; the chosen one stands out. */
    private float choices(Features.F f, String key, String[] ids, String[] names, float x, float y) {
        String now = Extras.choice(f, key, ids);
        float at = x;
        for (int i = 0; i < ids.length; i++) {
            String id = ids[i], name = T.t(names[i]);
            float w = needed(name, null, now.equals(id));
            if (at > x && at + w > x + dw - 48) {
                at = x;
                y += 40;
            }
            Runnable pick = () -> change(() -> Features.set(f, key, id));
            stop(at, y + 6, w, 32, 12, pick, null, null);
            button(name, null, at, y + 6, w, now.equals(id), pick);
            at += w + 8;
        }
        return y + 44;
    }

    /** The preset colours, the first one being the feature's usual colour, and a field for any other. */
    private float colors(Features.F f, int usual, float x, float y) {
        y = label(T.t("Color"), x, y);
        for (int i = -1; i < Overgrove.COLORS.length; i++) {
            int color = i < 0 ? 0 : Overgrove.COLORS[i];
            float sx = x + (i + 1) * 34;
            if (f.color == color) Draw.box(sx - 3, y - 3, 30, 30, 15, Ui.theme.accent());
            stop(sx, y, 24, 24, 12, () -> change(() -> Features.set(f, "color", color == 0 ? "" : hex(color))), null, null);
            Draw.box(sx, y, 24, 24, 12, i < 0 ? usual : color);
            if (i < 0) Draw.mid("A", sx + 12 - Draw.width("A", 14, true) / 2, y + 12, 14, true, 0xFF1A1420);
            hit(sx - 4, y - 4, 32, 32, () -> change(() -> Features.set(f, "color", color == 0 ? "" : hex(color))));
        }
        y += 36;
        Draw.box(x, y, 132, 32, 12, Ui.theme.sunk());
        Draw.mid(renaming == f ? typed + "|" : f.color == 0 ? "#RRGGBB" : hex(f.color), x + 12, y + 16, 14, false, f.color == 0 && renaming != f ? Ui.theme.muted() : Ui.theme.text());
        if (f.color != 0) Draw.box(x + 140, y + 4, 24, 24, 12, f.color);
        hit(x, y, 132, 32, () -> type(f, "#", s -> {
            if (s.matches("#?[0-9a-fA-F]{6}")) Features.set(f, "color", "#" + s.replace("#", ""));
        }));
        return y + 44;
    }

    private float action(String label, String icon, float x, float y, Runnable run) {
        stop(x, y + 6, Math.max(0, needed(label, icon, false)), 32, 12, run, null, null);
        button(label, icon, x, y + 6, 0, false, run);
        return y + 44;
    }

    private float note(String text, float x, float y) {
        return y + Draw.wrap(text, x, y + 6, dw - 48, 14, 3, Ui.theme.text()) + 14;
    }

    /** The settings of the features added later. */
    private float extras(Features.F f, float x, float y) {
        switch (f.id) {
            case "toggle-sneak", "toggle-sprint" -> y = option(f, T.t("Show on screen"), "text", true, x, y);
            case "scoreboard" -> y = option(f, T.t("Hide numbers"), "numbers", false, x, y);
            case "crosshair" -> {
                y = choices(f, "shape", Extras.SHAPES, new String[] {"Cross", "T", "Circle", "Square", "Dot"}, x, y);
                y = slider(f, T.t("Size"), "length", 5, 1, 12, 1, x, y);
                y = slider(f, T.t("Gap"), "gap", 2, 0, 8, 1, x, y);
                y = slider(f, T.t("Thickness"), "thick", 1, 1, 4, 1, x, y);
                y = option(f, T.t("Outline"), "outline", true, x, y);
                y = option(f, T.t("Center dot"), "dot", false, x, y);
                y = colors(f, 0xFFFFFFFF, x, y);
            }
            case "block-outline" -> {
                y = slider(f, T.t("Thickness"), "width", 3, 1, 10, 1, x, y);
                y = option(f, T.t("Fill"), "fill", false, x, y);
                y = slider(f, T.t("Fill strength"), "fillStrength", 0.25f, 0.05f, 1, 0.05f, x, y);
                y = colors(f, Ui.theme.text(), x, y);
            }
            case "hit-color" -> {
                y = slider(f, T.t("Strength"), "power", 0.3f, 0, 1, 0.05f, x, y);
                y = colors(f, 0xFFFF0000, x, y);
            }
            case "hurt-shake" -> y = slider(f, T.t("Shake"), "power", 0.5f, 0, 1, 0.05f, x, y);
            case "time" -> y = slider(f, T.t("Time of day"), "hour", 12, 0, 23.5f, 0.5f, x, y);
            case "weather" -> y = choices(f, "sky", Extras.SKIES, new String[] {"Clear", "Rain", "Thunder"}, x, y);
            case "low-fire" -> y = slider(f, T.t("Fire height"), "height", 0.5f, 0, 1, 0.05f, x, y);
            case "particles" -> {
                y = slider(f, T.t("Amount"), "amount", 1, 0, 1, 0.05f, x, y);
                for (String[] kind : Extras.KINDS) y = option(f, T.t(kind[1]), kind[0], true, x, y);
            }
            case "tooltips" -> {
                y = option(f, T.t("Durability"), "durability", true, x, y);
                y = option(f, T.t("Food value"), "food", true, x, y);
                y = option(f, T.t("Item id"), "id", true, x, y);
            }
            case "combo" -> y = slider(f, T.t("Reset after"), "timeout", 3, 1, 10, 1, x, y);
            case "armor-warning" -> {
                y = slider(f, T.t("Warn below"), "below", 0.1f, 0.05f, 0.5f, 0.05f, x, y);
                y = option(f, T.t("Sound"), "sound", false, x, y);
            }
            case "chat" -> {
                y = slider(f, T.t("Size"), "scale", 1, 0.5f, 2, 0.05f, x, y);
                y = slider(f, T.t("Background strength"), "bg", 0.5f, 0, 1, 0.05f, x, y);
                y = option(f, T.t("Timestamps"), "time", true, x, y);
                y = option(f, T.t("Stack repeats"), "stack", true, x, y);
                y = slider(f, T.t("Messages kept"), "history", 500, 100, 2000, 100, x, y);
            }
            case "tab-list" -> {
                y = option(f, T.t("Ping as a number"), "ping", true, x, y);
                y = slider(f, T.t("Size"), "scale", 1, 0.5f, 1.5f, 0.05f, x, y);
                y = slider(f, T.t("Rows"), "rows", 25, 20, 40, 1, x, y);
            }
            case "freelook" -> y = note(T.t("Hold %s to look around. Change the key in Minecraft's controls.", Overgrove.FREELOOK_KEY.getTranslatedKeyMessage().getString()), x, y);
            case "motion-blur" -> y = slider(f, T.t("Strength"), "power", 0.5f, 0, 1, 0.05f, x, y);
            case "capes", "hats", "wings" -> {
                String[] ids = f.id.equals("capes") ? Cosmetics.CAPE_IDS : f.id.equals("hats") ? Cosmetics.HAT_IDS : Cosmetics.WING_IDS;
                String[] names = f.id.equals("capes") ? Cosmetics.CAPE_NAMES : f.id.equals("hats") ? Cosmetics.HAT_NAMES : Cosmetics.WING_NAMES;
                y = choices(f, "design", ids, names, x, y);
                y = note(f.id.equals("capes") ? T.t("An elytra hides it.") : f.id.equals("hats") ? T.t("A helmet hides it.") : T.t("An elytra hides them."), x, y);
                y = note(T.t("Only you see this for now."), x, y);
            }
            case "emotes" -> {
                y = choices(f, "emote", Emotes.IDS, Emotes.NAMES, x, y);
                y = note(T.t("In the game, press %s to choose one. Moving or hitting ends it.", Overgrove.EMOTE_KEY.getTranslatedKeyMessage().getString()), x, y);
                y = note(T.t("Only you see this for now."), x, y);
            }
            case "panorama" -> {
                y = choices(f, "source", Panorama.IDS, new String[] {"Minecraft's", "Your picture"}, x, y);
                if (Extras.choice(f, "source", Panorama.IDS).equals("picture")) {
                    y = action(T.t("Choose picture"), null, x, y, Panorama::choose);
                    if (Panorama.message != null) y = note(Panorama.message, x, y);
                }
                y = slider(f, T.t("Turning speed"), "speed", 1, 0, 4, 0.1f, x, y);
                y = slider(f, T.t("Starting view"), "view", 0, 0, 360, 5, x, y);
                y = slider(f, T.t("Darkness"), "dim", 0, 0, 0.8f, 0.05f, x, y);
                y = option(f, T.t("Blur"), "blur", false, x, y);
            }
            case "shaders" -> {
                if (!Shaders.installed()) return note(T.t("Iris is not installed. You can add it to this game in the launcher."), x, y);
                if (!f.on) return note(T.t("Turn it on to switch shaders here."), x, y);
                boolean on = Shaders.enabled();
                y = action(on ? T.t("Turn shaders off") : T.t("Turn shaders on"), null, x, y, () -> Shaders.enable(!on));
                var packs = Shaders.packs();
                if (packs.isEmpty()) y = note(T.t("Put shader packs in the shaderpacks folder first."), x, y);
                String now = on ? Shaders.current() : "";
                for (String pack : packs) y = action(Draw.cut(pack.replace(".zip", ""), dw - 110, 14, false), pack.equals(now) ? "check" : "cube", x, y, () -> Shaders.use(pack));
                if (Shaders.problem != null) y = note(Shaders.problem, x, y);
            }
            case "fog" -> y = slider(f, T.t("Fog amount"), "amount", 0.5f, 0, 2, 0.05f, x, y);
            case "low-shield" -> y = slider(f, T.t("Shield height"), "height", 0.5f, 0, 1, 0.05f, x, y);
            case "reconnect" -> y = note(T.t("After a dropped connection, the disconnect screen counts down and joins again, up to 5 times. Never after a kick or a ban."), x, y);
            case "low-fps-helper" -> {
                y = slider(f, T.t("Warn below"), "fps", 30, 15, 60, 5, x, y);
                var list = Tools.suggestions();
                if (list.isEmpty()) y = note(T.t("Nothing left to suggest."), x, y);
                for (String s : list) y = action(s, "check", x, y, () -> Tools.apply(s));
            }
            case "pack-switcher" -> {
                if (!f.on) return note(T.t("Turn it on to switch packs here."), x, y);
                var packs = Tools.packs();
                if (packs.isEmpty()) y = note(T.t("Put packs in the resourcepacks folder first."), x, y);
                for (var pack : packs) y = action(Draw.cut(pack.getTitle().getString(), dw - 110, 14, false), Tools.packOn(pack) ? "check" : "cube", x, y, () -> Tools.flip(pack));
            }
            case "sound-mixer" -> {
                java.util.Set<String> ids = new java.util.LinkedHashSet<>(Tools.heard);
                ids.addAll(soundKeys(f).stream().map(k -> k.substring(2)).toList());
                if (ids.isEmpty()) y = note(f.on ? T.t("Sounds you hear will be listed here.") : T.t("Turn it on, then play. Sounds you hear will be listed here."), x, y);
                for (String id : ids) y = slider(f, Draw.cut(id.replace("minecraft:", ""), dw - 130, 14, false), "s:" + id, 1, 0, 2, 0.05f, x, y);
            }
            case "coord-tools" -> {
                String here = Tools.place();
                if (!f.on || here == null) return note(f.on ? T.t("Join a world to use these.") : T.t("Turn it on to use these."), x, y);
                y = note(T.t("You are at %s", here), x, y);
                String across = Tools.across();
                if (across != null) y = note(across, x, y);
                y = note(Tools.slime(), x, y);
                y = action(T.t("Copy coordinates"), "edit", x, y, () -> minecraft.keyboardHandler.setClipboard(here));
                // only ever on this click
                y = action(T.t("Share in chat"), "chat", x, y, () -> {
                    if (minecraft.getConnection() != null) minecraft.getConnection().sendChat(here);
                });
            }
            case "music" -> {
                String now = MusicPiece.now();
                y = note(now == null ? T.t("Minecraft is not playing music.") : T.t("Minecraft is playing %s.", now), x, y);
                if (!f.on) return note(T.t("Turn it on to use the controls."), x, y);
                y = action(T.t("Next Minecraft song"), "redo", x, y, MusicPiece::nextSong);
                if (MusicPiece.keys()) {
                    y = note(T.t("Other players on this PC, by the media keys:"), x, y);
                    y = action(T.t("Play or pause"), "play", x, y, () -> MusicPiece.press.accept(MusicPiece.PLAY));
                    y = action(T.t("Next track"), "chevron", x, y, () -> MusicPiece.press.accept(MusicPiece.NEXT));
                    y = action(T.t("Previous track"), "back", x, y, () -> MusicPiece.press.accept(MusicPiece.PREVIOUS));
                }
            }
            case "minimap" -> {
                y = choices(f, "shape", new String[] {"round", "square"}, new String[] {"Round", "Square"}, x, y);
                y = option(f, T.t("Turn with you"), "turn", false, x, y);
                float range = Features.number(f, "range", 48, 32, 72);
                y = slider(f, T.t("Blocks each way"), "range", range, 32, 72, 8, 48, Integer.toString(Math.round(range)), x, y);
                y = option(f, T.t("Coordinates"), "coords", true, x, y);
            }
            case "replays" -> {
                if (!Mods.FLASHBACK) return note(T.t("Flashback is not installed. You can add it in the launcher."), x, y);
                if (!f.on) return note(T.t("Turn it on to use the controls."), x, y);
                if (minecraft.level != null && !Mods.watching()) {
                    boolean on = Mods.recording();
                    y = action(on ? T.t("Stop recording") : T.t("Start recording"), on ? "check" : "play", x, y, () -> change(() -> Mods.record(!on)));
                }
                y = action(T.t("Open replays"), "chevron", x, y, () -> Mods.openReplays(this));
            }
            case "voice-chat" -> {
                if (!Mods.VOICE) return note(T.t("Simple Voice Chat is not installed. You can add it in the launcher."), x, y);
                if (!f.on) return note(T.t("Turn it on to use the controls."), x, y);
                boolean quiet = Mods.muted(), can = Mods.canTurnOff(), gone = can && Mods.off();
                y = action(quiet ? T.t("Unmute yourself") : T.t("Mute yourself"), "sound", x, y, () -> change(() -> Mods.mute(!quiet)));
                if (!can) y = note(T.t("Voice chat is not set up yet or not connected here."), x, y);
                else y = action(gone ? T.t("Turn voice chat on") : T.t("Turn voice chat off"), gone ? "play" : "check", x, y, () -> change(() -> Mods.turnOff(!gone)));
                y = action(T.t("Voice settings"), "chevron", x, y, () -> Mods.voiceSettings(this));
                y = action(T.t("Player volumes"), "chevron", x, y, Mods::volumes);
            }
            case "safe-start" -> {
                y = note(T.t("After a crash, the next start runs with our features off. Streamer mode and the nick hider stay as set."), x, y);
                if (Safe.active()) y = action(T.t("Turn them on again"), "check", x, y, Safe::resume);
            }
            case "friends-list", "game-invites" -> {
                y = note(T.t("Works while the Overgrove launcher is open, with friends turned on there. Press %s to open it.", Overgrove.FRIENDS_KEY.getTranslatedKeyMessage().getString()), x, y);
                if (!f.on) return note(T.t("Turn it on to use it."), x, y);
                y = action(T.t("Open friends"), "friends", x, y, () -> Friends.open(this));
            }
            case "tour" -> y = action(T.t("Show the tour"), "info", x, y, () -> Card.tour(this));
            case "nick-hider" -> {
                y = label(T.t("Shown name"), x, y);
                Draw.box(x, y, 180, 32, 12, Ui.theme.sunk());
                Draw.mid(renaming == f ? typed + "|" : Extras.nickName(f), x + 12, y + 16, 14, false, Ui.theme.text());
                Runnable edit = () -> type(f, "", s -> Features.set(f, "name", s));
                stop(x, y, 180, 32, 12, edit, null, null);
                hit(x, y, 180, 32, edit);
                y += 44;
            }
            default -> {
            }
        }
        return y;
    }

    private static final String[] EXTRA_KEYS = {"text", "numbers", "shape", "length", "gap", "thick", "outline", "dot", "width", "fill", "fillStrength", "power", "hour",
        "sky", "height", "amount", "smoke", "flames", "explosions", "effects", "crits", "rain", "blocks", "durability", "food", "id", "name",
        "design", "emote", "timeout", "below", "sound", "scale", "bg", "stack", "history", "ping", "rows", "fps", "turn", "range", "coords"};

    /** The sounds this profile has its own loudness for. */
    private static List<String> soundKeys(Features.F f) {
        var at = profile(f) == null ? Features.config.root : Features.config.root.getAsJsonObject("profiles").getAsJsonObject(profile(f));
        List<String> keys = new ArrayList<>();
        if (at.get("features") instanceof com.google.gson.JsonObject all && all.get(f.id) instanceof com.google.gson.JsonObject mine)
            for (String k : mine.keySet()) if (k.startsWith("s:")) keys.add(k);
        return keys;
    }

    private static boolean changed(Features.F f) {
        for (String key : EXTRA_KEYS) if (Features.config.has(profile(f), f.id, key)) return true;
        float dx = f.meta.has("x") ? f.meta.get("x").getAsFloat() : 0, dy = f.meta.has("y") ? f.meta.get("y").getAsFloat() : 0;
        if (f.size != 1 || f.x != dx || f.y != dy || f.back != f.backDefault() || !soundKeys(f).isEmpty() || Math.abs(f.opacity - 0.7f) > 0.001f || !f.shadow || f.color != 0) return true;
        return !Features.flag(f, "time", true) || !Features.flag(f, "day", true) || !Features.flag(f, "session", true) || Features.flag(f, "stopwatch", false)
            || Features.number(f, "strength", 3, 1.5f, 12) != 3 || !Features.flag(f, "title", true) || !Features.flag(f, "pause", true);
    }

    private void resetAll(Features.F f) {
        change(() -> {
            Features.config.reset(profile(f), f.id);
            for (String key : new String[] {"time", "day", "session", "stopwatch", "strength", "title", "pause"}) Features.config.remove(profile(f), f.id, key);
            for (String key : EXTRA_KEYS) Features.config.remove(profile(f), f.id, key);
            for (String key : soundKeys(f)) Features.config.remove(profile(f), f.id, key);
            Features.touched();
        });
    }

    private void detailPanel() {
        Features.F f = detail;
        var g = Draw.g;
        top = py;
        bottom = py + ph;
        g.enableScissor(Draw.px(px), Draw.px(py), Draw.px(px + pw), Draw.px(py + ph));
        try {
            Draw.shadow(dx, py, dw, ph, 22);
            Draw.box(dx, py, dw, ph, 22, Background.themed() ? Ui.theme.panel() : Ui.alpha(Ui.theme.solid(), 0.96f));
            float x = dx + 24;
            boolean hover = over(x - 6, py + 22, 32, 32);
            if (hover) Draw.box(x - 6, py + 22, 32, 32, 12, Ui.theme.hover());
            Draw.icon("back", x, py + 28, 20, Ui.theme.text());
            hit(x - 6, py + 22, 32, 32, () -> go(page, null));
            stop(x - 6, py + 22, 32, 32, 12, () -> go(page, null), null, null);
            line(f.name, x + 36, py + 38, dw - 140, 16, true, Ui.theme.text());
            toggle(f, dx + dw - 62, py + 27);
            top = py + 64;
            bottom = py + ph - 8;
            Draw.clipTop = top;
            Draw.clipBottom = bottom;
            g.enableScissor(Draw.px(dx), Draw.px(top), Draw.px(dx + dw), Draw.px(bottom));
            try {
                float from = top - side, y = from;
                y += Draw.wrap(f.about, x, y, dw - 48, 14, 5, Ui.theme.muted()) + 12;
                if (f.hud && Hud.piece(f) != null) {
                    preview(f, x, y, dw - 48, 150);
                    y += 162;
                }
                if (f.id.equals("crosshair")) {
                    crosshairPreview(x, y, dw - 48, 120);
                    y += 132;
                }
                if (Preview.wants(f)) {
                    player(f, x, y, dw - 48, 230);
                    y += 242;
                }
                sideTall = (int) (settings(f, x, y) - from) + 8;
            } finally {
                g.disableScissor();
            }
            Draw.clipTop = 0;
            Draw.clipBottom = 100000;
            sideView = (int) (bottom - top);
            side = Math.clamp(side, 0, Math.max(0, sideTall - sideView));
        } finally {
            g.disableScissor();
        }
    }

    /** The player wearing it, turning. */
    private void player(Features.F f, float x, float y, float w, float h) {
        Draw.box(x, y, w, h, 16, Ui.theme.sunk());
        float k = Draw.u / Draw.guiScale();
        // the picture is placed in Minecraft's own units, which our scaled drawing does not reach
        if (!Preview.draw(Draw.g, f, Math.round((x + 4) * k), Math.round((y + 4) * k), Math.round((x + w - 4) * k), Math.round((y + h - 4) * k))) {
            Draw.centred(T.t("No preview"), x, y + h / 2 - 9, w, 14, false, Ui.theme.muted());
        }
    }

    private float settings(Features.F f, float x, float y) {
        if (changed(f)) {
            Draw.mid(T.t("Changed"), x, y + 22, 12.5f, false, Ui.theme.muted());
            float w = needed(T.t("Reset"), "reset", false);
            stop(x + dw - 48 - w, y + 6, w, 32, 12, () -> resetAll(f), null, null);
            button(T.t("Reset"), "reset", x + dw - 48 - w, y + 6, w, false, () -> resetAll(f));
            y += 44;
        }
        String why = held(f);
        if (why != null) y += Draw.wrap(f.ruleOff ? why + ". " + Features.entry.why() : why, x, y, dw - 48, 14, 3, Ui.theme.text()) + 12;
        if (f.careful && Features.server != null && Features.entry == null) {
            boolean yes = Features.config.allowed(Features.server, f.id);
            Draw.toggle(x + dw - 86, y + 11, yes ? 1 : 0);
            hit(x, y + 4, dw - 40, 36, () -> {
                Features.config.allow(Features.server, f.id, !yes);
                Features.touched();
            });
            y = label(T.t("Allow on this server"), x, y);
        }
        if (f.id.equals("title-screen")) {
            y = option(f, T.t("Title screen"), "title", true, x, y);
            y = option(f, T.t("Pause menu"), "pause", true, x, y);
            y = option(f, T.t("Living title screen"), "living", true, x, y);
        }
        if (f.id.equals("zoom")) {
            float by = Features.number(f, "strength", 3, 1.5f, 12);
            y = slider(f, T.t("How close"), "strength", by, 1.5f, 12, 0.5f, 3, by + "x", x, y);
        }
        if (f.id.equals("clock")) {
            y = option(f, T.t("Time of day"), "time", true, x, y);
            y = option(f, T.t("Game day"), "day", true, x, y);
            y = option(f, T.t("Session time"), "session", true, x, y);
            y = option(f, T.t("Stopwatch"), "stopwatch", false, x, y);
            float w = button(Hud.watching() ? T.t("Stop") : T.t("Start"), null, x, y + 6, 0, false, Hud::watch);
            button(T.t("Reset"), null, x + w + 8, y + 6, 0, false, Hud::watchReset);
            y += 44;
        }
        if (f.id.equals("waypoints")) {
            button(T.t("Manage waypoints"), "pin", x, y + 6, 0, false, () -> go("Waypoints", null));
            y += 44;
        }
        y = extras(f, x, y);
        if (f.hud && Hud.piece(f) != null) {
            y = slider(f, T.t("Size"), "size", f.size, 0.5f, 3, 0.05f, 1, Math.round(f.size * 100) + "%", x, y);
            y = option(f, T.t("Background"), "back", f.backDefault(), x, y);
            y = slider(f, T.t("Background strength"), "opacity", f.opacity, 0, 1, 0.05f, 0.7f, Math.round(f.opacity * 100) + "%", x, y);
            y = option(f, T.t("Text shadow"), "shadow", true, x, y);
            y = label(T.t("Text color"), x, y);
            for (int i = -1; i < Overgrove.COLORS.length; i++) {
                int color = i < 0 ? 0 : Overgrove.COLORS[i];
                float sx = x + (i + 1) * 34;
                if (f.color == color) Draw.box(sx - 3, y - 3, 30, 30, 15, Ui.theme.accent());
                stop(sx, y, 24, 24, 12, () -> change(() -> Features.set(f, "color", color == 0 ? "" : hex(color))), null, null);
            Draw.box(sx, y, 24, 24, 12, i < 0 ? Ui.theme.text() : color);
                if (i < 0) Draw.mid("A", sx + 12 - Draw.width("A", 14, true) / 2, y + 12, 14, true, 0xFF1A1420);
                hit(sx - 4, y - 4, 32, 32, () -> change(() -> Features.set(f, "color", color == 0 ? "" : hex(color))));
            }
            y += 36;
            Draw.box(x, y, 132, 32, 12, Ui.theme.sunk());
            Draw.mid(renaming == f ? typed + "|" : f.color == 0 ? "#RRGGBB" : hex(f.color), x + 12, y + 16, 14, false, f.color == 0 && renaming != f ? Ui.theme.muted() : Ui.theme.text());
            if (f.color != 0) Draw.box(x + 140, y + 4, 24, 24, 12, f.color);
            hit(x, y, 132, 32, () -> type(f, "#", s -> {
                if (s.matches("#?[0-9a-fA-F]{6}")) Features.set(f, "color", "#" + s.replace("#", ""));
            }));
            y += 44;
        }
        return y;
    }

    private static String hex(int color) {
        return String.format("#%06X", color & 0xFFFFFF);
    }

    // ---- other pages ----

    private void type(Object what, String start, java.util.function.Consumer<String> to) {
        stopTyping();
        renaming = what;
        typed = start;
        typedTo = to;
    }

    private void stopTyping() {
        if (typed == null) return;
        String value = typed;
        var to = typedTo;
        typed = null;
        typedTo = null;
        renaming = null;
        if (!value.isBlank()) to.accept(value);
    }

    private float waypoints(float from) {
        List<Overgrove.Point> points = Overgrove.here();
        if (points == null || points.isEmpty()) {
            Draw.icon("pin", cx + cw / 2 - 20, cy + ch / 2 - 56, 40, soft(Ui.theme.muted(), 0.6f));
            Draw.centred(T.t("No waypoints here yet."), cx, cy + ch / 2 - 4, cw, 16, true, Ui.theme.text());
            Draw.centred(T.t("Close this and press the waypoint key."), cx, cy + ch / 2 + 24, cw, 14, false, Ui.theme.muted());
            return 0;
        }
        float y = from;
        Draw.box(cx, from, cw, points.size() * 52, 16, Ui.theme.sunk());
        for (Overgrove.Point p : points) {
            Draw.box(cx + 16, y + 16, 20, 20, 10, Overgrove.COLORS[p.color]);
            hit(cx + 8, y + 8, 36, 36, () -> {
                p.color = (p.color + 1) % Overgrove.COLORS.length;
                Overgrove.savePoints();
            });
            Draw.fit(renaming == p ? typed + "|" : p.name, cx + 52, y + 17, cw - 250, 14, false, p.shown ? Ui.theme.text() : Ui.theme.muted());
            hit(cx + 48, y, cw - 248, 52, () -> type(p, p.name, s -> {
                p.rename(s);
                Overgrove.savePoints();
            }));
            float del = cx + cw - 12 - Math.max(84, needed(deleting == p ? T.t("Sure?") : T.t("Delete"), null, deleting == p));
            buttonBefore(p.shown ? T.t("Hide") : T.t("Show"), del - 4, y + 10, 80, false, () -> {
                p.shown = !p.shown;
                Overgrove.savePoints();
            });
            buttonBefore(deleting == p ? T.t("Sure?") : T.t("Delete"), cx + cw - 12, y + 10, 84, deleting == p, () -> {
                if (deleting == p) {
                    points.remove(p);
                    Overgrove.savePoints();
                    deleting = null;
                } else {
                    deleting = p;
                }
            });
            y += 52;
        }
        return y - from;
    }

    private float profiles(float from) {
        float y = from;
        String here = Features.server;
        Draw.fit(here == null ? T.t("A profile keeps what is on, where it sits and how it looks.") : Features.streamer ? T.t("On a server") : T.t("This server: %s", here), cx, y, cw, 14, false, Ui.theme.muted());
        y += 30;
        List<String> names = new ArrayList<>();
        names.add(null);
        names.addAll(Features.config.profiles());
        for (String name : names) {
            boolean active = Objects.equals(name, Features.profile);
            List<String> servers = name == null ? List.of() : Features.config.servers(name);
            Draw.box(cx, y, cw, 64, 16, Ui.theme.sunk());
            if (active) Draw.icon("check", cx + 16, y + 22, 20, Ui.theme.accent());
            String label = name == null ? T.t("Default") : renaming == name ? typed + "|" : name;
            Draw.fit(label, cx + 48, y + 12, cw - 360, 16, true, Ui.theme.text());
            Draw.fit(name == null ? T.t("Everywhere else") : servers.isEmpty() ? T.t("No servers yet") : Features.streamer ? T.t("%d servers", servers.size()) : String.join(", ", servers),
                cx + 48, y + 36, cw - 360, 12.5f, false, Ui.theme.muted());
            float end = buttonBefore(active ? T.t("In use") : T.t("Use now"), cx + cw - 12, y + 16, 84, false, () -> {
                Features.profile = name;
                Features.refresh();
            });
            if (name != null) {
                end = buttonBefore(deleting == name ? T.t("Sure?") : T.t("Delete"), end - 8, y + 16, 72, deleting == name, () -> {
                    if (deleting != name) {
                        deleting = name;
                        return;
                    }
                    Features.config.removeProfile(name);
                    if (active) Features.profile = null;
                    deleting = null;
                    Features.touched();
                });
                if (here != null) {
                    boolean has = name.equals(Features.config.profileFor(here));
                    buttonBefore(has ? T.t("Forget server") : T.t("Use here"), end - 8, y + 16, 116, false, () -> {
                        Features.config.assign(here, has ? null : name);
                        Features.profile = Features.config.profileFor(here);
                        Features.touched();
                    });
                }
            }
            y += 72;
        }
        button(T.t("New profile from this one"), null, cx, y, 0, false, () -> {
            int n = 2;
            while (Features.config.profiles().contains(T.t("Profile %d", n))) n++;
            String name = T.t("Profile %d", n);
            Features.config.addProfile(name, Features.profile);
            if (here != null) Features.config.assign(here, name);
            Features.profile = name;
            Features.touched();
        });
        return y + 40 - from;
    }

    /** A row of choices with the one in use marked; returns where the next thing goes. */
    private float pills(String[] names, int chosen, java.util.function.IntConsumer pick, float left, float y) {
        float x = left;
        for (int i = 0; i < names.length; i++) {
            int n = i;
            boolean now = i == chosen;
            float w = Draw.width(names[i], 14, true) + (now ? 56 : 32);
            if (x > left && x + w > cx + cw) {
                x = left;
                y += 40;
            }
            stop(x, y, w, 32, 12, () -> pick.accept(n), null, null);
            if (now) {
                Draw.box(x - 2, y - 2, w + 4, 36, 14, Ui.theme.accent());
                Draw.box(x, y, w, 32, 12, Ui.theme.solid());
            }
            box(x, y, w, 32, 12, now || over(x, y, w, 32) ? Ui.theme.hover() : Ui.theme.sunk());
            if (now) Draw.icon("check", x + 12, y + 8, 16, Ui.theme.text());
            Draw.centred(names[i], x + (now ? 24 : 0), y + 7, w - (now ? 24 : 0), 14, true, Ui.theme.text());
            hit(x, y, w, 32, () -> pick.accept(n));
            x += w + 10;
        }
        return y + 44;
    }

    private float range(String label, String key, float value, float min, float max, float y) {
        float x = cx + 100, w = Math.max(80, Math.min(360, cw - 160)), at = (value - min) / (max - min);
        Draw.mid(label, cx, y + 16, 14, false, Ui.theme.text());
        Draw.box(x, y + 14, w, 4, 2, Ui.theme.off());
        Draw.box(x, y + 14, w * at, 4, 2, Ui.theme.accent());
        Draw.box(x + (w - 16) * at, y + 8, 16, 16, 8, 0xFFFFFFFF);
        Draw.mid(Math.round(value * 100) + "%", x + w + 12, y + 16, 14, false, Ui.theme.muted());
        stop(x - 8, y, w + 16, 32, 12, null, null, n -> Background.set(key, Math.round(Math.clamp(value + n * 0.05f, min, max) * 100) / 100.0));
        if (y >= top && y + 32 <= bottom) hits.add(new Hit(x - 4, y, w + 8, 32, mouse -> {
            float v = min + (float) Math.clamp((mouse - x - 8) / (w - 16), 0, 1) * (max - min);
            Background.set(key, Math.round(v * 100) / 100.0);
        }, true));
        return y + 36;
    }

    private float bgHue = 0.8f, bgBright = 0.3f;

    private float background(float from) {
        float y = from;
        Draw.text(T.t("Background"), cx, y, 14, true, Ui.theme.text());
        y += 31;
        String mode = Background.mode;
        y = pills(new String[] {T.t("Glass"), T.t("Accent color"), T.t("Custom color"), T.t("Own picture")}, java.util.Arrays.asList(Background.IDS).indexOf(mode),
            i -> Features.put("background", Background.IDS[i]), cx, y);
        if (Background.themed()) return y + 8;
        if (mode.equals("custom")) {
            Draw.box(cx, y, 132, 32, 12, Ui.theme.sunk());
            boolean typing = "background".equals(renaming) && typed != null;
            Draw.text(typing ? typed + "|" : hex(Background.color), cx + 12, y + 7, 14, false, Ui.theme.text());
            Draw.box(cx + 142, y + 4, 24, 24, 12, Background.color);
            hit(cx, y, 132, 32, () -> type("background", "#", t -> {
                if (t.matches("#?[0-9a-fA-F]{6}")) Background.set("color", "#" + t.replace("#", ""));
            }));
            y += 44;
            java.util.function.Supplier<String> picked = () -> hex(net.minecraft.util.Mth.hsvToRgb(bgHue, 0.6f, 0.05f + 0.95f * bgBright));
            y = strip(T.t("Hue"), y, bgHue, 0, at -> {
                bgHue = Math.min(0.999f, at);
                Background.set("color", picked.get());
            }, true);
            y = strip(T.t("Brightness"), y, bgBright, bgHue, at -> {
                bgBright = at;
                Background.set("color", picked.get());
            }, false);
            y += 8;
        }
        if (mode.equals("picture")) {
            y = pills(new String[] {T.t("Choose picture")}, -1, i -> Background.choose(), cx, y);
            if (Background.message != null) y += Draw.wrap(Background.message, cx, y, cw, 14, 3, Ui.theme.text()) + 10;
            var bg = Config.object(Features.config.root, "bg");
            y = pills(new String[] {T.t("Fill"), T.t("Fit")}, bg.has("fit") && bg.get("fit").getAsBoolean() ? 1 : 0, i -> Background.set("fit", i == 1), cx, y);
            y = pills(new String[] {T.t("Left"), T.t("Center"), T.t("Right")}, (int) Background.number("x", 1, 0, 2), i -> Background.set("x", i), cx, y);
            y = pills(new String[] {T.t("Top"), T.t("Middle"), T.t("Bottom")}, (int) Background.number("y", 1, 0, 2), i -> Background.set("y", i), cx, y);
        }
        if (mode.equals("glass")) y = range(T.t("Dim"), "dim", Background.dim, 0.6f, 0.9f, y);
        if (mode.equals("picture")) y = range(T.t("Dim"), "picture-dim", Background.dim, 0.78f, 0.95f, y);
        if (mode.equals("accent")) y = range(T.t("Depth"), "depth", Background.depth, 0.5f, 0.9f, y);
        if (mode.equals("accent") || mode.equals("custom")) y = range(T.t("Strength"), "strength", Background.strength, 0.75f, 1, y);
        Draw.mid(T.t("Blur"), cx, y + 16, 14, false, Ui.theme.text());
        Draw.toggle(cx + cw - 54, y + 5, Background.blur ? 1 : 0);
        Runnable flip = () -> Background.set("blur", !Background.blur);
        stop(cx + cw - 58, y, 46, 32, 12, flip, null, null);
        hit(cx, y, cw, 32, flip);
        y += 40;
        if (Background.changed()) {
            button(T.t("Reset"), "reset", cx, y, 0, false, Background::reset);
            y += 40;
        }
        return y + 8;
    }

    private float themes(float start) {
        float from = background(start);
        Draw.text(T.t("Themes"), cx, from, 14, true, Ui.theme.text());
        from += 31;
        int cols = cw < 520 ? 2 : 4;
        float w = (cw - 12 * (cols - 1)) / cols;
        for (int i = 0; i < Ui.THEMES.length; i++) {
            Ui.Theme t = Ui.THEMES[i];
            float x = cx + i % cols * (w + 12), y = from + i / cols * 124;
            boolean now = Background.themed() && t.id().equals(Ui.theme.id());
            if (now) Draw.box(x - 2, y - 2, w + 4, 116, 18, t.accent());
            Draw.box(x, y, w, 112, 16, t.panel());
            Draw.fit(t.name(), x + 12, y + 12, w - (now ? 44 : 24), 16, true, t.text());
            if (now) Draw.icon("check", x + w - 28, y + 14, 16, t.text());
            Draw.box(x + 12, y + 44, w - 24, 56, 12, t.sunk());
            Draw.box(x + 24, y + 56, Math.min(64, w - 48), 12, 6, t.accent());
            Draw.box(x + 24, y + 78, w - 48, 8, 4, t.off());
            hit(x, y, w, 112, () -> {
                Features.put("theme", t.id());
                Features.put("background", "theme");
            });
        }
        float y = accents(from + (Ui.THEMES.length + cols - 1) / cols * 124 + 8);
        String key = "font-" + Ui.theme.id();
        Draw.box(cx, y, cw, 56, 16, Ui.theme.sunk());
        Draw.fit(T.t("Modern font on screen pieces"), cx + 16, y + 18, cw - 90, 14, false, Ui.theme.text());
        Draw.toggle(cx + cw - 54, y + 17, Fonts.modern() ? 1 : 0);
        hit(cx, y, cw, 56, () -> Features.put(key, Fonts.modern() ? "pixel" : "modern"));
        y += 68;
        y += Draw.wrap(T.t("High contrast is made for color blindness. Bigger text and less motion are under Comfort."), cx, y, cw, 12.5f, 3, Ui.theme.muted());
        return y - start;
    }

    private static final int[] ACCENTS = {0xFFFFC0F5, 0xFF8FD3FF, 0xFF9BE28F, 0xFFFFC27A, 0xFFC7B2FF, 0xFFFF9A9A, 0xFF7FE0CE, 0xFFF5E27A};
    private float hue = -1, bright = 1;

    private static String accent() {
        return Features.config.root.get("look") instanceof com.google.gson.JsonObject o && o.get("accent") != null ? o.get("accent").getAsString() : "";
    }

    private static void accent(String hex) {
        var look = Features.config.root.get("look") instanceof com.google.gson.JsonObject o ? o : new com.google.gson.JsonObject();
        if (hex.isEmpty()) look.remove("accent");
        else look.addProperty("accent", hex);
        Features.config.root.add("look", look);
        Features.touched();
    }

    private float accents(float y) {
        String own = accent();
        Draw.text(T.t("Accent color"), cx, y, 14, true, Ui.theme.text());
        y += 31;
        String same = T.t("Same as the theme");
        float wide = Draw.width(same, 14, true) + 32;
        stop(cx, y, wide, 32, 12, () -> accent(""), null, null);
        box(cx, y, wide, 32, 12, own.isEmpty() ? Ui.theme.hover() : Ui.theme.sunk());
        Draw.centred(same, cx, y + 7, wide, 14, own.isEmpty(), Ui.theme.text());
        hit(cx, y, wide, 32, () -> accent(""));
        for (int i = 0; i < ACCENTS.length; i++) {
            int color = ACCENTS[i];
            String hex = hex(color);
            float x = cx + wide + 12 + i * 36;
            stop(x, y, 32, 32, 16, () -> accent(hex), null, null);
            if (hex.equalsIgnoreCase(own)) Draw.box(x, y, 32, 32, 16, Ui.theme.text());
            Draw.box(x + 3, y + 3, 26, 26, 13, color);
            hit(x, y, 32, 32, () -> accent(hex));
        }
        y += 44;
        Draw.box(cx, y, 132, 32, 12, Ui.theme.sunk());
        boolean typing = "accent".equals(renaming) && typed != null;
        Draw.text(typing ? typed + "|" : own.isEmpty() ? "#RRGGBB" : own, cx + 12, y + 7, 14, false, own.isEmpty() && !typing ? Ui.theme.muted() : Ui.theme.text());
        Draw.box(cx + 142, y + 4, 24, 24, 12, Ui.theme.accent());
        hit(cx, y, 132, 32, () -> type("accent", "#", t -> {
            if (t.matches("#?[0-9a-fA-F]{6}")) accent("#" + t.replace("#", ""));
        }));
        y += 44;
        if (hue < 0) hue = 0.85f;
        Runnable pick = () -> accent(hex(net.minecraft.util.Mth.hsvToRgb(hue, 0.55f, 0.15f + 0.85f * bright)));
        y = strip(T.t("Hue"), y, hue, 0, at -> {
            hue = Math.min(0.999f, at);
            pick.run();
        }, true);
        y = strip(T.t("Brightness"), y, bright, hue, at -> {
            bright = at;
            pick.run();
        }, false);
        return y + 8;
    }

    /** A bar of colours to pick along; of: the hue a brightness bar shows. */
    private float strip(String text, float y, float value, float of, java.util.function.Consumer<Float> take, boolean isHue) {
        float x = cx + 100, w = Math.min(360, cw - 100);
        Draw.text(text, cx, y + 6, 14, false, Ui.theme.text());
        if (isHue) Art.hues(Draw.g, Draw.px(x), Draw.px(y + 10), Draw.px(w), Draw.px(12), Ui.faded(0xFFFFFFFF));
        else Art.ramp(Draw.g, Draw.px(x), Draw.px(y + 10), Draw.px(w), Draw.px(12), Ui.faded(0xFF000000 | net.minecraft.util.Mth.hsvToRgb(of, 0.55f, 1)));
        Draw.box(x + value * w - 8, y + 8, 16, 16, 8, 0xFFFFFFFF);
        java.util.function.DoubleConsumer pick = mouse -> take.accept((float) Math.clamp((mouse - x) / w, 0, 1));
        if (y >= top && y + 32 <= bottom) hits.add(new Hit(x - 8, y, w + 16, 32, pick, true));
        return y + 34;
    }

    private float keys(float from) {
        Map<String, List<KeyMapping>> bound = new LinkedHashMap<>();
        for (KeyMapping k : minecraft.options.keyMappings) {
            // the F3 combinations share keys on purpose
            if (!k.isUnbound() && k.getCategory() != KeyMapping.Category.DEBUG) bound.computeIfAbsent(k.saveString(), s -> new ArrayList<>()).add(k);
        }
        float y = from;
        button(T.t("Open controls"), "key", cx, y, 0, false, () -> minecraft.gui.setScreen(new KeyBindsScreen(this, minecraft.options)));
        y += 44;
        int found = 0;
        for (List<KeyMapping> same : bound.values()) {
            if (same.size() < 2) continue;
            // only conflicts with our own keys matter to someone looking here, so they are marked
            boolean ours = same.stream().anyMatch(k -> Arrays.asList(Overgrove.KEYS).contains(k));
            StringJoiner names = new StringJoiner(", ");
            for (KeyMapping k : same) names.add(Component.translatable(Overgrove.keyLabel(k.getName())).getString());
            Draw.fit(same.getFirst().getTranslatedKeyMessage().getString() + ": " + names, cx, y, cw, 14, ours, ours ? Ui.theme.text() : Ui.theme.muted());
            y += 24;
            found++;
        }
        if (found == 0) {
            Draw.text(T.t("No key is used twice."), cx, y, 14, false, Ui.theme.muted());
            y += 24;
        }
        y += 12;
        Draw.text(T.t("Our keys"), cx, y, 16, true, Ui.theme.text());
        y += 32;
        Draw.box(cx, y, cw, Overgrove.KEYS.length * 36 + 8, 16, Ui.theme.sunk());
        y += 4;
        for (KeyMapping k : Overgrove.KEYS) {
            Draw.fit(k.getName().replace("Overgrove ", ""), cx + 16, y + 9, cw - 160, 14, false, Ui.theme.text());
            Draw.fit(k.getTranslatedKeyMessage().getString(), cx + cw - 130, y + 9, 120, 14, false, Ui.theme.muted());
            y += 36;
        }
        return y + 4 - from;
    }

    // ---- input ----

    @Override
    public boolean mouseClicked(MouseButtonEvent e, boolean again) {
        if (e.button() != InputConstants.MOUSE_BUTTON_LEFT) return false;
        double x = e.x() * Draw.guiScale() / Draw.u, y = e.y() * Draw.guiScale() / Draw.u;
        // the last drawn is on top
        for (int i = hits.size() - 1; i >= 0; i--) {
            Hit h = hits.get(i);
            if (in(x, y, h.x, h.y, h.w, h.h)) {
                Object armed = deleting;
                if (h.slides) {
                    Editor.keep();
                    sliding = h;
                    held = slides.get(h);
                }
                pressX = (float) x;
                pressY = (float) y;
                pressAt = System.nanoTime();
                focus = -1;
                h.at.accept(x);
                // any other click takes the question back
                if (deleting == armed) deleting = null;
                return true;
            }
        }
        stopTyping();
        return true;
    }

    @Override
    public boolean mouseDragged(MouseButtonEvent e, double ddx, double ddy) {
        if (sliding == null) return false;
        sliding.at.accept(e.x() * Draw.guiScale() / Draw.u);
        return true;
    }

    @Override
    public boolean mouseReleased(MouseButtonEvent e) {
        if (held != null) releasedAt = System.nanoTime();
        held = null;
        sliding = null;
        return true;
    }

    @Override
    public boolean mouseScrolled(double x, double y, double sx, double sy) {
        if (detail != null && x * Draw.guiScale() / Draw.u >= dx) side = Math.clamp(side - (int) (sy * 48), 0, Math.max(0, sideTall - sideView));
        else scroll = Math.clamp(scroll - (int) (sy * 48), 0, Math.max(0, tall - view));
        return true;
    }

    @Override
    public boolean charTyped(CharacterEvent e) {
        if (!e.isAllowedChatCharacter()) return false;
        if (typed != null) {
            if (typed.length() < 32) typed += e.codepointAsString();
        } else if (search.length() < 32) {
            search += e.codepointAsString();
            detail = null;
            scroll = 0;
        }
        return true;
    }

    @Override
    public void onClose() {
        if (!Ui.motion()) super.onClose();
        else if (closingAt == 0) closingAt = System.nanoTime();
    }

    @Override
    public void tick() {
        if (closingAt != 0 && (closingAt < 0 || System.nanoTime() - closingAt >= 110_000_000L)) super.onClose();
    }

    private void move(int by) {
        if (stops.isEmpty()) return;
        focus = focus < 0 ? by > 0 ? 0 : stops.size() - 1 : Math.floorMod(focus + by, stops.size());
        Stop s = stops.get(focus);
        // brought into view: the positions already have the scrolling in them
        float from = detail != null ? py + 64 : cy, to = detail != null ? py + ph - 8 : cy + ch;
        int shift = s.y < from + 6 ? (int) (s.y - from - 6) : s.y + s.h > to - 6 ? (int) (s.y + s.h - to + 6) : 0;
        if (detail != null) side = Math.clamp(side + shift, 0, Math.max(0, sideTall - sideView));
        else scroll = Math.clamp(scroll + shift, 0, Math.max(0, tall - view));
    }

    @Override
    public boolean keyPressed(KeyEvent e) {
        Stop at = focus >= 0 && focus < stops.size() ? stops.get(focus) : null;
        if (e.hasControlDown() && (e.key() == InputConstants.KEY_Z || e.key() == InputConstants.KEY_Y)) {
            if (e.key() == InputConstants.KEY_Y || e.hasShiftDown()) Editor.back(Editor.redo, Editor.undo);
            else Editor.back(Editor.undo, Editor.redo);
            return true;
        }
        if (typed == null) {
            if (e.key() == InputConstants.KEY_DOWN || e.key() == InputConstants.KEY_UP) {
                move(e.key() == InputConstants.KEY_DOWN ? 1 : -1);
                return true;
            }
            if (at != null && (e.key() == InputConstants.KEY_RETURN || e.key() == InputConstants.KEY_SPACE && search.isEmpty())) {
                if (at.enter != null) at.enter.run();
                return true;
            }
            if (e.key() == InputConstants.KEY_RIGHT || e.key() == InputConstants.KEY_LEFT) {
                int way = e.key() == InputConstants.KEY_RIGHT ? 1 : -1;
                if (at != null && at.step != null) at.step.accept(way);
                else if (way > 0 && at != null && at.right != null) {
                    at.right.run();
                    focus = 0;
                } else if (way < 0 && detail != null) {
                    go(page, null);
                    focus = -1;
                }
                return true;
            }
            if (e.key() == InputConstants.KEY_TAB) {
                int i = Features.categories.indexOf(page);
                go(Features.categories.get(Math.floorMod(i + (e.hasShiftDown() ? -1 : 1), Features.categories.size())), null);
                focus = -1;
                return true;
            }
        }
        if (e.key() == InputConstants.KEY_BACKSPACE) {
            if (typed != null) typed = typed.isEmpty() ? "" : typed.substring(0, typed.length() - 1);
            else if (!search.isEmpty()) search = search.substring(0, search.length() - 1);
            return true;
        }
        if (typed != null && (e.key() == InputConstants.KEY_RETURN || e.isEscape())) {
            stopTyping();
            return true;
        }
        if (e.isEscape() && detail != null) {
            go(page, null);
            return true;
        }
        if (e.isEscape() && !search.isEmpty()) {
            search = "";
            return true;
        }
        if (typed == null && search.isEmpty() && Overgrove.MENU_KEY.matches(e)) {
            onClose();
            return true;
        }
        return super.keyPressed(e);
    }

    @Override
    public void removed() {
        if (behind != null) behind.close();
        behind = null;
        stopTyping();
        Features.save();
    }

    @Override
    public boolean isPauseScreen() {
        return false;
    }
}
