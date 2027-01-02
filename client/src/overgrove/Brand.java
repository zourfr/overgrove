package overgrove;

import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.renderpearl.api.textures.FilterMode;
import java.io.IOException;
import java.io.InputStream;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.ChatScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.client.gui.screens.inventory.AbstractContainerScreen;
import net.minecraft.client.renderer.texture.TextureResources;

/** The startup screen, where you fly through the logo into the menu, and the watermark. */
public final class Brand {
    /** The fly-through in milliseconds. Minecraft's own fade takes 2000. */
    public static final float FLY = 800;
    private static final int PANEL = 0xFF171B2B, DEEP = 0x10131F, FILL = 0xFFC0F5;
    public static boolean startup = true, watermark = true;
    private static TextureResources logo, word;
    private static NativeImage stamp;
    private static boolean failed;

    static NativeImage read(String name) throws IOException {
        try (InputStream in = Brand.class.getResourceAsStream("/assets/overgrove/" + name)) {
            if (in == null) throw new IOException(name + " is missing");
            return NativeImage.read(in);
        }
    }

    private static TextureResources texture(String name, NativeImage i) {
        return TextureResources.from2dImage(() -> name, i, RenderSystem.getSamplerCache().getClampToEdge(FilterMode.LINEAR));
    }

    /** Whether our startup screen can be shown. If its picture can't be read, Minecraft's own one is. */
    public static boolean ready() {
        // the settings say whether it is wanted
        Features.init();
        if (startup && logo == null && !failed) {
            try (NativeImage i = read("logo.png")) {
                logo = texture("overgrove logo", i);
            } catch (Exception e) {
                failed = true;
                System.err.println("[overgrove] startup screen: " + e);
            }
        }
        return startup && logo != null;
    }

    /**
     * @param loaded 0 to 1
     * @param open   0 with the logo standing still, 1 when it has passed the edges of the window
     */
    public static void startup(GuiGraphicsExtractor g, float loaded, float open) {
        int w = g.guiWidth(), h = g.guiHeight();
        float rest = Math.min(w, h) / 32f / 3.2f, past = (float) Math.hypot(w, h) / 2 / 7.3f;
        if (open >= 1) return;
        // equal steps in size per moment look like a steady flight; the square makes it speed up
        float unit = rest * (float) Math.pow(past / rest, open * open);
        var pose = g.pose();
        pose.pushMatrix();
        pose.translate(w / 2f, h / 2f);
        pose.scale(unit / 4);
        int shade = Math.round(255 * Math.clamp(1 - open * 2.5f, 0, 1)) << 24;
        if (shade != 0) {
            g.fill(-32, -32, 32, 32, shade | DEEP);
            // the leaf fills up as the game loads; the finer grid keeps the level from jumping
            pose.pushMatrix();
            pose.scale(1 / 16f);
            g.fill(-512, 512 - Math.round(1024 * loaded), 512, 512, shade | FILL);
            pose.popMatrix();
        }
        g.blit(logo.textureView(), logo.sampler(), -64, -64, 64, 64, 0, 1, 0, 1);
        int x = (int) (w / unit * 2) + 66, y = (int) (h / unit * 2) + 66;
        g.fill(-x, -y, x, -64, PANEL);
        g.fill(-x, 64, x, y, PANEL);
        g.fill(-x, -64, -64, 64, PANEL);
        g.fill(64, -64, x, 64, PANEL);
        pose.popMatrix();
    }

    private static boolean menu(Screen s) {
        return s != null && !(s instanceof ChatScreen) && !(s instanceof AbstractContainerScreen);
    }

    /** The logo and name in the corner of a menu. */
    public static void menu(GuiGraphicsExtractor g, Screen s) {
        if (!watermark || !menu(s) || failed || s instanceof Settings || s instanceof Editor || Menus.owns(s)) return;
        try {
            if (word == null) {
                stamp = read("word.png");
                word = texture("overgrove name", stamp);
            }
            int h = 14, w = h * stamp.getWidth() / stamp.getHeight();
            // the title screen has its copyright line in that corner
            int x = g.guiWidth() - w - 2, y = g.guiHeight() - h - (s instanceof TitleScreen ? 12 : 2);
            g.nextStratum();
            g.blit(word.textureView(), word.sampler(), x, y, x + w, y + h, 0, 1, 0, 1);
        } catch (Exception e) {
            failed = true;
            System.err.println("[overgrove] watermark: " + e);
        }
    }

    /** Puts the watermark on a screenshot. Runs on the thread that saves it, so the game does not wait. */
    public static void stamp(NativeImage shot, String file) {
        if (!watermark || file.startsWith("panorama") || menu(Minecraft.getInstance().gui.screen())) return;
        try (NativeImage own = read("word.png")) {
            int h = Math.max(18, shot.getHeight() / 26), w = h * own.getWidth() / own.getHeight(), edge = h / 4;
            int left = shot.getWidth() - w - edge, top = shot.getHeight() - h - edge;
            if (left < 0 || top < 0) return;
            for (int y = 0; y < h; y++) {
                for (int x = 0; x < w; x++) {
                    int over = soft(own, (x + 0.5f) * own.getWidth() / w - 0.5f, (y + 0.5f) * own.getHeight() / h - 0.5f);
                    int under = shot.getPixel(left + x, top + y), a = over >>> 24, out = 0xFF;
                    for (int c = 16; c >= 0; c -= 8) out = out << 8 | ((over >> c & 255) * a + (under >> c & 255) * (255 - a)) / 255;
                    shot.setPixel(left + x, top + y, out);
                }
            }
        } catch (Exception e) {
            System.err.println("[overgrove] screenshot watermark: " + e);
        }
    }

    /** The colour between four pixels. */
    private static int soft(NativeImage i, float x, float y) {
        int x0 = Math.clamp((int) x, 0, i.getWidth() - 1), y0 = Math.clamp((int) y, 0, i.getHeight() - 1);
        int x1 = Math.min(x0 + 1, i.getWidth() - 1), y1 = Math.min(y0 + 1, i.getHeight() - 1);
        float fx = Math.clamp(x - x0, 0, 1), fy = Math.clamp(y - y0, 0, 1);
        int a = i.getPixel(x0, y0), b = i.getPixel(x1, y0), c = i.getPixel(x0, y1), d = i.getPixel(x1, y1), out = 0;
        for (int s = 24; s >= 0; s -= 8) {
            float up = (a >>> s & 255) * (1 - fx) + (b >>> s & 255) * fx, low = (c >>> s & 255) * (1 - fx) + (d >>> s & 255) * fx;
            out = out << 8 | Math.round(up * (1 - fy) + low * fy);
        }
        return out;
    }
}
