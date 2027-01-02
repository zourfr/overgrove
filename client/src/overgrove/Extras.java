package overgrove;

import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.renderpearl.api.textures.GpuTextureView;
import java.util.*;
import java.util.concurrent.ThreadLocalRandom;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.LevelRenderer;
import net.minecraft.client.renderer.culling.Frustum;
import net.minecraft.client.renderer.debug.ChunkBorderRenderer;
import net.minecraft.client.renderer.debug.EntityHitboxDebugRenderer;
import net.minecraft.client.renderer.state.level.BlockOutlineRenderState;
import net.minecraft.core.BlockPos;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.particles.ParticleOptions;
import net.minecraft.core.particles.ParticleType;
import net.minecraft.core.particles.ParticleTypes;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.gizmos.GizmoStyle;
import net.minecraft.gizmos.Gizmos;
import net.minecraft.network.chat.Component;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.TooltipFlag;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.phys.shapes.Shapes;

/**
 * The small changes to how the game looks and behaves. Settings are read when they change, so that a hook of a feature
 * that is off only looks at one field.
 */
public final class Extras {
    private static final Features.F sneak = Features.get("toggle-sneak"), sprint = Features.get("toggle-sprint"), cross = Features.get("crosshair"),
        outline = Features.get("block-outline"), hit = Features.get("hit-color"), shake = Features.get("hurt-shake"), time = Features.get("time"),
        weather = Features.get("weather"), bright = Features.get("full-brightness"), fire = Features.get("low-fire"), particles = Features.get("particles"),
        borders = Features.get("chunk-borders"), boxes = Features.get("hitboxes"), tooltips = Features.get("tooltips"), shulker = Features.get("shulker-preview"),
        nick = Features.get("nick-hider"), death = Features.get("death-waypoint"), scores = Features.get("scoreboard"), shots = Features.get("screenshots"),
        boss = Features.get("boss-bar"), title = Features.get("titles"), list = Features.get("tab-list"), mist = Features.get("fog"), shield = Features.get("low-shield"),
        lie = Features.get("item-physics");

    public static boolean toggleSneak, toggleSprint, crosshair, blockOutline, fullBright, shulkerPreview, scoreboard, screenshots;
    private static boolean chunkBorders, hitboxes, showTooltips, deathPoint;
    public static boolean bossBar, titles, listPing, itemPhysics;
    public static float listScale = 1, shieldDrop, fog = 1;
    public static int listRows = 20;
    /** 1 leaves the game as it is. */
    public static float hurtShake = 1;
    /** How far the fire is moved down; 0 leaves it. */
    public static float fireDrop;
    /** The time of day shown, in ticks; -1 is the world's own. */
    public static int dayTime = -1;
    /** 0 clear, 1 rain, 2 thunder; -1 is the world's own. */
    public static int sky = -1;

    static final String[] SHAPES = {"cross", "t", "circle", "square", "dot"};
    static final String[] SKIES = {"clear", "rain", "thunder"};

    static String choice(Features.F f, String key, String[] all) {
        var v = Features.value(f, key);
        if (v != null && v.isJsonPrimitive()) for (String s : all) if (s.equals(v.getAsString())) return s;
        return all[0];
    }

    static String nickName(Features.F f) {
        var v = Features.value(f, "name");
        String s = v != null && v.isJsonPrimitive() ? Overgrove.clean(v.getAsString(), 16) : "";
        return s.isBlank() ? "Me" : s;
    }

