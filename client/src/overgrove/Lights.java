package overgrove;

import java.util.Arrays;
import net.minecraft.client.Minecraft;
import net.minecraft.core.BlockPos;
import net.minecraft.util.LightCoordsUtil;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.item.ItemEntity;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.ItemStack;

/** Held and dropped light sources light up what is drawn around them. Only the picture: the world's light is untouched. */
public final class Lights {
    private static final Features.F feature = Features.get("dynamic-lights");
    private static final int MOST = 8, FAR = 24, REACH = 8;
    /** x, y, z, level for each source. Replaced as a whole: the chunk builders read it from their own threads. */
    private static volatile int[] sources = new int[0];
    private static final int[] found = new int[MOST * 4];
    private static int count, wait;

    static int sources() {
        return sources.length / 4;
    }

    static void tick(Minecraft mc) {
        if (!feature.on && sources.length == 0) return;
        if (mc.level == null) {
            sources = new int[0];
            return;
        }
        // rebuilding chunks is the price, so at most five times a second
        if (++wait < 4) return;
        wait = 0;
        count = 0;
        if (feature.on && mc.player != null) {
            add(mc.player);
            for (Entity e : mc.level.entitiesForRendering()) {
                if (count == MOST) break;
                if (e != mc.player && e.distanceToSqr(mc.player) < FAR * FAR) add(e);
            }
        }
        int[] old = sources;
        if (Arrays.equals(found, 0, count * 4, old, 0, old.length)) return;
        int[] now = Arrays.copyOf(found, count * 4);
        sources = now;
        dirty(mc, old);
        dirty(mc, now);
    }

    private static void add(Entity e) {
        int level = 0;
        if (e instanceof ItemEntity item) level = of(item.getItem());
        else if (e instanceof LivingEntity living) level = Math.max(of(living.getMainHandItem()), of(living.getOffhandItem()));
        if (level == 0) return;
        int at = count++ * 4;
        found[at] = e.getBlockX();
        found[at + 1] = (int) Math.floor(e.getEyeY());
        found[at + 2] = e.getBlockZ();
        found[at + 3] = level;
    }

    private static int of(ItemStack stack) {
        if (stack.getItem() instanceof BlockItem block) return block.getBlock().defaultBlockState().getLightEmission();
        return stack.is(net.minecraft.world.item.Items.LAVA_BUCKET) ? 15 : 0;
    }

    private static void dirty(Minecraft mc, int[] s) {
        for (int i = 0; i < s.length; i += 4) {
            mc.level.setSectionRangeDirty(s[i] - REACH >> 4, s[i + 1] - REACH >> 4, s[i + 2] - REACH >> 4, s[i] + REACH >> 4, s[i + 1] + REACH >> 4, s[i + 2] + REACH >> 4);
        }
    }

    public static int lit(int coords, BlockPos pos) {
        int[] s = sources;
        int block = LightCoordsUtil.block(coords), best = block;
        for (int i = 0; i < s.length; i += 4) {
            int x = pos.getX() - s[i], y = pos.getY() - s[i + 1], z = pos.getZ() - s[i + 2];
            int d = x * x + y * y + z * z;
            if (d < REACH * REACH) best = Math.max(best, Math.round(s[i + 3] * (1 - (float) Math.sqrt(d) / REACH)));
        }
        return best > block ? LightCoordsUtil.withBlock(coords, best) : coords;
    }
}
