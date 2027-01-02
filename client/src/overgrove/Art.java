package overgrove;

import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.renderpearl.api.textures.FilterMode;
import java.util.HashMap;
import java.util.Map;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.GuiPipeline;
import net.minecraft.client.renderer.texture.TextureResources;
import overgrove.mixin.GuiInvoker;

/** Corners, shadows, icons and preview backdrops, each made once at the exact number of pixels it covers. */
final class Art {
    private static final Map<Long, TextureResources> made = new HashMap<>();

    private interface Pixel {
        int at(float x, float y);
    }

    private static TextureResources get(int kind, int a, int b, int w, int h, Pixel pixel) {
        long key = (long) kind << 48 | (long) a << 24 | b;
        TextureResources t = made.get(key);
        if (t == null) {
            // sizes only change with the window; an unbounded pile of old ones is not kept
            if (made.size() > 300) {
                made.values().forEach(TextureResources::close);
                made.clear();
            }
            try (NativeImage i = new NativeImage(w, h, false)) {
                for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) i.setPixel(x, y, pixel.at(x + 0.5f, y + 0.5f));
                t = TextureResources.from2dImage(() -> "overgrove art", i, RenderSystem.getSamplerCache().getClampToEdge(FilterMode.LINEAR));
            }
            made.put(key, t);
        }
        return t;
    }

    private static int white(float alpha) {
        return Math.round(Math.clamp(alpha, 0, 1) * 255) << 24 | 0xFFFFFF;
    }

    static void blit(GuiGraphicsExtractor g, TextureResources t, int x0, int y0, int x1, int y1, float u0, float u1, float v0, float v1, int color) {
        ((GuiInvoker) g).overgrove$blit(GuiPipeline.TEXTURED, t.textureView(), t.sampler(), x0, y0, x1, y1, u0, u1, v0, v1, color);
    }

    /**
     * One corner of a rounded box, size by size in the current units and radius pixels on screen.
     * @param corner 0 top left, 1 top right, 2 bottom left, 3 bottom right
     */
    static void corner(GuiGraphicsExtractor g, int x, int y, int size, int radius, int corner, int color) {
        TextureResources t = get(1, radius, 0, radius * 2, radius * 2,
            (px, py) -> white(radius - (float) Math.hypot(px - radius, py - radius) + 0.5f));
        float u = (corner & 1) * 0.5f, v = (corner >> 1) * 0.5f;
        blit(g, t, x, y, x + size, y + size, u, u + 0.5f, v, v + 0.5f, color);
    }

    /** What lies outside a rounded corner, to cut a picture to shape with the colour around it. */
    static void cut(GuiGraphicsExtractor g, int x, int y, int radius, int corner, int color) {
        TextureResources t = get(7, radius, 0, radius * 2, radius * 2,
            (px, py) -> white(0.5f - radius + (float) Math.hypot(px - radius, py - radius)));
        float u = (corner & 1) * 0.5f, v = (corner >> 1) * 0.5f;
        blit(g, t, x, y, x + radius, y + radius, u, u + 0.5f, v, v + 0.5f, color);
    }

    /** Every hue from left to right. */
    static void hues(GuiGraphicsExtractor g, int x, int y, int w, int h, int color) {
        TextureResources t = get(10, 0, 0, 256, 1, (px, py) -> 0xFF000000 | net.minecraft.util.Mth.hsvToRgb(Math.min(0.999f, px / 256), 0.55f, 1));
        blit(g, t, x, y, x + w, y + h, 0, 1, 0, 1, color);
    }

    /** A color from nearly black to itself, left to right. */
    static void ramp(GuiGraphicsExtractor g, int x, int y, int w, int h, int color) {
        TextureResources t = get(11, 0, 0, 256, 1, (px, py) -> {
            int v = Math.round(255 * (0.15f + 0.85f * px / 256));
            return 0xFF000000 | v << 16 | v << 8 | v;
        });
        blit(g, t, x, y, x + w, y + h, 0, 1, 0, 1, color);
    }

    /** Clear at the top, dark at the bottom. */
    static void shade(GuiGraphicsExtractor g, int x, int y, int w, int h, int color) {
        TextureResources t = get(8, 0, 0, 1, 64, (px, py) -> white(py / 64));
        blit(g, t, x, y, x + w, y + h, 0, 1, 0, 1, color);
    }

    /** A soft shadow around a box, all in pixels. */
    static void shadow(GuiGraphicsExtractor g, int x, int y, int w, int h, int radius, int blur, int color) {
        int edge = radius + blur, size = edge * 2 + 2;
        TextureResources t = get(2, radius, blur, size, size, (px, py) -> {
            float dx = Math.max(0, Math.abs(px - size / 2f) - (size / 2f - edge)), dy = Math.max(0, Math.abs(py - size / 2f) - (size / 2f - edge));
            float out = Math.clamp(((float) Math.hypot(dx, dy) - radius) / blur, 0, 1);
            return white((1 - out) * (1 - out));
        });
        int x0 = x - blur, y0 = y - blur, x1 = x + w + blur, y1 = y + h + blur;
        int[] xs = {x0, x0 + edge, x1 - edge, x1}, ys = {y0, y0 + edge, y1 - edge, y1};
        float[] at = {0, (float) edge / size, 1 - (float) edge / size, 1};
        for (int i = 0; i < 3; i++) {
            for (int j = 0; j < 3; j++) blit(g, t, xs[i], ys[j], xs[i + 1], ys[j + 1], at[i], at[i + 1], at[j], at[j + 1], color);
        }
    }

    // on a 24 grid: "x y x y ..." is a line, "c x y r" a ring
    private static final Map<String, String[]> ICONS = new HashMap<>();

    private static void icon(String name, String... strokes) {
        ICONS.put(name, strokes);
    }

    static {
        icon("servers", "4 5 20 5 20 10 4 10 4 5", "4 14 20 14 20 19 4 19 4 14", "7.5 7.5 8 7.5", "7.5 16.5 8 16.5");
        icon("helmet", "4 17 4 11 7 6 12 5 17 6 20 11 20 17 16 17 16 12 8 12 8 17 4 17");
        icon("chest", "8 4 3 8 5 12 7 11 7 20 17 20 17 11 19 12 21 8 16 4 12 7 8 4");
        icon("arrow", "5 19 19 5", "11 5 19 5 19 13", "5 14 5 19 10 19");
        icon("lock", "5 11 19 11 19 20 5 20 5 11", "8 11 8 7.5 10 5 14 5 16 7.5 16 11");
        icon("play", "7 5 19 12 7 19 7 5");
        icon("cube", "12 3 20 7.5 20 16.5 12 21 4 16.5 4 7.5 12 3", "4 7.5 12 12 20 7.5", "12 12 12 21");
        icon("globe", "c 12 12 9", "3 12 21 12", "12 3 8.5 7 7.8 12 8.5 17 12 21 15.5 17 16.2 12 15.5 7 12 3");
        icon("server", "4 5 20 5 20 10 4 10 4 5", "4 14 20 14 20 19 4 19 4 14", "7.5 7.5 8 7.5", "7.5 16.5 8 16.5");
        icon("realms", "c 12 9 5", "8.5 13 7 20 12 17.5 17 20 15.5 13");
        icon("options", "4 7 13 7", "17 7 20 7", "c 15 7 2", "4 17 7 17", "11 17 20 17", "c 9 17 2");
        icon("hud", "3 5 21 5 21 19 3 19 3 5", "6.5 9 11 9", "14.5 15 17.5 15");
        icon("game", "7 8 17 8 20 11 21 17 19 18 15.5 15 8.5 15 5 18 3 17 4 11 7 8", "8 10 8 13", "6.5 11.5 9.5 11.5", "16 11.5 16.5 11.5");
        icon("look", "2.5 12 7 7 12 5.5 17 7 21.5 12 17 17 12 18.5 7 17 2.5 12", "c 12 12 3");
        icon("comfort", "12 20 4.5 12.5 3.5 9 5 6 8 5 10.5 6 12 8 13.5 6 16 5 19 6 20.5 9 19.5 12.5 12 20");
        icon("pin", "12 21 6 13 5.5 9 7.5 5 12 3 16.5 5 18.5 9 18 13 12 21", "c 12 9.5 2.5");
        icon("user", "c 12 8 4", "4.5 20 5.5 16.5 8.5 14.5 15.5 14.5 18.5 16.5 19.5 20");
        icon("palette", "c 12 12 9", "c 8 10 1", "c 12 7.5 1", "c 16 10 1");
        icon("key", "c 8 12 4", "12 12 21 12", "18 12 18 16", "21 12 21 15");
        icon("edit", "4 20 5 15.5 16 4.5 19.5 8 8.5 19 4 20", "14 6.5 17.5 10");
        icon("search", "c 10.5 10.5 6.5", "15.5 15.5 20 20");
        icon("chevron", "9 5 16 12 9 19");
        icon("back", "15 5 8 12 15 19");
        icon("close", "6 6 18 18", "18 6 6 18");
        icon("check", "5 12.5 10 17.5 19 7");
        icon("undo", "9 5 4 10 9 15", "4 10 15 10 18.5 11.5 20 15 19 19");
        icon("redo", "15 5 20 10 15 15", "20 10 9 10 5.5 11.5 4 15 5 19");
        icon("reset", "5 9 7 6 10 4.5 14 4.5 17.5 6.5 19.5 10 19.5 14 17.5 17.5 14 19.5 10 19.5 6.5 17.5 5 15", "4.5 4 5 9.5 10.5 9");
        icon("language", "c 12 12 9", "3 12 21 12", "12 3 9 8 9 16 12 21 15 16 15 8 12 3");
        icon("access", "c 12 5 1.5", "5 9 12 10 19 9", "12 10 12 14 8.5 20", "12 14 15.5 20");
        icon("more", "5.5 12 6 12", "12 12 12.5 12", "18 12 18.5 12");
        icon("quit", "12 3 12 11", "7.5 6 5 9 4 13 5.5 17 9 20 12 20.5 15 20 18.5 17 20 13 19 9 16.5 6");
        icon("star", "12 4 14.5 9.5 20.5 10 16 14 17.5 20 12 16.8 6.5 20 8 14 3.5 10 9.5 9.5 12 4");
        icon("chat", "4 5 20 5 20 16 11 16 6 20 6 16 4 16 4 5", "8 9 16 9", "8 12 13 12");
        icon("camera", "3 8 7.5 8 9 5.5 15 5.5 16.5 8 21 8 21 19 3 19 3 8", "c 12 13 3.5");
        icon("sound", "4 9.5 8 9.5 13 5 13 19 8 14.5 4 14.5 4 9.5", "16.5 9 18 12 16.5 15", "19 6.5 21.5 12 19 17.5");
        icon("grid", "4 4 20 4 20 20 4 20 4 4", "9.3 4 9.3 20", "14.7 4 14.7 20", "4 9.3 20 9.3", "4 14.7 20 14.7");
        icon("box", "4 8 4 4 8 4", "16 4 20 4 20 8", "20 16 20 20 16 20", "8 20 4 20 4 16", "c 12 12 2");
        icon("info", "c 12 12 9", "12 11 12 16.5", "12 7.5 12.5 7.5");
        icon("gauge", "3 18 4 12 7 8 12 6 17 8 20 12 21 18 3 18", "12 16 16 11");
        icon("crosshair", "c 12 12 6", "12 2.5 12 8", "12 16 12 21.5", "2.5 12 8 12", "16 12 21.5 12");
        icon("clock", "c 12 12 9", "12 6.5 12 12 16 14.5");
        icon("cloud", "7 18 4 16 3.5 13 5.5 10.5 8 10.5 9.5 7 13 6 16 7.5 17 10.5 20 11.5 20.5 14.5 19 17.5 16 18 7 18");
        icon("fog", "4 7 16 7", "8 11 20 11", "4 15 15 15", "9 19 20 19");
        icon("sun", "c 12 12 4", "12 2.5 12 5", "12 19 12 21.5", "2.5 12 5 12", "19 12 21.5 12", "5.3 5.3 7 7", "17 17 18.7 18.7", "18.7 5.3 17 7", "7 17 5.3 18.7");
        icon("flame", "12 3 16 8 18.5 13 17.5 18 14 21 10 21 6.5 18 5.5 13 8 9 9.5 12 11 9 12 3");
        icon("shield", "12 3 19.5 6 19 13 16.5 17.5 12 21 7.5 17.5 5 13 4.5 6 12 3");
        icon("sparkle", "9 4 10.8 10 16 12 10.8 14 9 20 7.2 14 2.5 12 7.2 10 9 4", "18 4 18 9", "15.5 6.5 20.5 6.5");
        icon("arrow-down", "12 4 12 15", "7 10 12 15 17 10", "5 20 19 20");
        icon("stats", "5 20 5 12", "12 20 12 4", "19 20 19 9");
        icon("lan", "c 12 5 2", "c 5 19 2", "c 19 19 2", "12 7 12 12 5 12 5 17", "12 12 19 12 19 17");
        icon("report", "6 21 6 4 18 4 15 8.5 18 13 6 13");
        icon("friends", "c 9 9 3.5", "3 19 4 16 7 14.5 11 14.5 14 16 15 19", "c 17 8 2.5", "17 13.5 20 15 21 18");
    }

    private static float line(float x, float y, float ax, float ay, float bx, float by) {
        float dx = bx - ax, dy = by - ay, l = dx * dx + dy * dy;
        float t = l == 0 ? 0 : Math.clamp(((x - ax) * dx + (y - ay) * dy) / l, 0, 1);
        return (float) Math.hypot(x - ax - t * dx, y - ay - t * dy);
    }

    /** A filled triangle with round corners: a smaller one on a 24 grid, and everything within 1.6 of it. */
    private static void play(GuiGraphicsExtractor g, int x, int y, int size, int color) {
        if (size < 4) return;
        TextureResources t = get(9, size, 0, size, size, (px, py) -> {
            float grid = 24f / size, gx = px * grid, gy = py * grid;
            float near = Math.min(line(gx, gy, 9.5f, 6.5f, 9.5f, 17.5f), Math.min(line(gx, gy, 9.5f, 17.5f, 18.8f, 12), line(gx, gy, 18.8f, 12, 9.5f, 6.5f)));
            boolean inside = gx > 9.5f && Math.abs(gy - 12) < 5.5f * (18.8f - gx) / 9.3f;
            return white((1.6f - (inside ? -near : near)) / grid + 0.5f);
        });
        blit(g, t, x, y, x + size, y + size, 0, 1, 0, 1, color);
    }

    /** A line icon, size pixels wide and high. */
    static void icon(GuiGraphicsExtractor g, String name, int x, int y, int size, int color) {
        if (name.equals("play")) {
            play(g, x, y, size, color);
            return;
        }
        String[] strokes = ICONS.get(name);
        if (strokes == null || size < 4) return;
        TextureResources t = get(3, name.hashCode() & 0xFFFFFF, size, size, size, new Pixel() {
            private final float[][] shapes = new float[strokes.length][];

            {
                for (int i = 0; i < strokes.length; i++) {
                    String[] n = strokes[i].replace("c ", "").split(" ");
                    shapes[i] = new float[n.length];
                    for (int k = 0; k < n.length; k++) shapes[i][k] = Float.parseFloat(n[k]);
                }
            }

            public int at(float px, float py) {
                float grid = 24f / size, x = px * grid, y = py * grid, near = 99;
                for (float[] s : shapes) {
                    if (s.length == 3) near = Math.min(near, Math.abs((float) Math.hypot(x - s[0], y - s[1]) - s[2]));
                    else for (int k = 0; k + 3 < s.length; k += 2) near = Math.min(near, line(x, y, s[k], s[k + 1], s[k + 2], s[k + 3]));
                }
                // 1.75 wide, never thinner than a pixel and a bit
                return white((Math.max(0.875f, 0.6f * grid) - near) / grid + 0.5f);
            }
        });
        blit(g, t, x, y, x + size, y + size, 0, 1, 0, 1, color);
    }

    /** Dark at the left edge, gone at the right one. */
    static void fade(GuiGraphicsExtractor g, int x, int y, int w, int h, int color) {
        TextureResources t = get(6, 0, 0, 128, 1, (px, py) -> white((float) Math.pow(1 - px / 128, 1.6)));
        blit(g, t, x, y, x + w, y + h, 0, 1, 0, 1, color);
    }

    /** The mark: a square with notched corners and a leaf cut out of it. */
    private static byte[] name;
    private static int nameW, nameH;

    /**
     * The logo with its name, both from the one picture of it, so that they always sit together as they were drawn.
     * @param cy   the middle of the logo
     * @param size the logo's width on screen in pixels; the name follows from it
     * @return the width of the whole
     */
    static int logo(GuiGraphicsExtractor g, int x, int cy, float size, int logo, int text) {
        if (name == null) {
            try (NativeImage i = Brand.read("name.png")) {
                nameW = i.getWidth();
                nameH = i.getHeight();
                byte[] all = new byte[nameW * nameH];
                for (int k = 0; k < all.length; k++) all[k] = (byte) (i.getPixel(k % nameW, k / nameW) >>> 24);
                name = all;
            } catch (java.io.IOException e) {
                throw new java.io.UncheckedIOException(e);
            }
        }
        // in the picture the logo is 224 wide and the letters start after 300
        float step = 224 / size;
        int w = (int) Math.ceil(nameW / step), h = Math.round(nameH / step / 2) * 2, cut = Math.round(260 / step);
        TextureResources t = get(20, w, h, w, h, (px, py) -> {
            int x0 = (int) ((px - 0.5f) * step), x1 = Math.max(x0 + 1, (int) ((px + 0.5f) * step)), sum = 0;
            int y0 = Math.round(nameH / 2f + (py - 0.5f - h / 2f) * step), y1 = Math.max(y0 + 1, Math.round(nameH / 2f + (py + 0.5f - h / 2f) * step));
            for (int sy = Math.max(0, y0); sy < Math.min(nameH, y1); sy++) for (int sx = x0; sx < Math.min(nameW, x1); sx++) sum += name[sy * nameW + sx] & 255;
            return white(sum / 255f / ((x1 - x0) * (y1 - y0)));
        });
        int y = cy - h / 2;
        float u = (float) cut / w;
        blit(g, t, x, y, x + cut, y + h, 0, u, 0, 1, logo);
        blit(g, t, x + cut, y, x + w, y + h, u, 1, 0, 1, text);
        return w;
    }

    static void mark(GuiGraphicsExtractor g, int x, int y, int size, int color) {
        TextureResources t = get(4, size, 0, size, size, (px, py) -> {
            int in = 0;
            for (int i = 0; i < 16; i++) {
                float sx = 32 + (px + (i % 4 - 1.5f) / 4) * 448 / size, sy = 32 + (py + (i / 4 - 1.5f) / 4) * 448 / size;
                boolean body = sx >= 112 && sx < 400 && sy >= 32 && sy < 480 || sx >= 32 && sx < 480 && sy >= 112 && sy < 400;
                boolean leaf = sx >= 128 && sx < 384 && sy >= 128 && sy < 384
                    && !(sx < 280 && sy < 280 && Math.hypot(sx - 280, sy - 280) > 152)
                    && !(sx >= 232 && sy >= 232 && Math.hypot(sx - 232, sy - 232) > 152);
                if (body && !leaf) in++;
            }
            return white(in / 16f);
        });
        blit(g, t, x, y, x + size, y + size, 0, 1, 0, 1, color);
    }
}