    static void refresh() {
        Minecraft mc = Minecraft.getInstance();
        boolean sneaking = toggleSneak, sprinting = toggleSprint;
        toggleSneak = sneak.on;
        toggleSprint = sprint.on;
        // a key that was being kept down must not stay down once the feature is off
        if (mc != null && mc.options != null) {
            if (sneaking && !toggleSneak && !mc.options.toggleCrouch().get()) mc.options.keyShift.setDown(false);
            if (sprinting && !toggleSprint && !mc.options.toggleSprint().get()) mc.options.keySprint.setDown(false);
        }
        crosshair = cross.on;
        if (crosshair) shape();
        blockOutline = outline.on;
        if (blockOutline) {
            int c = outline.color != 0 ? outline.color : Ui.theme.text();
            float wide = Features.number(outline, "width", 3, 1, 10);
            boolean filled = Features.flag(outline, "fill", false);
            line = c;
            lineWidth = wide;
            fill = filled ? GizmoStyle.fill(Ui.alpha(c, Features.number(outline, "fillStrength", 0.25f, 0.05f, 1))) : null;
        }
        hurtShake = shake.on ? Features.number(shake, "power", 0.5f, 0, 1) : 1;
        fireDrop = fire.on ? (1 - Features.number(fire, "height", 0.5f, 0, 1)) * 0.5f : 0;
        dayTime = time.on ? Math.floorMod(Math.round((Features.number(time, "hour", 12, 0, 24) - 6) * 1000), 24000) : -1;
        sky = weather.on ? Arrays.asList(SKIES).indexOf(choice(weather, "sky", SKIES)) : -1;
        fullBright = bright.on;
        particleRules();
        chunkBorders = borders.on;
        hitboxes = boxes.on;
        showTooltips = tooltips.on;
        shulkerPreview = shulker.on;
        replaced = nick.on ? nickName(nick) : null;
        deathPoint = death.on;
        scoreboard = scores.on;
        bossBar = boss.on;
        titles = title.on;
        listPing = list.on && Features.flag(list, "ping", true);
        listScale = list.on ? Features.number(list, "scale", 1, 0.5f, 1.5f) : 1;
        listRows = list.on ? Math.round(Features.number(list, "rows", 25, 20, 40)) : 20;
        fog = mist.on ? Features.number(mist, "amount", 0.5f, 0, 2) : 1;
        shieldDrop = shield.on ? (1 - Features.number(shield, "height", 0.5f, 0, 1)) * 0.4f : 0;
        itemPhysics = lie.on;
        Chat.refresh();
        Tools.refresh();
        screenshots = shots.on;
        if (mc != null && mc.gameRenderer != null && mc.gameRenderer.overlayTexture() != null) tint(mc.gameRenderer.overlayTexture().getTextureView());
    }

    public static boolean toggles(Object key) {
        var o = Minecraft.getInstance().options;
        return toggleSneak && key == o.keyShift || toggleSprint && key == o.keySprint;
    }

    private static final String[] numbers = new String[1024];

    /** A ping as text, made once for each value. */
    public static String number(int n) {
        if (n < 0) return "?";
        if (n >= numbers.length) return "999+";
        String s = numbers[n];
        return s != null ? s : (numbers[n] = String.valueOf(n));
    }

    /** Pushes the fog away or pulls it closer; water, lava, snow and effects that blind keep theirs. */
    public static void fog(net.minecraft.client.Camera camera, net.minecraft.client.renderer.fog.FogData data) {
        var type = camera.getFogType();
        if (type != net.minecraft.world.level.material.FogType.ATMOSPHERIC && type != net.minecraft.world.level.material.FogType.NONE) return;
        if (camera.entity() instanceof net.minecraft.world.entity.LivingEntity e
            && (e.hasEffect(net.minecraft.world.effect.MobEffects.BLINDNESS) || e.hasEffect(net.minecraft.world.effect.MobEffects.DARKNESS))) return;
        float k = 1 / Math.max(0.001f, fog);
        data.environmentalStart *= k;
        data.environmentalEnd *= k;
        data.renderDistanceStart *= k;
        data.renderDistanceEnd *= k;
    }

    // ---- crosshair ----

    /** x, y, width, height of each part, around the middle pixel. */
    private static int[] parts = new int[0];
    private static int crossColor;
    private static boolean edged;

    private static void shape() {
        int len = Math.round(Features.number(cross, "length", 5, 1, 12)), gap = Math.round(Features.number(cross, "gap", 2, 0, 8)),
            t = Math.round(Features.number(cross, "thick", 1, 1, 4)), from = -(t / 2);
        String shape = choice(cross, "shape", SHAPES);
        List<int[]> list = new ArrayList<>();
        switch (shape) {
            case "cross", "t" -> {
                list.add(new int[] {from + t + gap, from, len, t});
                list.add(new int[] {from - gap - len, from, len, t});
                list.add(new int[] {from, from + t + gap, t, len});
                if (shape.equals("cross")) list.add(new int[] {from, from - gap - len, t, len});
            }
            case "circle" -> {
                // row by row, each run of pixels as one part
                int r = gap + len;
                for (int y = -r - t; y <= r + t; y++) {
                    int start = Integer.MIN_VALUE;
                    for (int x = -r - t; x <= r + t + 1; x++) {
                        double d = Math.hypot(x, y);
                        boolean in = d >= r - t / 2.0 && d < r + t / 2.0;
                        if (in && start == Integer.MIN_VALUE) start = x;
                        if (!in && start != Integer.MIN_VALUE) {
                            list.add(new int[] {start, y, x - start, 1});
                            start = Integer.MIN_VALUE;
                        }
                    }
                }
            }
            case "square" -> {
                int r = gap + len, side = 2 * r + t;
                list.add(new int[] {from - r, from - r, side, t});
                list.add(new int[] {from - r, from + r, side, t});
                list.add(new int[] {from - r, from - r + t, t, side - 2 * t});
                list.add(new int[] {from + r, from - r + t, t, side - 2 * t});
            }
            default -> {
            }
        }
        if (shape.equals("dot") || Features.flag(cross, "dot", false)) list.add(new int[] {from, from, t, t});
        int[] flat = new int[list.size() * 4];
        for (int i = 0; i < list.size(); i++) System.arraycopy(list.get(i), 0, flat, i * 4, 4);
        parts = flat;
        crossColor = cross.color != 0 ? cross.color : 0xFFFFFFFF;
        edged = Features.flag(cross, "outline", true);
    }

