package overgrove;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;

/**
 * What our own screens draw with. They are laid out in units of their own, about 1/720 of the window's height and never
 * under one pixel, whatever the GUI scale is. Between begin and end the picture is in real pixels.
 */
final class Draw {
    static GuiGraphicsExtractor g;
    /** Pixels per unit. */
    static float u = 1;

    /** Title and pause screen: laid out as at 1280x720 and scaled with the window. */
    static boolean scene;

    static void measure() {
        var window = Minecraft.getInstance().getWindow();
        int w = window.getWidth(), h = window.getHeight();
        if (scene) {
            u = Math.min(w / 1280f, h / 720f);
            return;
        }
        u = Math.max(1, h / 720f) * (Features.bigText ? 1.2f : 1);
        u = Math.max(1, Math.min(u, Math.min(w / 720f, h / 440f)));
    }

    static float guiScale() {
        return (float) Minecraft.getInstance().getWindow().getGuiScale();
    }

    static void begin(GuiGraphicsExtractor graphics) {
        g = graphics;
        measure();
        g.pose().pushMatrix();
        g.pose().scale(1 / guiScale());
    }

    static void end() {
        g.pose().popMatrix();
    }

    /** The window in units. */
    static int width() {
        return (int) (Minecraft.getInstance().getWindow().getWidth() / u);
    }

    static int height() {
        return (int) (Minecraft.getInstance().getWindow().getHeight() / u);
    }

    static int px(float units) {
        return Math.round(units * u);
    }

    static double mouseX() {
        var mc = Minecraft.getInstance();
        return mc.mouseHandler.getScaledXPos(mc.getWindow()) * guiScale() / u;
    }

    static double mouseY() {
        var mc = Minecraft.getInstance();
        return mc.mouseHandler.getScaledYPos(mc.getWindow()) * guiScale() / u;
    }

    static void fill(float x, float y, float w, float h, int color) {
        g.fill(px(x), px(y), px(x + w), px(y + h), Ui.faded(color));
    }

    static void box(float x, float y, float w, float h, float r, int color) {
        Ui.round(g, px(x), px(y), px(x + w) - px(x), px(y + h) - px(y), px(r), color);
    }

    static void shadow(float x, float y, float w, float h, float r) {
        Art.shadow(g, px(x), px(y), px(x + w) - px(x), px(y + h) - px(y), px(r), px(24), Ui.faded(0x70000000));
    }

    /** A focus ring or a one-pixel border, two pixels wide. */
    static void ring(float x, float y, float w, float h, float r, int color, int inside) {
        box(x - 2, y - 2, w + 4, h + 4, r + 2, color);
        box(x, y, w, h, r, inside);
    }

    static void icon(String name, float x, float y, float size, int color) {
        if (!name.equals("check")) saw("icon", name, x, y, size, size, y + size / 2);
        Art.icon(g, name, px(x), px(y), px(size), Ui.faded(color));
    }

    static Font font(boolean strong, float size) {
        return font(strong ? Fonts.SEMIBOLD : Fonts.REGULAR, size);
    }

    static Font font(int weight, float size) {
        // one step heavier than asked in our own screens; the title screen's logo and legal line stay
        if (!scene && (weight & Fonts.FIXED) == 0) weight = Math.min(Fonts.SEMIBOLD, weight + 1);
        return Fonts.sized(weight, size, size * u);
    }

    static float width(String s, float size, boolean strong) {
        return font(strong, size).width(s) / u;
    }

    /** y is the top of a line 1.375 times the size high; the capitals sit in its middle, beside icons and switches. */
    /** Text with the middle of its capitals at cy. */
    /** For the layout check of the test mod: kind, words, x, y, w, h, middle line. Empty unless -Dog.layout=true. */
    public static final java.util.List<Object[]> seen = Boolean.getBoolean("og.layout") ? new java.util.ArrayList<>() : null;
    /** What a scrolled list is cut to, so that the check skips what cannot be seen. */
    static float clipTop, clipBottom = 100000;

    static void saw(String kind, String words, float x, float y, float w, float h, float mid) {
        if (seen != null && mid > clipTop && mid < clipBottom) seen.add(new Object[] {kind, words, x, y, w, h, mid});
    }

    static void mid(String s, float x, float cy, float size, boolean strong, int color) {
        mid(s, x, cy, size, strong ? Fonts.SEMIBOLD : Fonts.REGULAR, color);
    }

    static void mid(String s, float x, float cy, float size, int weight, int color) {
        if (seen != null) saw("text", s, x, cy - size * 0.69f, font(weight, size).width(s) / u, size * 1.375f, cy);
        // Inter's capitals are 0.727 of the size; Minecraft puts the baseline seven below the given y
        g.text(font(weight, size), s, px(x), px(cy) + Math.round(size * u * 0.364f) - 7, Ui.faded(color), false);
    }

    /** A box with the leaf shape of our mark's hole: round top left and bottom right, nearly square elsewhere. */
    static void leaf(float x, float y, float w, float h, float big, float small, int color) {
        Ui.leaf(g, px(x), px(y), px(x + w) - px(x), px(y + h) - px(y), px(big), px(small), color);
    }

    static void text(String s, float x, float y, float size, boolean strong, int color) {
        Font font = font(strong, size);
        // Minecraft puts the baseline seven below the given y
        int baseline = px(y + size * 0.69f) + Math.round(size * u * 0.364f);
        if (seen != null) saw("text", s, x, y, font.width(s) / u, size * 1.375f, y + size * 0.69f);
        g.text(font, s, px(x), baseline - 7, Ui.faded(color), false);
    }

    static String cut(String s, float w, float size, boolean strong) {
        Font font = font(strong, size);
        if (font.width(s) <= w * u) return s;
        return font.plainSubstrByWidth(s, (int) (w * u) - font.width("...")).stripTrailing() + "...";
    }

    static void fit(String s, float x, float y, float w, float size, boolean strong, int color) {
        text(cut(s, w, size, strong), x, y, size, strong, color);
    }

    static void centred(String s, float x, float y, float w, float size, boolean strong, int color) {
        text(s, x + (w - width(s, size, strong)) / 2, y, size, strong, color);
    }

    /** The words of s in lines no wider than w; returns the height used. */
    static float wrap(String s, float x, float y, float w, float size, int max, int color) {
        String line = "";
        int lines = 0;
        for (String word : s.split(" ")) {
            String with = line.isEmpty() ? word : line + " " + word;
            if (width(with, size, false) > w && !line.isEmpty()) {
                if (lines == max - 1) {
                    line = with;
                    break;
                }
                text(line, x, y + lines++ * size * 1.35f, size, false, color);
                line = word;
            } else {
                line = with;
            }
        }
        fit(line, x, y + lines * size * 1.35f, w, size, false, color);
        return (lines + 1) * size * 1.35f;
    }

    /** 38 by 22. @param knob 0 off, 1 on, between while it moves */
    static void toggle(float x, float y, float knob) {
        saw("toggle", "", x, y, 38, 22, y + 11);
        box(x, y, 38, 22, 11, mix(Ui.theme.off(), Ui.theme.accent(), knob));
        box(x + 3 + 16 * knob, y + 3, 16, 16, 8, 0xFFFFFFFF);
        // high contrast must not depend on colour alone
        if (knob > 0.5f) icon("check", x + 22, y + 4, 14, 0xFF000000);
    }

    static int mix(int a, int b, float t) {
        int out = 0;
        for (int s = 0; s < 32; s += 8) out |= Math.round((a >>> s & 255) * (1 - t) + (b >>> s & 255) * t) << s;
        return out;
    }
}
