package overgrove;

import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.renderpearl.api.textures.FilterMode;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.texture.TextureResources;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.material.MapColor;
import net.minecraft.world.phys.Vec3;

/**
 * The surface around the player in Minecraft's own map colors, from the chunks the game has loaded. One texture of
 * 256 by 256 blocks that wraps around: a block always has the same pixel, and one chunk is worked on in a frame.
 */
final class Minimap extends Hud.Piece {
    private static final int SIZE = 96, TEXTURE = 256, TILES = 16, STRIPS = 48;

    private TextureResources map, ring, arrow;
    private NativeImage tile;
    private Object level;
    private final long[] tag = new long[TILES * TILES];
    private final boolean[] filled = new boolean[TILES * TILES];
    private final BlockPos.MutableBlockPos at = new BlockPos.MutableBlockPos();
    private int frame, next, ringSize, arrowSize;
    private boolean ringRound;
    private int lx = Integer.MIN_VALUE, ly, lz;
    private String where;

    @Override
    boolean update(Minecraft mc, Features.F f, boolean sample) {
        boolean coords = Features.flag(f, "coords", true) && !Features.streamer && !mc.showOnlyReducedInfo();
        w = SIZE;
        h = SIZE + (coords ? 14 : 0);
        where = null;
        if (coords && mc.player != null) {
            int x = mc.player.getBlockX(), y = mc.player.getBlockY(), z = mc.player.getBlockZ();
            if (x != lx || y != ly || z != lz || line == null) line = (lx = x) + "  " + (ly = y) + "  " + (lz = z);
            where = line;
        } else if (coords && sample) where = "-128  64  256";
        // a preview of a switched-off map (or one a server forbids) reads nothing of the world
        if (f.on && mc.level != null && mc.player != null && !mc.level.dimensionType().hasCeiling()) work(mc, f);
        return f.on && mc.player != null || sample;
    }

    private String line;

    private static int range(Features.F f) {
        return Math.round(Features.number(f, "range", 48, 32, 72));
    }

    /** One chunk a frame: first those not yet drawn, else now and then one again, for blocks that changed. */
    private void work(Minecraft mc, Features.F f) {
        if (map == null || mc.level != level) {
            level = mc.level;
            if (map != null) map.close();
            if (tile == null) tile = new NativeImage(16, 16, true);
            try (NativeImage empty = new NativeImage(TEXTURE, TEXTURE, true)) {
                map = TextureResources.from2dImage(() -> "overgrove minimap", empty, RenderSystem.getSamplerCache().getRepeat(FilterMode.NEAREST));
            }
            java.util.Arrays.fill(tag, Long.MIN_VALUE);
        }
        int cx = mc.player.getBlockX() >> 4, cz = mc.player.getBlockZ() >> 4;
        // turning needs the corners too; never wider than the texture
        int r = Math.min(7, ((int) (range(f) * 1.42f) + 15) >> 4), side = 2 * r + 1;
        for (int ring = 0; ring <= r; ring++) {
            for (int dz = -ring; dz <= ring; dz++) {
                for (int dx = -ring; dx <= ring; dx += Math.abs(dz) == ring ? 1 : 2 * ring) {
                    int x = cx + dx, z = cz + dz, slot = Math.floorMod(z, TILES) * TILES + Math.floorMod(x, TILES);
                    long key = (long) x << 32 | z & 0xFFFFFFFFL;
                    if (tag[slot] == key && filled[slot]) continue;
                    LevelChunk c = mc.level.getChunkSource().getChunk(x, z, ChunkStatus.FULL, false);
                    if (c == null && tag[slot] == key) continue;
                    paint(mc, c, x, z, slot);
                    tag[slot] = key;
                    return;
                }
            }
        }
        if (++frame % 4 != 0) return;
        next = (next + 1) % (side * side);
        int x = cx - r + next % side, z = cz - r + next / side;
        LevelChunk c = mc.level.getChunkSource().getChunk(x, z, ChunkStatus.FULL, false);
        if (c != null) paint(mc, c, x, z, Math.floorMod(z, TILES) * TILES + Math.floorMod(x, TILES));
    }

