package overgrove;

/** The themes' colours, apart from everything else so that test/Check.java can measure their contrast. */
final class Palette {
    static final String[] IDS = {"grove", "sky", "moss", "clear"};
    // accent, on accent, deep, panel, sunk, hover, off, text, muted
    static final int[][] COLORS = {
        // the launcher's night colours, then the same steps in other hues; the last is amber on black, clear for colour blindness
        {0xFFFFC0F5, 0xFF2A1230, 0xFF141A2B, 0xFF1B2236, 0xFF273049, 0xFF313C59, 0xFF3A4563, 0xFFF4F6FB, 0xFFB4BDD0},
        {0xFF8FD8FF, 0xFF06283A, 0xFF101D27, 0xFF162633, 0xFF1F3546, 0xFF294459, 0xFF35546B, 0xFFF1F8FD, 0xFFAFC4D4},
        {0xFF9CEB9C, 0xFF0C2A10, 0xFF131F17, 0xFF19291F, 0xFF233629, 0xFF2D4534, 0xFF3A5542, 0xFFF2F8F2, 0xFFB2C6B4},
        {0xFFFFB000, 0xFF000000, 0xFF000000, 0xFF000000, 0xFF1A1A1A, 0xFF333333, 0xFF555555, 0xFFFFFFFF, 0xFFDDDDDD},
    };

    /** Glass: its tint, a card and the chosen row on it, and the two colours of words. */
    static final int NEUTRAL = 0xFF161616, CARD = 0x1AFFFFFF, CHOSEN = 0x2EFFFFFF, INK = 0xFFF6F6F6, SOFT = 0xFFDADADA;
    /** Laid over the whole screen behind the menu. */
    static final int VEIL = 0x73101010;

    /** What is seen where a see-through colour lies over an opaque one. */
    static int over(int top, int under) {
        float a = (top >>> 24) / 255f;
        int out = 0xFF000000;
        for (int s = 0; s < 24; s += 8) out |= Math.round((top >> s & 255) * a + (under >> s & 255) * (1 - a)) << s;
        return out;
    }

    static int mix(int a, int b, float t) {
        return over(Math.round(t * 255) << 24 | b & 0xFFFFFF, a);
    }

    /** A color for the menu, made darker until light words can be read on it over any world. */
    static int dim(int color, float strength) {
        int top = Math.round(strength * 255) << 24;
        for (int i = 0; i < 60; i++) {
            boolean read = true;
            for (int world : new int[] {over(VEIL, 0xFFFFFFFF), 0xFF000000}) {
                int panel = over(top | color & 0xFFFFFF, world);
                read &= ratio(SOFT, over(CARD, panel)) >= 4.5 && ratio(INK, over(CHOSEN, panel)) >= 4.5;
            }
            if (read) break;
            color = mix(color, 0xFF000000, 0.08f);
        }
        return color;
    }

    static double light(int c) {
        double sum = 0;
        double[] share = {0.2126, 0.7152, 0.0722};
        for (int i = 0; i < 3; i++) {
            double v = (c >> 16 - 8 * i & 255) / 255.0;
            sum += share[i] * (v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4));
        }
        return sum;
    }

    static double ratio(int a, int b) {
        double x = light(a), y = light(b);
        return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
    }

    /** What is written on an accent: near black or white, whichever is read better. */
    static int on(int accent) {
        return ratio(0xFF141018, accent) >= ratio(0xFFFFFFFF, accent) ? 0xFF141018 : 0xFFFFFFFF;
    }

    /** A chosen accent that cannot be seen on the panel is made lighter until it can; any other stays as chosen. */
    static int readable(int accent, int panel) {
        for (int i = 0; i < 20 && ratio(accent, panel) < 3; i++) {
            int out = 0xFF000000;
            for (int s = 0; s < 24; s += 8) out |= ((accent >> s & 255) * 9 + 255) / 10 << s;
            accent = out;
        }
        return accent;
    }
}
