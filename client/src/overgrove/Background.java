package overgrove;

import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;
import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.renderpearl.api.textures.FilterMode;
import com.mojang.renderpearl.api.textures.GpuTexture;
import com.mojang.renderpearl.api.commands.CommandEncoder;
import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.texture.TextureResources;
import org.lwjgl.PointerBuffer;
import org.lwjgl.sdl.SDLDialog;
import org.lwjgl.sdl.SDL_DialogFileCallback;
import org.lwjgl.sdl.SDL_DialogFileFilter;
import org.lwjgl.stb.STBImage;
import org.lwjgl.system.MemoryStack;
import org.lwjgl.system.MemoryUtil;

/** What our menu and the HUD editor stand on: glass, a color, the player's picture, or one of the themes as before. */
public final class Background {
    static final String[] IDS = {"glass", "accent", "custom", "picture"};
    private static final int MOST = 1920;

    /** One of IDS, or "theme". */
    static String mode = "glass";
    static boolean blur = true;
    static float dim = 0.6f, strength = 0.92f, depth = 0.75f;
    static int color = 0xFF3A2440;

    /** Why there is no picture, in words for the player. */
    static String message;
    private static TextureResources picture;
    private static int wide, high;
    private static boolean loading, tried;

    private static JsonObject saved() {
        return Features.config != null && Features.config.root.get("bg") instanceof JsonObject o ? o : new JsonObject();
    }

    static float number(String key, float def, float min, float max) {
        return saved().get(key) instanceof JsonPrimitive p && p.isNumber() ? Math.clamp(p.getAsFloat(), min, max) : def;
    }

    static void set(String key, Object v) {
        JsonObject o = Config.object(Features.config.root, "bg");
        if (v instanceof Boolean b) o.addProperty(key, b);
        else if (v instanceof Number n) o.addProperty(key, n);
        else o.addProperty(key, v.toString());
        Features.touched();
    }

    static boolean changed() {
        return !saved().isEmpty();
    }

    static void reset() {
        Features.config.root.remove("bg");
        Features.touched();
    }

    static void read() {
        String theme = Features.config == null ? "grove" : Features.text("theme", "grove");
        // the old default theme is what nobody chose, so those players get glass; another theme was a choice
        mode = Features.config == null ? "glass" : Features.text("background", theme.equals("grove") ? "glass" : "theme");
        blur = !(saved().get("blur") instanceof JsonPrimitive p) || p.getAsBoolean();
        dim = mode.equals("picture") ? number("picture-dim", 0.78f, 0.78f, 0.95f) : number("dim", 0.6f, 0.6f, 0.9f);
        strength = number("strength", 0.92f, 0.75f, 1);
        depth = number("depth", 0.75f, 0.5f, 0.9f);
        color = 0xFF3A2440;
        if (saved().get("color") instanceof JsonPrimitive c && c.getAsString().matches("#[0-9a-fA-F]{6}")) color = 0xFF000000 | Integer.parseInt(c.getAsString().substring(1), 16);
    }

    static boolean themed() {
        return mode.equals("theme");
    }

    /** True once the picture can be drawn; the first asking starts to load our copy. */
    static boolean ready() {
        if (!mode.equals("picture")) return false;
        if (picture == null && !tried) load(copy(), false);
        return picture != null;
    }

    private static Path copy() {
        return Minecraft.getInstance().gameDirectory.toPath().resolve("config").resolve("overgrove-background.png");
    }

    /** Reads a picture away from the render thread; a chosen one is also copied, smaller, into our config folder. */
    static void load(Path from, boolean chosen) {
        if (loading) return;
        loading = true;
        tried = true;
        Path to = copy();
        Thread.ofPlatform().daemon().name("overgrove picture").start(() -> {
            NativeImage read = null;
            try {
                read = decode(Files.readAllBytes(from));
                if (chosen) {
                    Files.createDirectories(to.getParent());
                    read.writeToFile(to);
                }
            } catch (Exception | LinkageError | OutOfMemoryError e) {
                System.err.println("[overgrove] the background picture could not be read: " + e);
                if (read != null) read.close();
                read = null;
            }
            NativeImage image = read;
            Minecraft.getInstance().execute(() -> loaded(image, chosen));
        });
    }

    private static void loaded(NativeImage image, boolean chosen) {
        loading = false;
        message = null;
        if (image == null) {
            message = chosen ? T.t("That file is not a PNG or JPG picture we can read.") : T.t("Your picture is missing or broken, so Glass is shown.");
            return;
        }
        try (image) {
            if (picture != null) picture.close();
            wide = image.getWidth();
            high = image.getHeight();
            picture = TextureResources.from2dImage(() -> "overgrove background", image, RenderSystem.getSamplerCache().getClampToEdge(FilterMode.LINEAR));
        }
        if (chosen) Features.put("background", "picture");
    }

