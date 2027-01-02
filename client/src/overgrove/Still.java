package overgrove;

import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.renderpearl.api.buffers.GpuBuffer;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.renderpearl.api.textures.FilterMode;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.texture.TextureResources;
import net.minecraft.resources.Identifier;

/** Still pictures: grabbing one of the world before anything is drawn over it, and drawing one inside our shapes. */
public final class Still implements AutoCloseable {
    final TextureResources texture;
    final int w, h;

    Still(NativeImage i, boolean sharp) {
        w = i.getWidth();
        h = i.getHeight();
        texture = TextureResources.from2dImage(() -> "overgrove still", i,
            RenderSystem.getSamplerCache().getClampToEdge(sharp ? FilterMode.NEAREST : FilterMode.LINEAR));
    }

    @Override
    public void close() {
        if (this != side && this != sideBefore) texture.close();
    }

    /** A still from the bytes of a picture file; null when there is none or it cannot be read. */
    static Still of(byte[] png, boolean sharp) {
        if (png == null) return null;
        try (NativeImage i = NativeImage.read(png)) {
            return new Still(i, sharp);
        } catch (Exception e) {
            System.err.println("[overgrove] picture: " + e);
            return null;
        }
    }

    static byte[] bytes(Path file) {
        try {
            return Files.isRegularFile(file) && Files.size(file) < 4 << 20 ? Files.readAllBytes(file) : null;
        } catch (Exception e) {
            return null;
        }
    }

    private static Still side, sideBefore;
    private static byte[] sideFile;

    /**
     * One side of the title panorama, from whatever resource pack is in use. Kept, and read again only when the pack's
     * file is another one: decoding it held up every opening of our menu.
     */
    static Still panorama() {
        var id = Identifier.withDefaultNamespace("textures/gui/title/background/panorama_0.png");
        try (InputStream in = Minecraft.getInstance().getResourceManager().getResourceOrThrow(id).open()) {
            byte[] png = in.readAllBytes();
            if (side != null && java.util.Arrays.equals(png, sideFile)) return side;
            Still made = of(png, false);
            if (made == null) return null;
            // one that was just replaced may still be on a screen; the one before it is not
            if (sideBefore != null) sideBefore.texture.close();
            sideBefore = side;
            sideFile = png;
            return side = made;
        } catch (Exception e) {
            System.err.println("[overgrove] picture: " + e);
            return null;
        }
    }

    // ---- grabbing the world ----

    private static Path file;
    private static java.util.function.Consumer<Still> then;

    /** The next picture of the world is kept in this file. */
    static void save(Path to) {
        file = to;
    }

    /** The next picture of the world is handed over, on the render thread. */
    static void grab(java.util.function.Consumer<Still> to) {
        then = to;
    }

    /** Called when the world has just been drawn and nothing lies over it yet. */
    public static void worldDrawn() {
        if (file == null && then == null) return;
        Path to = file;
        var take = then;
        file = null;
        then = null;
        try {
            Minecraft mc = Minecraft.getInstance();
            var target = mc.gameRenderer.mainRenderTarget();
            var texture = target.getColorTexture();
            int w = target.width, h = target.height, bytes = w * h * texture.getFormat().blockSize();
            if (texture.getFormat().blockSize() != 4) return;
            var device = RenderSystem.getDevice();
            var buffer = device.createBuffer(() -> "overgrove still", GpuBuffer.USAGE_MAP_READ | GpuBuffer.USAGE_COPY_DST, bytes);
            device.createCommandEncoder().copyTextureToBuffer(texture, buffer, 0L, 0);
            // asked for again once the graphics card is done, so that nothing waits for it
            RenderSystem.queueFencedTask(() -> {
                ByteBuffer copy = ByteBuffer.allocateDirect(bytes);
                try (var view = buffer.map(true, false)) {
                    copy.put(0, view.data(), 0, bytes);
                } catch (Exception e) {
                    System.err.println("[overgrove] world picture: " + e);
                    return;
                } finally {
                    buffer.close();
                }
                net.minecraft.util.Util.ioPool().execute(() -> shrink(mc, copy.order(ByteOrder.LITTLE_ENDIAN), w, h, to, take));
            });
        } catch (Exception | LinkageError e) {
            System.err.println("[overgrove] world picture: " + e);
        }
    }