    /** Draws the crosshair around the pixel at x, y. The preview uses it while the feature is off too. */
    public static void crosshair(GuiGraphicsExtractor g, int x, int y) {
        if (!crosshair) shape();
        int[] p = parts;
        if (edged) for (int i = 0; i < p.length; i += 4) g.fill(x + p[i] - 1, y + p[i + 1] - 1, x + p[i] + p[i + 2] + 1, y + p[i + 1] + p[i + 3] + 1, 0xFF000000);
        for (int i = 0; i < p.length; i += 4) g.fill(x + p[i], y + p[i + 1], x + p[i] + p[i + 2], y + p[i + 1] + p[i + 3], crossColor);
    }

    // ---- block outline ----

    private static int line;
    private static float lineWidth;
    private static GizmoStyle fill;
    private static BlockPos at;
    private static AABB around;
    private static final Shapes.DoubleLineConsumer EDGE = (x1, y1, z1, x2, y2, z2) -> Gizmos.line(corner(x1, y1, z1), corner(x2, y2, z2), line, lineWidth);

    /** A hair outside the block, so that its faces do not swallow the line. */
    private static Vec3 corner(double x, double y, double z) {
        return new Vec3(at.getX() + x + (x > around.getCenter().x ? 0.002 : -0.002), at.getY() + y + (y > around.getCenter().y ? 0.002 : -0.002),
            at.getZ() + z + (z > around.getCenter().z ? 0.002 : -0.002));
    }

    public static void outline(LevelRenderer renderer, BlockOutlineRenderState state) {
        if (state.shape().isEmpty()) return;
        at = state.pos();
        around = state.shape().bounds();
        try (var collecting = renderer.collectPerFrameRenderThreadGizmos()) {
            state.shape().forAllEdges(EDGE);
            if (fill != null) for (AABB box : state.shape().toAabbs()) Gizmos.cuboid(box.move(at).inflate(0.002), fill);
        }
    }

    // ---- hit colour ----

    private static int tinted = 0x4CFF0000;

    /** The picture Minecraft lays over a hit mob: the upper half is the hit colour, the lower one the white of a creeper. */
    public static void tint(GpuTextureView view) {
        // strength in the highest byte; the game's own is 30% red
        int now = hit.on ? Math.round(Features.number(hit, "power", 0.3f, 0, 1) * 255) << 24 | (hit.color != 0 ? hit.color : 0xFFFF0000) & 0xFFFFFF : 0x4CFF0000;
        if (now == tinted || view.texture().isClosed()) return;
        tinted = now;
        int red = (255 - (now >>> 24)) << 24 | now & 0xFFFFFF;
        try (NativeImage image = new NativeImage(16, 16, false)) {
            for (int y = 0; y < 16; y++) {
                for (int x = 0; x < 16; x++) image.setPixel(x, y, y < 8 ? red : (int) ((1 - x / 15f * 0.75f) * 255) << 24 | 0xFFFFFF);
            }
            image.writeToGpuTexture(RenderSystem.getDevice().createCommandEncoder(), view.texture());
        }
    }

    // ---- particles ----

    private static boolean fewer;
    private static float amount;
    public static boolean noBreaking;
    private static final Set<ParticleType<?>> none = new HashSet<>();

    static final String[][] KINDS = {{"smoke", "Smoke"}, {"flames", "Flames"}, {"explosions", "Explosions"}, {"effects", "Potion effects"},
        {"crits", "Critical hits"}, {"rain", "Rain splashes"}, {"blocks", "Block breaking"}};