    static NativeImage decode(byte[] file) {
        boolean png = file.length > 8 && (file[0] & 255) == 0x89 && file[1] == 'P', jpg = file.length > 3 && (file[0] & 255) == 0xFF && (file[1] & 255) == 0xD8;
        if (!png && !jpg) throw new IllegalArgumentException("not a PNG or JPG");
        ByteBuffer in = MemoryUtil.memAlloc(file.length).put(file).flip();
        try (MemoryStack stack = MemoryStack.stackPush()) {
            var w = stack.mallocInt(1);
            var h = stack.mallocInt(1);
            var channels = stack.mallocInt(1);
            // 50 million dots are 200 MB while they are read; more than that is not worth it for a background
            if (!STBImage.stbi_info_from_memory(in, w, h, channels) || (long) w.get(0) * h.get(0) > 50_000_000L) throw new IllegalArgumentException("broken or too large");
            ByteBuffer dots = STBImage.stbi_load_from_memory(in, w, h, channels, 4);
            if (dots == null) throw new IllegalArgumentException(STBImage.stbi_failure_reason());
            try {
                int sw = w.get(0), sh = h.get(0);
                float by = Math.max(1, Math.max(sw, sh) / (float) MOST);
                int tw = Math.max(1, Math.round(sw / by)), th = Math.max(1, Math.round(sh / by));
                NativeImage out = new NativeImage(tw, th, false);
                for (int y = 0; y < th; y++) {
                    int y0 = (int) ((long) y * sh / th), y1 = Math.max(y0 + 1, (int) ((long) (y + 1) * sh / th));
                    for (int x = 0; x < tw; x++) {
                        int x0 = (int) ((long) x * sw / tw), x1 = Math.max(x0 + 1, (int) ((long) (x + 1) * sw / tw)), n = (x1 - x0) * (y1 - y0);
                        int r = 0, g = 0, b = 0;
                        for (int j = y0; j < y1; j++) {
                            for (int i = x0; i < x1; i++) {
                                int at = (j * sw + i) * 4, a = dots.get(at + 3) & 255;
                                r += (dots.get(at) & 255) * a / 255;
                                g += (dots.get(at + 1) & 255) * a / 255;
                                b += (dots.get(at + 2) & 255) * a / 255;
                            }
                        }
                        out.setPixel(x, y, 0xFF000000 | r / n << 16 | g / n << 8 | b / n);
                    }
                }
                return out;
            } finally {
                STBImage.stbi_image_free(dots);
            }
        } finally {
            MemoryUtil.memFree(in);
        }
    }

    // SDL keeps these until its window closes, which can be long after the call: made once, never freed
    private static SDL_DialogFileCallback answer;
    private static SDL_DialogFileFilter.Buffer kinds;
    private static java.util.function.Consumer<Path> take;
    private static java.util.function.Consumer<String> fail;

    /** The system's own file window. SDL shows it without holding up the game and answers later, on any thread. */
    static void choose() {
        choose(path -> load(path, true), why -> message = why);
    }

    static void choose(java.util.function.Consumer<Path> chosen, java.util.function.Consumer<String> failed) {
        take = chosen;
        fail = failed;
        try {
            if (answer == null) {
                answer = SDL_DialogFileCallback.create((data, list, filter) -> {
                    // no list: the window could not be shown; an empty one: closed without a choice
                    long first = list == 0 ? 0 : MemoryUtil.memGetAddress(list);
                    String path = first == 0 ? null : MemoryUtil.memUTF8(first);
                    Minecraft.getInstance().execute(() -> {
                        if (path != null) take.accept(Path.of(path));
                        else if (list == 0) fail.accept(T.t("The file window could not be opened."));
                    });
                });
                kinds = SDL_DialogFileFilter.malloc(1);
                kinds.get(0).name(MemoryUtil.memUTF8("PNG, JPG")).pattern(MemoryUtil.memUTF8("png;jpg;jpeg"));
            }
            SDLDialog.SDL_ShowOpenFileDialog(answer, 0, Minecraft.getInstance().getWindow().handle(), kinds, (CharSequence) null, false);
        } catch (Exception | LinkageError e) {
            System.err.println("[overgrove] no file window: " + e);
            fail.accept(T.t("The file window could not be opened."));
        }
    }

    /** The panel of our screens, in Draw units: one for the client menu, the title screen and the pause menu. */
    static void panel(float x, float y, float w, float h, boolean veil) {
        var g = Draw.g;
        // a shadow is drawn under the whole box too, and would show through glass
        if (themed()) Draw.shadow(x, y, w, h, 22);
        if (ready()) draw(g, Draw.px(x), Draw.px(y), Draw.px(x + w) - Draw.px(x), Draw.px(y + h) - Draw.px(y), Draw.px(22), Ui.faded(0xFFFFFFFF));
        // the client menu lays its veil over the whole screen; the title and pause screens only under the panel
        if (veil && !themed()) Draw.box(x, y, w, h, 22, Palette.VEIL);
        Draw.box(x, y, w, h, 22, veil && themed() ? Ui.alpha(Ui.theme.panel(), 0.94f) : Ui.theme.panel());
    }