    /** 640 by 360 from the middle, each dot the average of what it covers. The rows come bottom first. */
    private static void shrink(Minecraft mc, ByteBuffer full, int fw, int fh, Path to, java.util.function.Consumer<Still> take) {
        NativeImage small = new NativeImage(640, 360, false);
        try {
            int w = Math.min(fw, fh * 16 / 9), h = w * 9 / 16;
            int x0 = (fw - w) / 2, y0 = (fh - h) / 2;
            for (int y = 0; y < 360; y++) {
                for (int x = 0; x < 640; x++) {
                    int r = 0, g = 0, b = 0;
                    for (int k = 0; k < 4; k++) {
                        int sy = y0 + (y * 2 + (k >> 1)) * h / 720;
                        int c = full.getInt(((fh - 1 - sy) * fw + x0 + (x * 2 + (k & 1)) * w / 1280) * 4);
                        r += c & 255;
                        g += c >> 8 & 255;
                        b += c >> 16 & 255;
                    }
                    small.setPixel(x, y, 0xFF000000 | r / 4 << 16 | g / 4 << 8 | b / 4);
                }
            }
            if (to != null) {
                Files.createDirectories(to.getParent());
                Path part = to.resolveSibling(to.getFileName() + ".part");
                small.writeToFile(part);
                Files.move(part, to, StandardCopyOption.REPLACE_EXISTING);
            }
        } catch (Exception e) {
            System.err.println("[overgrove] world picture: " + e);
        }
        if (take == null) {
            small.close();
        } else {
            mc.execute(() -> {
                try (small) {
                    take.accept(new Still(small, false));
                }
            });
        }
    }

    // ---- drawing ----

    /**
     * Draws inside a box whose corners are round: big at the top left and bottom right, small at the other two, all in
     * real pixels. Row by row, so that nothing at all lies outside the shape. The part of the picture shown is the
     * biggest one with the box's sides, moved to (atX, atY) between 0 and 1 and grown by zoom.
     */
    void draw(GuiGraphicsExtractor g, int x, int y, int bw, int bh, int big, int small, float atX, float atY, float zoom, int color) {
        float want = (float) bw / bh, have = (float) w / h;
        float cu = Math.min(1, want / have) / zoom, cv = Math.min(1, have / want) / zoom;
        float u0 = (1 - cu) * atX, v0 = (1 - cv) * atY;
        shape(bw, bh, big, small, (from, to, xa, xb, cover) -> {
            Art.blit(g, texture, x + xa, y + from, x + xb, y + to, u0 + cu * xa / bw, u0 + cu * xb / bw, v0 + cv * from / bh, v0 + cv * to / bh,
                fade(color, cover));
        });
    }

    interface Strip {
        void at(int fromRow, int toRow, int xa, int xb, float cover);
    }

    private static int fade(int color, float by) {
        return Math.round((color >>> 24) * by) << 24 | color & 0xFFFFFF;
    }

    private static float inset(float radius, float into) {
        return radius - (float) Math.sqrt(Math.max(0, radius * radius - (radius - into) * (radius - into)));
    }

    /** The leaf shape as strips of rows, with a partly covered pixel at a curved end. */
    static void shape(int bw, int bh, int big, int small, Strip strip) {
        big = Math.min(big, Math.min(bw, bh) / 2);
        small = Math.min(small, big);
        int flat = -1;
        for (int y = 0; y <= bh; y++) {
            float l = 0, r = 0, mid = y + 0.5f;
            if (y < big) l = inset(big, mid);
            else if (y >= bh - small) l = inset(small, bh - mid);
            if (y < small) r = inset(small, mid);
            else if (y >= bh - big) r = inset(big, bh - mid);
            boolean straight = y < bh && l == 0 && r == 0;
            if (straight && flat < 0) flat = y;
            if (!straight && flat >= 0) {
                strip.at(flat, y, 0, bw, 1);
                flat = -1;
            }
            if (straight || y == bh) continue;
            int a = (int) Math.ceil(l), b = bw - (int) Math.ceil(r);
            strip.at(y, y + 1, a, b, 1);
            if (a > l) strip.at(y, y + 1, a - 1, a, a - l);
            if (bw - b > r) strip.at(y, y + 1, b, b + 1, bw - b - r);
        }
    }
}