    private static void particleRules() {
        fewer = particles.on;
        noBreaking = false;
        none.clear();
        if (!fewer) return;
        amount = Features.number(particles, "amount", 1, 0, 1);
        if (!Features.flag(particles, "smoke", true)) Collections.addAll(none, ParticleTypes.SMOKE, ParticleTypes.LARGE_SMOKE, ParticleTypes.CAMPFIRE_COSY_SMOKE, ParticleTypes.CAMPFIRE_SIGNAL_SMOKE);
        if (!Features.flag(particles, "flames", true)) Collections.addAll(none, ParticleTypes.FLAME, ParticleTypes.SMALL_FLAME, ParticleTypes.SOUL_FIRE_FLAME);
        if (!Features.flag(particles, "explosions", true)) Collections.addAll(none, ParticleTypes.EXPLOSION, ParticleTypes.EXPLOSION_EMITTER, ParticleTypes.POOF);
        if (!Features.flag(particles, "effects", true)) Collections.addAll(none, ParticleTypes.EFFECT, ParticleTypes.ENTITY_EFFECT, ParticleTypes.INSTANT_EFFECT);
        if (!Features.flag(particles, "crits", true)) Collections.addAll(none, ParticleTypes.CRIT, ParticleTypes.ENCHANTED_HIT);
        if (!Features.flag(particles, "rain", true)) Collections.addAll(none, ParticleTypes.RAIN, ParticleTypes.SPLASH);
        noBreaking = !Features.flag(particles, "blocks", true) || amount == 0;
    }

    public static boolean drops(ParticleOptions o) {
        return fewer && (none.contains(o.getType()) || amount < 1 && ThreadLocalRandom.current().nextFloat() >= amount);
    }

    // ---- chunk borders and hitboxes ----

    private static ChunkBorderRenderer borderDrawing;
    private static EntityHitboxDebugRenderer boxDrawing;

    /** Minecraft's own debug drawing, while its gizmos are being collected. */
    public static void debug(Frustum frustum, double x, double y, double z, float partial) {
        if (!chunkBorders && !hitboxes) return;
        Minecraft mc = Minecraft.getInstance();
        if (mc.level == null || mc.showOnlyReducedInfo()) return;
        if (chunkBorders) {
            if (borderDrawing == null) borderDrawing = new ChunkBorderRenderer(mc);
            borderDrawing.emitGizmos(x, y, z, null, frustum, partial);
        }
        if (hitboxes) {
            if (boxDrawing == null) boxDrawing = new EntityHitboxDebugRenderer(mc);
            boxDrawing.emitGizmos(x, y, z, null, frustum, partial);
        }
    }

    // ---- tooltips ----

    public static void tooltip(ItemStack stack, TooltipFlag flag, List<Component> lines) {
        // an item whose tooltip is hidden comes as an empty list that cannot be added to
        if (!showTooltips || lines.isEmpty() || !(lines instanceof ArrayList)) return;
        if (Features.flag(tooltips, "durability", true) && stack.isDamageableItem() && !(flag.isAdvanced() && stack.isDamaged())) {
            lines.add(grey(T.t("Durability %d / %d", stack.getMaxDamage() - stack.getDamageValue(), stack.getMaxDamage())));
        }
        var food = stack.get(DataComponents.FOOD);
        if (food != null && Features.flag(tooltips, "food", true)) lines.add(grey(T.t("Food %d, saturation %.1f", food.nutrition(), food.saturation())));
        if (Features.flag(tooltips, "id", true) && !flag.isAdvanced()) lines.add(Component.literal("\u00a78" + BuiltInRegistries.ITEM.getKey(stack.getItem())));
    }

    private static Component grey(String s) {
        return Component.literal("\u00a77" + s);
    }

    // ---- nick hider ----

    private static String replaced;

    private static boolean letter(String s, int i) {
        if (i < 0 || i >= s.length()) return false;
        char c = s.charAt(i);
        // the letter of a formatting code is not part of a word
        if (i > 0 && s.charAt(i - 1) == '\u00a7') return false;
        return c == '_' || c < 128 && Character.isLetterOrDigit(c);
    }

    /** The player's own name, where it stands as a word, becomes the chosen one; on this screen only. */
    public static String nick(String s) {
        if (replaced == null) return s;
        String own = Minecraft.getInstance().getUser().getName();
        int found = own.isEmpty() ? -1 : s.indexOf(own);
        if (found < 0) return s;
        StringBuilder b = new StringBuilder();
        int from = 0;
        for (; found >= 0; found = s.indexOf(own, found + own.length())) {
            if (letter(s, found - 1) || letter(s, found + own.length())) continue;
            b.append(s, from, found).append(replaced);
            from = found + own.length();
        }
        return b.append(s, from, s.length()).toString();
    }

    // ---- death waypoint ----

    private static boolean dead;

    static void tick(Minecraft mc) {
        if (!deathPoint) return;
        boolean now = mc.player != null && mc.player.isDeadOrDying();
        if (now && !dead) {
            var list = Overgrove.here();
            if (list != null) {
                String name = T.t("Death");
                list.removeIf(p -> p.name.equals(name));
                var p = new Overgrove.Point();
                p.rename(name);
                p.x = mc.player.getBlockX();
                p.y = mc.player.getBlockY();
                p.z = mc.player.getBlockZ();
                p.color = 4;
                list.add(p);
                Overgrove.savePoints();
            }
        }
        dead = now;
    }
}