    private void paint(Minecraft mc, LevelChunk c, int cx, int cz, int slot) {
        filled[slot] = c != null;
        LevelChunk north = c == null ? null : mc.level.getChunkSource().getChunk(cx, cz - 1, ChunkStatus.FULL, false);
        int bottom = mc.level.getMinY();
        for (int z = 0; z < 16; z++) {
            for (int x = 0; x < 16; x++) {
                int color = 0;
                if (c != null) {
                    int y = c.getHeight(Heightmap.Types.WORLD_SURFACE, x, z);
                    MapColor m = MapColor.NONE;
                    for (; y >= bottom; y--) {
                        at.set((cx << 4) + x, y, (cz << 4) + z);
                        var state = c.getBlockState(at);
                        m = state.getMapColor(mc.level, at);
                        if (m != MapColor.NONE) break;
                    }
                    if (m != MapColor.NONE) {
                        MapColor.Brightness b = MapColor.Brightness.NORMAL;
                        if (m == MapColor.WATER) {
                            int deep = 1;
                            while (deep < 8 && y - deep >= bottom && !c.getBlockState(at.setY(y - deep)).getFluidState().isEmpty()) deep++;
                            b = deep <= 2 ? MapColor.Brightness.HIGH : deep > 6 ? MapColor.Brightness.LOW : b;
                        } else {
                            LevelChunk n = z > 0 ? c : north;
                            if (n != null) {
                                int before = n.getHeight(Heightmap.Types.WORLD_SURFACE, x, (z + 15) & 15);
                                b = y > before ? MapColor.Brightness.HIGH : y < before ? MapColor.Brightness.LOW : b;
                            }
                        }
                        color = m.calculateARGBColor(b);
                    }
                }
                tile.setPixel(x, z, color);
            }
        }
        tile.writeToGpuTexture(RenderSystem.getDevice().createCommandEncoder(), map.texture(), 0, 0, Math.floorMod(cx, TILES) * 16, Math.floorMod(cz, TILES) * 16);
    }

    @Override
    void draw(GuiGraphicsExtractor g, Minecraft mc, Features.F f) {
        boolean round = !"square".equals(Extras.choice(f, "shape", SHAPES)), turn = Features.flag(f, "turn", false);
        var pose = g.pose();
        float k = pose.m00() * (float) mc.getWindow().getGuiScale();
        int d = Math.max(16, Math.round(SIZE * k)), half = d / 2;
        float partial = mc.getDeltaTracker().getGameTimeDeltaPartialTick(true);
        float yaw = mc.player == null ? 180 : mc.player.getViewYRot(partial);
        float angle = turn ? (float) Math.toRadians(180 - yaw) : 0;
        float perPixel = 2f * range(f) / d;
        Vec3 me = mc.player == null ? null : mc.player.getPosition(partial);
        int color = Ui.faded(0xFFFFFFFF);

        pose.pushMatrix();
        pose.scale(1 / k);
        Ui.round(g, 0, 0, d, d, round ? half : Math.round(3 * k), Ui.faded(Ui.alpha(Ui.hud(), f.back ? Math.max(0.55f, f.opacity) : 0.55f)));
        if (f.on && map != null && me != null && mc.level == level && !mc.level.dimensionType().hasCeiling()) {
            float ox = (float) (me.x - Math.floor(me.x / TEXTURE) * TEXTURE), oz = (float) (me.z - Math.floor(me.z / TEXTURE) * TEXTURE);
            if (!round) g.enableScissor(0, 0, d, d);
            pose.pushMatrix();
            pose.translate(half, half);
            pose.rotate(angle);
            if (round) {
                // strips of a circle stay a circle however the picture is turned
                float radius = half - k;
                for (int i = 0, last = -Math.round(radius); i < STRIPS; i++) {
                    int to = Math.round(radius * (float) Math.sin(Math.PI * (i + 1) / STRIPS - Math.PI / 2));
                    if (to <= last) continue;
                    float mid = (last + to) / 2f;
                    int wide = Math.round((float) Math.sqrt(Math.max(0, radius * radius - mid * mid)));
                    strip(g, -wide, last, wide, to, ox, oz, perPixel, color);
                    last = to;
                }
            } else {
                int far = turn ? Math.round(half * 1.42f) : half;
                strip(g, -far, -far, far, far, ox, oz, perPixel, color);
            }
            pose.popMatrix();
            if (!round) g.disableScissor();
            if (Features.get("waypoints").on) points(g, me, angle, perPixel, half, k, round);
        }
        ring(g, d, round, k, color);
        // the player's own arrow
        int a = Math.max(8, Math.round(9 * k));
        if (arrow == null || arrowSize != a) {
            if (arrow != null) arrow.close();
            arrow = arrow(arrowSize = a);
        }
        pose.translate(half, half);
        pose.rotate(turn ? 0 : (float) Math.toRadians(yaw + 180));
        int edge = a / 2 + Math.max(1, Math.round(1.2f * k));
        Art.blit(g, arrow, -edge, -edge, edge, edge, 0, 1, 0, 1, Ui.faded(0xE0101418));
        Art.blit(g, arrow, -a / 2, -a / 2, a - a / 2, a - a / 2, 0, 1, 0, 1, color);
        pose.popMatrix();

        Font font = Fonts.hud(Hud.scale(f));
        // where north is
        float nx = (float) Math.sin(angle), ny = -(float) Math.cos(angle);
        float reach = (SIZE / 2f - 7) / (round ? 1 : Math.max(Math.abs(nx), Math.abs(ny)));
        int tx = Math.round(SIZE / 2f + nx * reach), ty = Math.round(SIZE / 2f + ny * reach);
        Ui.round(g, tx - 5, ty - 5, 11, 11, 5, Ui.faded(0xC0101418));
        Hud.draw(g, font, "N", tx + 1 - (font.width("N") + 1) / 2, ty - 3, Ui.faded(0xFFFFFFFF), false);
        if (where != null) {
            int tw = Hud.textWidth(font, where), x = (SIZE - tw) / 2;
            Hud.back(g, f, x - 4, SIZE + 2, tw + 8, 12);
            Hud.text(g, font, f, where, x, SIZE + 4, 0);
        }
    }