    // ---- blur under the panel only: the game blurs everything, so the sharp picture is put back around it ----

    /** Left, top, width, height and corner radius in pixels; set in the frame that is to be blurred. */
    private static int[] under;
    private static GpuTexture sharp;

    static void blurOnly(int x, int y, int w, int h, int radius) {
        under = new int[] {x, y, w, h, radius};
    }

    public static void beforeBlur() {
        if (under == null) return;
        var now = Minecraft.getInstance().gameRenderer.mainRenderTarget().getColorTexture();
        int w = now.getWidth(0), h = now.getHeight(0);
        var device = RenderSystem.getDevice();
        if (sharp == null || sharp.getWidth(0) != w || sharp.getHeight(0) != h) {
            if (sharp != null) sharp.close();
            sharp = device.createTexture(() -> "overgrove sharp", GpuTexture.USAGE_COPY_DST | GpuTexture.USAGE_COPY_SRC, now.getFormat(), w, h, 1, 1);
        }
        device.createCommandEncoder().copyTextureToTexture(now, sharp, 0, 0, 0, 0, 0, w, h);
    }

    public static void afterBlur() {
        if (under == null || sharp == null) return;
        var now = Minecraft.getInstance().gameRenderer.mainRenderTarget().getColorTexture();
        var to = RenderSystem.getDevice().createCommandEncoder();
        int w = now.getWidth(0), h = now.getHeight(0), x = under[0], y = under[1], pw = under[2], ph = under[3], r = under[4];
        under = null;
        back(to, now, 0, 0, w, y);
        back(to, now, 0, y + ph, w, h - y - ph);
        back(to, now, 0, y, x, ph);
        back(to, now, x + pw, y, w - x - pw, ph);
        for (int row = 0; row < r; row++) {
            float up = r - row - 0.5f;
            int in = Math.round(r - (float) Math.sqrt(r * r - up * up));
            for (int line : new int[] {y + row, y + ph - row - 1}) {
                back(to, now, x, line, in, 1);
                back(to, now, x + pw - in, line, in, 1);
            }
        }
    }

    private static void back(CommandEncoder to, GpuTexture now, int x, int y, int w, int h) {
        int high = now.getHeight(0);
        int x0 = Math.max(0, x), x1 = Math.min(now.getWidth(0), x + w), y0 = Math.max(0, y), y1 = Math.min(high, y + h);
        // the rows of a render target come bottom first
        if (x1 > x0 && y1 > y0) to.copyTextureToTexture(sharp, now, 0, x0, high - y1, x0, high - y1, x1 - x0, y1 - y0);
    }

    /** The picture into this box, in pixels, its corners rounded row by row. */
    static void draw(GuiGraphicsExtractor g, int x, int y, int w, int h, int radius, int tint) {
        boolean fit = saved().get("fit") instanceof JsonPrimitive p && p.getAsBoolean();
        float scale = fit ? Math.min(w / (float) wide, h / (float) high) : Math.max(w / (float) wide, h / (float) high);
        float iw = wide * scale, ih = high * scale, ix = x + (w - iw) * number("x", 1, 0, 2) / 2, iy = y + (h - ih) * number("y", 1, 0, 2) / 2;
        strip(g, x + 0, x + w, y + radius, y + h - radius, ix, iy, iw, ih, tint);
        for (int row = 0; row < radius; row++) {
            float up = radius - row - 0.5f;
            int in = Math.round(radius - (float) Math.sqrt(radius * radius - up * up));
            strip(g, x + in, x + w - in, y + row, y + row + 1, ix, iy, iw, ih, tint);
            strip(g, x + in, x + w - in, y + h - row - 1, y + h - row, ix, iy, iw, ih, tint);
        }
    }

    private static void strip(GuiGraphicsExtractor g, int x0, int x1, int y0, int y1, float ix, float iy, float iw, float ih, int tint) {
        x0 = Math.max(x0, Math.round(ix));
        x1 = Math.min(x1, Math.round(ix + iw));
        y0 = Math.max(y0, Math.round(iy));
        y1 = Math.min(y1, Math.round(iy + ih));
        if (x1 > x0 && y1 > y0) Art.blit(g, picture, x0, y0, x1, y1, (x0 - ix) / iw, (x1 - ix) / iw, (y0 - iy) / ih, (y1 - iy) / ih, tint);
    }
}
