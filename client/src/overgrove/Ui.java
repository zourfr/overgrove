package overgrove;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;

/** Themes and the shapes our screens are made of. */
final class Ui {
    record Theme(String id, String name, int accent, int onAccent, int deep, int panel, int sunk, int hover, int off, int text, int muted, int side, int solid) {
        int card() {
            return sunk;
        }
    }

    static final Theme[] THEMES = themes(T.t("Grove"), T.t("Sky"), T.t("Moss"), T.t("High contrast"));

    private static Theme[] themes(String... names) {
        Theme[] t = new Theme[names.length];
        for (int i = 0; i < t.length; i++) {
            int[] c = Palette.COLORS[i];
            t[i] = new Theme(Palette.IDS[i], names[i], c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7], c[8], c[2], c[3]);
        }
        return t;
    }

    static Theme theme = THEMES[0];
    /** Multiplies every alpha, for fading a screen in. */
    static float fade = 1;

    static void theme(String id) {
        theme = THEMES[0];
        for (Theme t : THEMES) if (t.id.equals(id)) theme = t;
        int accent = theme.accent;
        if (Features.config != null && Features.config.root.get("look") instanceof com.google.gson.JsonObject look && look.get("accent") instanceof com.google.gson.JsonPrimitive own) {
            String hex = own.getAsString();
            if (hex.matches("#?[0-9a-fA-F]{6}")) accent = 0xFF000000 | Integer.parseInt(hex.substring(hex.length() - 6), 16);
        }
        Theme t = theme;
        int own = Palette.readable(accent, t.panel);
        Theme saved = new Theme(t.id, t.name, own, Palette.on(own), t.deep, t.panel, t.sunk, t.hover, t.off, t.text, t.muted, t.side, t.solid);
        Background.read();
        theme = saved;
        if (Background.themed()) return;
        int solid = Palette.NEUTRAL, panel = alpha(solid, Background.dim);
        if (Background.mode.equals("accent") || Background.mode.equals("custom")) {
            int from = Background.mode.equals("custom") ? Background.color : Palette.mix(accent, 0xFF000000, Background.depth);
            solid = Palette.dim(from, Background.strength);
            panel = alpha(solid, Background.strength);
        }
        accent = Palette.readable(accent, solid);
        theme = new Theme(t.id, t.name, accent, Palette.on(accent), solid, panel, Palette.CARD, Palette.CHOSEN, 0x47FFFFFF, Palette.INK, Palette.SOFT, 0x33000000, solid);
    }

    /** The box behind a piece on the screen. */
    static int hud() {
        return theme.solid;
    }

    static boolean motion() {
        var o = Minecraft.getInstance().options;
        // Minecraft has no single "reduced motion" switch; these two sliders at zero are the closest
        return !Features.lessMotion && o.screenEffectScale().get() > 0 && o.panoramaSpeed().get() > 0;
    }

    /** 0 to 1 over 170 ms since a System.nanoTime(), fast at first. */
    static float ease(long since) {
        if (!motion()) return 1;
        float t = Math.min(1, (System.nanoTime() - since) / 170e6f);
        return 1 - (1 - t) * (1 - t) * (1 - t);
    }

    static int faded(int color) {
        return fade >= 1 ? color : Math.round((color >>> 24) * fade) << 24 | color & 0xFFFFFF;
    }

    static int alpha(int color, float a) {
        return Math.round(Math.clamp(a, 0, 1) * 255) << 24 | color & 0xFFFFFF;
    }

    static void fill(GuiGraphicsExtractor g, int x, int y, int w, int h, int color) {
        if (w > 0 && h > 0) g.fill(x, y, x + w, y + h, faded(color));
    }

    /** Big radius top left and bottom right, small at the other two. Only the picture, the main button and the chosen rail item. */
    static void leaf(GuiGraphicsExtractor g, int x, int y, int w, int h, int big, int small, int color) {
        big = Math.min(big, Math.min(w, h) / 2);
        small = Math.clamp(small, 1, Math.max(1, big));
        color = faded(color);
        float k = g.pose().m00() * (float) Minecraft.getInstance().getWindow().getGuiScale();
        int b = Math.clamp(Math.round(big * k), 1, 256), s = Math.clamp(Math.round(small * k), 1, 256);
        Art.corner(g, x, y, big, b, 0, color);
        Art.corner(g, x + w - small, y, small, s, 1, color);
        Art.corner(g, x, y + h - small, small, s, 2, color);
        Art.corner(g, x + w - big, y + h - big, big, b, 3, color);
        g.fill(x + big, y, x + w - small, y + big, color);
        g.fill(x + w - small, y + small, x + w, y + big, color);
        g.fill(x, y + h - big, x + small, y + h - small, color);
        g.fill(x + small, y + h - big, x + w - big, y + h, color);
        g.fill(x, y + big, x + w, y + h - big, color);
    }

    /** A box with smooth corners, in whatever units the picture is in at the moment. */
    static void round(GuiGraphicsExtractor g, int x, int y, int w, int h, int r, int color) {
        r = Math.min(r, Math.min(w, h) / 2);
        color = faded(color);
        int pixels = Math.round(r * g.pose().m00() * (float) Minecraft.getInstance().getWindow().getGuiScale());
        if (w <= 0 || h <= 0) return;
        if (r <= 0 || pixels < 1) {
            g.fill(x, y, x + w, y + h, color);
            return;
        }
        pixels = Math.min(pixels, 256);
        Art.corner(g, x, y, r, pixels, 0, color);
        Art.corner(g, x + w - r, y, r, pixels, 1, color);
        Art.corner(g, x, y + h - r, r, pixels, 2, color);
        Art.corner(g, x + w - r, y + h - r, r, pixels, 3, color);
        if (w > 2 * r) {
            g.fill(x + r, y, x + w - r, y + r, color);
            g.fill(x + r, y + h - r, x + w - r, y + h, color);
        }
        if (h > 2 * r) g.fill(x, y + r, x + w, y + h - r, color);
    }
}