    private static final String[] SHAPES = {"round", "square"};

    private void strip(GuiGraphicsExtractor g, int x0, int y0, int x1, int y1, float ox, float oz, float perPixel, int color) {
        Art.blit(g, map, x0, y0, x1, y1, (ox + x0 * perPixel) / TEXTURE, (ox + x1 * perPixel) / TEXTURE,
            (oz + y0 * perPixel) / TEXTURE, (oz + y1 * perPixel) / TEXTURE, color);
    }

    /** Our own waypoints; those outside the map wait at its edge. */
    private static void points(GuiGraphicsExtractor g, Vec3 me, float angle, float perPixel, int half, float k, boolean round) {
        var list = Overgrove.here();
        if (list == null) return;
        float cos = (float) Math.cos(angle), sin = (float) Math.sin(angle), room = half - 7 * k;
        int dot = Math.max(2, Math.round(2.5f * k)), rim = Math.max(1, Math.round(k));
        for (int i = 0; i < list.size(); i++) {
            var p = list.get(i);
            if (!p.shown) continue;
            float dx = (float) (p.x + 0.5 - me.x) / perPixel, dz = (float) (p.z + 0.5 - me.z) / perPixel;
            float x = dx * cos - dz * sin, y = dx * sin + dz * cos;
            float out = round ? (float) Math.hypot(x, y) : Math.max(Math.abs(x), Math.abs(y));
            if (out > room) {
                x *= room / out;
                y *= room / out;
            }
            int sx = half + Math.round(x), sy = half + Math.round(y), all = dot + rim;
            Ui.round(g, sx - all, sy - all, 2 * all, 2 * all, all, Ui.faded(0xFFFFFFFF));
            Ui.round(g, sx - dot, sy - dot, 2 * dot, 2 * dot, dot, Ui.faded(Overgrove.COLORS[p.color]));
        }
    }

    /** The glass edge: a light line that is brightest at the top, a dark rim outside it, a soft shade inside. */
    private void ring(GuiGraphicsExtractor g, int d, boolean round, float k, int color) {
        if (ring == null || ringSize != d || ringRound != round) {
            if (ring != null) ring.close();
            ringSize = d;
            ringRound = round;
            float half = d / 2f, corner = round ? half : 4 * k;
            try (NativeImage i = new NativeImage(d, d, false)) {
                for (int y = 0; y < d; y++) {
                    for (int x = 0; x < d; x++) {
                        float qx = Math.abs(x + 0.5f - half) - (half - corner), qy = Math.abs(y + 0.5f - half) - (half - corner);
                        float s = (float) Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - corner;
                        int c;
                        if (s > -1.2f * k) c = argb(round ? 0.75f * (0.5f - s) : 0.75f, 0x101418);
                        else if (s > -2.6f * k) c = argb(0.75f - 0.5f * y / d, 0xFFFFFF);
                        else c = argb(0.35f * (1 + (s + 2.6f * k) / (4 * k)), 0x000000);
                        i.setPixel(x, y, c);
                    }
                }
                ring = TextureResources.from2dImage(() -> "overgrove minimap edge", i, RenderSystem.getSamplerCache().getClampToEdge(FilterMode.LINEAR));
            }
        }
        Art.blit(g, ring, 0, 0, d, d, 0, 1, 0, 1, color);
    }

    private static int argb(float alpha, int rgb) {
        return Math.round(Math.clamp(alpha, 0, 1) * 255) << 24 | rgb;
    }

    /** An arrow head pointing up, smoothed by sampling each pixel sixteen times. */
    private static TextureResources arrow(int n) {
        float[] px = {0.5f, 0.92f, 0.5f, 0.08f}, py = {0.02f, 0.96f, 0.74f, 0.96f};
        try (NativeImage i = new NativeImage(n, n, false)) {
            for (int y = 0; y < n; y++) {
                for (int x = 0; x < n; x++) {
                    int in = 0;
                    for (int s = 0; s < 16; s++) {
                        float ax = (x + (s % 4 + 0.5f) / 4) / n, ay = (y + (s / 4 + 0.5f) / 4) / n;
                        boolean inside = false;
                        for (int a = 0, b = 3; a < 4; b = a++)
                            if (py[a] > ay != py[b] > ay && ax < (px[b] - px[a]) * (ay - py[a]) / (py[b] - py[a]) + px[a]) inside = !inside;
                        if (inside) in++;
                    }
                    i.setPixel(x, y, argb(in / 16f, 0xFFFFFF));
                }
            }
            return TextureResources.from2dImage(() -> "overgrove minimap arrow", i, RenderSystem.getSamplerCache().getClampToEdge(FilterMode.LINEAR));
        }
    }
}
