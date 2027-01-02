package overgrove;

import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import com.mojang.renderpearl.api.textures.FilterMode;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import net.minecraft.client.Minecraft;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.model.player.PlayerCapeModel;
import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.entity.LivingEntityRenderer;
import net.minecraft.client.renderer.entity.layers.RenderLayer;
import net.minecraft.client.renderer.entity.RenderLayerParent;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import net.minecraft.client.renderer.rendertype.RenderType;
import net.minecraft.client.renderer.rendertype.RenderTypes;
import net.minecraft.client.renderer.texture.ExternalTextureProvider;
import net.minecraft.client.renderer.texture.OverlayTexture;
import net.minecraft.client.renderer.texture.TextureResources;
import net.minecraft.core.component.DataComponents;
import net.minecraft.resources.Identifier;

/** Our own capes, hats and wings, all drawn by code. Only the local player wears them in this version. */
public final class Cosmetics extends RenderLayer<AvatarRenderState, PlayerModel> {
    static final Features.F capes = Features.get("capes"), hats = Features.get("hats"), wings = Features.get("wings");
    static final String[] CAPE_IDS = {"leaf", "grove", "bloom", "night", "sunset", "aurora", "vine", "ember", "accent"};
    static final String[] CAPE_NAMES = {"Leaf", "Grove", "Bloom", "Night sky", "Sunset", "Aurora", "Vines", "Ember", "Your accent"};
    static final String[] HAT_IDS = {"crown", "leaves", "tophat", "party", "headphones", "halo"};
    static final String[] HAT_NAMES = {"Crown", "Leaf crown", "Top hat", "Party hat", "Headphones", "Halo"};
    static final String[] WING_IDS = {"leaf", "butterfly", "angel", "night"};
    static final String[] WING_NAMES = {"Leaf", "Butterfly", "Angel", "Night"};
    /** The render state of the picture in our menu; no entity has a number below zero. */
    static final int PREVIEW = -7;
    /** The feature whose panel shows the picture: it is worn there even while switched off. */
    static String previewing = "";

    record Worn(String cape, String hat, String wings) {}

    private static Worn mine;
    private static int seen = -1;

    static UUID local() {
        return Minecraft.getInstance().getUser().getProfileId();
    }

    /** What the player with this id wears, or null. Sharing would add the others here; today only the local player has anything. */
    static Worn worn(UUID player) {
        if (!player.equals(local())) return null;
        if (seen != Features.version) {
            seen = Features.version;
            mine = new Worn(Extras.choice(capes, "design", CAPE_IDS), Extras.choice(hats, "design", HAT_IDS), Extras.choice(wings, "design", WING_IDS));
        }
        return mine;
    }

    private PlayerCapeModel cape;
    private float phase;
    private long last;

    public Cosmetics(RenderLayerParent<AvatarRenderState, PlayerModel> parent) {
        super(parent);
    }

    private static boolean shows(Features.F f, boolean preview) {
        return f.on || preview && f.id.equals(previewing);
    }

    @Override
    public void submit(PoseStack pose, SubmitNodeCollector nodes, int light, AvatarRenderState state, float yRot, float xRot) {
        boolean preview = state.id == PREVIEW;
        if (!preview && !capes.on && !hats.on && !wings.on || state.isInvisible || state.isSpectator) return;
        Minecraft mc = Minecraft.getInstance();
        UUID who;
        if (preview || mc.player != null && state.id == mc.player.getId()) who = local();
        else return; // others: their id would be looked up here once there is sharing
        Worn w = worn(who);
        if (w == null) return;
        int overlay = LivingEntityRenderer.getOverlayCoords(state, 0);
        boolean gliding = state.chestEquipment.has(DataComponents.GLIDER), armour = !state.chestEquipment.isEmpty();
        boolean caped = !gliding && shows(capes, preview);
        if (caped) {
            try {
                if (cape == null) cape = new PlayerCapeModel(PlayerCapeModel.createCapeLayer().bakeRoot());
                Identifier texture = capeTexture(w.cape);
                // Minecraft's own cape layer comes after ours and would draw through it
                state.showCape = false;
                pose.pushPose();
                if (armour) pose.translate(0, -0.053125f, 0.06875f);
                nodes.submitModel(cape, state, pose, RenderTypes.entitySolid(texture), light, overlay, state.outlineColor);
                pose.popPose();
            } catch (Exception | LinkageError e) {
                Features.fail(capes, e);
            }
        }
        if (state.headEquipment.isEmpty() && shows(hats, preview)) {
            try {
                Mesh hat = hat(w.hat);
                pose.pushPose();
                getParentModel().head.translateAndRotate(pose);
                draw(nodes, pose, hat, w.hat.equals("halo") ? 0xF000F0 : light, overlay);
                pose.popPose();
            } catch (Exception | LinkageError e) {
                Features.fail(hats, e);
            }
        }
        if (!gliding && shows(wings, preview)) {
            try {
                Mesh wing = wing(w.wings);
                long now = System.nanoTime();
                float dt = Math.min(0.1f, (now - last) / 1e9f);
                last = now;
                boolean fast = !preview && mc.player != null && !mc.player.onGround() && !mc.player.isInWater()
                    && (mc.player.getAbilities().flying || mc.player.getDeltaMovement().y < -0.25);
                phase = (phase + dt * (fast ? 14 : 2.2f)) % (float) (Math.PI * 2);
                float angle = 0.5f + (float) Math.sin(phase) * (fast ? 0.45f : 0.16f);
                pose.pushPose();
                getParentModel().body.translateAndRotate(pose);
                // behind the cape and the chest armor
                pose.translate(0, 1.5f / 16, (caped ? 3.6f : armour ? 3.2f : 2.3f) / 16);
                for (int side = -1; side <= 1; side += 2) {
                    pose.pushPose();
                    pose.translate(side * 0.8f / 16, 0, 0);
                    pose.scale(side, 1, 1);
                    pose.mulPose(new org.joml.Matrix4f().rotationY(-angle));
                    draw(nodes, pose, wing, light, overlay);
                    pose.popPose();
                }
                pose.popPose();
            } catch (Exception | LinkageError e) {
                Features.fail(wings, e);
            }
        }
    }

    // ---- block-built models ----

    /** Corners of quads in blocks, and for each quad its direction and color. */
    record Mesh(float[] at, float[] normal, int[] color) {}

    private static Identifier white;

    private static Identifier register(String name, NativeImage image) {
        Identifier id = Identifier.fromNamespaceAndPath("overgrove", "cosmetic/" + name);
        TextureResources t = TextureResources.from2dImage(() -> "overgrove " + name, image, RenderSystem.getSamplerCache().getClampToEdge(FilterMode.NEAREST));
        Minecraft.getInstance().getTextureManager().registerProvider(id, new ExternalTextureProvider(t));
        image.close();
        return id;
    }

    private static void draw(SubmitNodeCollector nodes, PoseStack pose, Mesh m, int light, int overlay) {
        if (white == null) {
            NativeImage i = new NativeImage(4, 4, false);
            for (int x = 0; x < 16; x++) i.setPixel(x % 4, x / 4, -1);
            white = register("white", i);
        }
        RenderType type = RenderTypes.entityCutout(white);
        nodes.submitCustomGeometry(pose, type, (at, out) -> quads(at, out, m, light, overlay));
    }

    private static void quads(PoseStack.Pose pose, VertexConsumer out, Mesh m, int light, int overlay) {
        for (int q = 0, v = 0; q < m.color.length; q++) {
            for (int c = 0; c < 4; c++, v += 3) {
                out.addVertex(pose, m.at[v], m.at[v + 1], m.at[v + 2]).setColor(m.color[q]).setUv(0.5f, 0.5f).setOverlay(overlay).setLight(light)
                    .setNormal(pose, m.normal[q * 3], m.normal[q * 3 + 1], m.normal[q * 3 + 2]);
            }
        }
    }

    /** Gathers boxes, given in sixteenths of a block; y goes down, -z is the front. */
    private static final class Build {
        final List<float[]> quads = new ArrayList<>();
        final List<Integer> colors = new ArrayList<>();

        /** sides: which faces are drawn, as bits -x, +x, -y, +y, -z, +z. */
        Build box(float x, float y, float z, float w, float h, float d, int color, int sides) {
            float X = x + w, Y = y + h, Z = z + d;
            float[][] f = {{-1, 0, 0, x, y, z, x, Y, z, x, Y, Z, x, y, Z}, {1, 0, 0, X, y, z, X, y, Z, X, Y, Z, X, Y, z},
                {0, -1, 0, x, y, z, x, y, Z, X, y, Z, X, y, z}, {0, 1, 0, x, Y, z, X, Y, z, X, Y, Z, x, Y, Z},
                {0, 0, -1, x, y, z, X, y, z, X, Y, z, x, Y, z}, {0, 0, 1, x, y, Z, x, Y, Z, X, Y, Z, X, y, Z}};
            for (int i = 0; i < 6; i++) {
                if ((sides & 1 << i) == 0) continue;
                quads.add(f[i]);
                colors.add(color);
            }
            return this;
        }

        Build box(float x, float y, float z, float w, float h, float d, int color) {
            return box(x, y, z, w, h, d, color, 63);
        }

        Mesh done() {
            int n = quads.size();
            float[] at = new float[n * 12], normal = new float[n * 3];
            int[] color = new int[n];
            for (int q = 0; q < n; q++) {
                for (int i = 0; i < 3; i++) normal[q * 3 + i] = quads.get(q)[i];
                for (int i = 0; i < 12; i++) at[q * 12 + i] = quads.get(q)[3 + i] / 16;
                color[q] = colors.get(q);
            }
            return new Mesh(at, normal, color);
        }
    }

    private static final Map<String, Mesh> meshes = new HashMap<>();

    /** The head is 8 wide, from y -8 (top) to 0. The hat layer of the skin reaches half a unit further. */
    private static Mesh hat(String id) {
        Mesh m = meshes.get("hat " + id);
        if (m != null) return m;
        Build b = new Build();
        switch (id) {
            case "crown" -> {
                int gold = 0xFFF6C445, shade = 0xFFD99A24;
                ring(b, 4.7f, -9.6f, 1.8f, 0.8f, gold);
                ring(b, 4.75f, -8.5f, 0.4f, 0.85f, shade);
                for (float[] p : new float[][] {{-4.7f, -4.7f}, {3.5f, -4.7f}, {-4.7f, 3.5f}, {3.5f, 3.5f}, {-0.6f, -4.7f}, {-0.6f, 3.9f}, {-4.7f, -0.6f}, {3.9f, -0.6f}}) {
                    boolean corner = Math.abs(p[0]) > 2 && Math.abs(p[1]) > 2;
                    float w = p[0] == -0.6f ? 1.2f : corner ? 1.2f : 0.8f, d = p[1] == -0.6f ? 1.2f : corner ? 1.2f : 0.8f;
                    b.box(p[0], corner ? -12 : -11.4f, p[1], w, corner ? 2.4f : 1.8f, d, gold);
                }
                b.box(-0.7f, -9.3f, -5, 1.4f, 1.2f, 0.4f, 0xFFFF5FA8).box(-3.2f, -9.1f, -4.9f, 1, 0.8f, 0.3f, 0xFF52D6E8).box(2.2f, -9.1f, -4.9f, 1, 0.8f, 0.3f, 0xFF52D6E8);
            }
            case "leaves" -> {
                ring(b, 4.8f, -8.2f, 0.7f, 0.6f, 0xFF7A5230);
                int[] greens = {0xFF4E9F4A, 0xFF76C455, 0xFF35803F};
                for (int i = 0; i < 20; i++) {
                    float t = i / 5f;
                    int side = (int) t;
                    float along = -4.6f + (t - side) * 9.2f;
                    float x = side == 0 ? along : side == 1 ? 4.6f : side == 2 ? -along : -4.6f;
                    float z = side == 0 ? -4.6f : side == 1 ? along : side == 2 ? 4.6f : -along;
                    float up = i % 2 == 0 ? 1.5f : 0.8f;
                    b.box(x - 0.8f, -8.1f - up, z - 0.5f, 1.6f, 1.2f, 1, greens[i % 3]).box(x - 0.4f, -8.9f - up, z - 0.3f, 0.8f, 0.8f, 0.6f, greens[(i + 1) % 3]);
                }
                b.box(-0.8f, -9.4f, -5.5f, 1.6f, 1.6f, 0.6f, 0xFFFF7FC0).box(-0.35f, -8.95f, -5.7f, 0.7f, 0.7f, 0.3f, 0xFFFFE27A);
            }
            case "tophat" -> b.box(-6, -9, -6, 12, 0.9f, 12, 0xFF24202C).box(-3.8f, -16, -3.8f, 7.6f, 7, 7.6f, 0xFF2C2736)
                .box(-3.95f, -10.8f, -3.95f, 7.9f, 1.8f, 7.9f, 0xFFE8559C).box(-3.9f, -16.1f, -3.9f, 7.8f, 0.5f, 7.8f, 0xFF39334A);
            case "party" -> {
                int[] bands = {0xFFFF6FB5, 0xFFFFE27A, 0xFF6FD3FF, 0xFFFF6FB5, 0xFFFFE27A, 0xFF6FD3FF, 0xFFFF6FB5};
                for (int i = 0; i < bands.length; i++) {
                    float half = 3.4f - i * 0.46f;
                    b.box(-half, -9.5f - i * 1.25f, -half, half * 2, 1.25f, half * 2, bands[i]);
                }
                b.box(-1.1f, -18.6f, -1.1f, 2.2f, 1.9f, 2.2f, 0xFFFFFFFF);
            }
            case "headphones" -> {
                int body = 0xFF2E2A3A, pad = 0xFFE8559C;
                b.box(-5.6f, -9.6f, -1, 11.2f, 1, 2, body).box(-5.6f, -8.6f, -1, 1, 4, 2, body).box(4.6f, -8.6f, -1, 1, 4, 2, body).box(-3, -10.1f, -0.8f, 6, 0.5f, 1.6f, pad);
                for (int s = -1; s <= 1; s += 2) {
                    b.box(s < 0 ? -6.2f : 4.6f, -6, -2.3f, 1.6f, 4.4f, 4.6f, body).box(s < 0 ? -6.8f : 6.2f, -5.4f, -1.7f, 0.6f, 3.2f, 3.4f, pad);
                }
            }
            default -> ring(b, 4.2f, -12.8f, 1.3f, 1.4f, 0xFFFFE9A0);
        }
        meshes.put("hat " + id, m = b.done());
        return m;
    }

    /** A square ring round the middle, its outer edge at half, t thick. */
    private static void ring(Build b, float half, float y, float h, float t, int color) {
        b.box(-half, y, -half, half * 2, h, t, color).box(-half, y, half - t, half * 2, h, t, color)
            .box(-half, y, -half + t, t, h, half * 2 - t * 2, color).box(half - t, y, -half + t, t, h, half * 2 - t * 2, color);
    }

    /** Wings drawn as small pictures: one letter a unit, the hinge at the left. */
    private static final String[][] WING_ART = {
        {"........dddd..", ".....dddgggd..", "...ddgggggld..", "..dggglgglgd..", ".dgggglglggd..", "dggllllllgd...", "dvvvvvvvggd...",
            "dgglgggvggd...", "dggglggggd....", ".dggglgdd.....", "..ddggd.......", "....dd........"},
        {"......kkkkk..", "....kkpppppk.", "..kkpppwpppk.", ".kpppppppppk.", "kppppwppppk..", "kvvpppppkk...", "kvvvpppk.....", "kppppppkk....", "kpppwpppk....",
            ".kppppppk....", ".kkppwpk.....", "...kkkk......"},
        {"....ssssssss..", "..ssswwwwwwss.", ".sswwwwwwwwws.", "sswwwwswwswws.", "swwwswwswwsws.", "swswwswwswws.s", "swwswwswwsws..", "sswswwswwsw...",
            ".swwswwsws....", ".ssws.sws.....", "..sw..sw......", "..s...s......."},
        {"..........n...", "........nnn...", ".....nnnnmn...", "..nnnmmmmmnn..", "nnnnnnnnnnmmn.", "nmmmsmmmnmmmmn", "nmmmmmmnmmsmmn", "nmmmmmnmmmmmmn",
            "nmsmmnmmmnnmn.", "nmmmnmmmn..n..", "nn.nn.mn......", "n..n...n......"}};
    private static final String LETTERS = "dglvkpwsnm";
    private static final int[] TONES = {0xFF1F5A34, 0xFF56B45A, 0xFF9BE07A, 0xFFE7F7B0, 0xFF3A1F3F, 0xFFFF7FC5, 0xFFFFFFFF, 0xFFC9D2E8, 0xFF1B1740, 0xFF453A8C};

    private static Mesh wing(String id) {
        Mesh m = meshes.get("wing " + id);
        if (m != null) return m;
        int n = List.of(WING_IDS).indexOf(id);
        String[] art = WING_ART[n];
        Build b = new Build();
        for (int y = 0; y < art.length; y++) {
            for (int x = 0; x < art[y].length(); x++) {
                char c = art[y].charAt(x);
                if (c == '.') continue;
                // faces between two squares of the picture are never seen
                int sides = 48 | (full(art, x - 1, y) ? 0 : 1) | (full(art, x + 1, y) ? 0 : 2) | (full(art, x, y - 1) ? 0 : 4) | (full(art, x, y + 1) ? 0 : 8);
                int color = TONES[LETTERS.indexOf(c)];
                // the night wing's single light squares are stars
                if (n == 3 && c == 's') color = 0xFFFFE9A0;
                b.box(x, y - 5, -0.3f, 1, 1, 0.6f, color, sides);
            }
        }
        meshes.put("wing " + id, m = b.done());
        return m;
    }

    private static boolean full(String[] art, int x, int y) {
        return y >= 0 && y < art.length && x >= 0 && x < art[y].length() && art[y].charAt(x) != '.';
    }

    // ---- capes ----

    private static final Map<String, Identifier> made = new HashMap<>();
    private static int accentMade;

    private static Identifier capeTexture(String design) {
        if (design.equals("accent") && accentMade != Ui.theme.accent()) {
            made.remove(design);
            accentMade = Ui.theme.accent();
        }
        Identifier id = made.get(design);
        if (id == null) made.put(design, id = register("cape_" + design, paint(design, Ui.theme.accent())));
        return id;
    }

    /** Eight times Minecraft's 64 by 32 cape sheet: the outer face is at 8,8 and 80 by 128, the inner one at 96,8. */
    private static NativeImage paint(String design, int accent) {
        NativeImage i = new NativeImage(512, 256, true);
        for (int y = 0; y < 136; y++) {
            for (int x = 0; x < 176; x++) {
                boolean inner = x >= 88 && y >= 8;
                float u = Math.clamp((x - (inner ? 96 : 8)) + 0.5f, 0.5f, 79.5f), v = Math.clamp(y - 8 + 0.5f, 0.5f, 127.5f);
                int c = pixel(design, u, v, accent);
                i.setPixel(x, y, inner ? mix(c, 0xFF000000, 0.35f) : c);
            }
        }
        return i;
    }

    private static int mix(int a, int b, float t) {
        t = Math.clamp(t, 0, 1);
        int r = 0xFF000000;
        for (int s = 0; s < 24; s += 8) r |= Math.round((a >> s & 255) * (1 - t) + (b >> s & 255) * t) << s;
        return r;
    }

    /** A leaf from its stem to its tip: how far inside, and on the midrib below zero. */
    private static int leaf(int under, float u, float v, float cx, float cy, float length, float lean, int color, int rib) {
        float dx = u - cx, dy = v - cy, s = (float) Math.sin(lean), c = (float) Math.cos(lean);
        float along = (dx * s - dy * c) / length + 0.5f, across = (dx * c + dy * s) / length;
        if (along < 0 || along > 1) return under;
        float wide = 0.34f * (float) Math.pow(Math.sin(Math.PI * Math.pow(along, 0.8)), 0.9);
        if (Math.abs(across) > wide) return under;
        return Math.abs(across) < 0.018f && along < 0.85f ? rib : color;
    }

    private static boolean dot(float u, float v, float x, float y, float r) {
        return (u - x) * (u - x) + (v - y) * (v - y) <= r * r;
    }

    /** One dot of a design; u is 0 to 80 across, v 0 to 128 down. */
    private static int pixel(String design, float u, float v, int accent) {
        float t = v / 128;
        boolean edge = u < 4 || u > 76 || v < 4 || v > 124;
        switch (design) {
            case "leaf" -> {
                int c = mix(0xFF2F7D4A, 0xFF17452C, t);
                if (edge) return 0xFFFF8FD0;
                c = leaf(c, u, v, 40, 52, 58, 0.6f, 0xFFF2FBEA, 0xFF2F7D4A);
                return dot(u, v, 20, 80, 3) ? 0xFFFF8FD0 : c;
            }
            case "grove" -> {
                int c = mix(0xFFBFE9C8, 0xFF6FBF8E, t * 1.4f);
                if (dot(u, v, 56, 28, 10)) c = 0xFFFFF4C2;
                float[][] rows = {{70, 0, 20, 30}, {90, 11, 18, 28}, {110, 4, 22, 32}};
                int[] greens = {0xFF3E8E5A, 0xFF27683F, 0xFF12402A};
                for (int r = 0; r < 3; r++) {
                    float off = (u + rows[r][1]) % rows[r][2] - rows[r][2] / 2;
                    float top = rows[r][0] - rows[r][3] / 2 + Math.abs(off) * 2.4f;
                    if (v > top || v > rows[r][0] + 6) c = greens[r];
                }
                return c;
            }
            case "bloom" -> {
                int c = mix(0xFFFF9FD6, 0xFFD9468F, t);
                for (float[] f : new float[][] {{40, 50, 1}, {18, 100, 0.55f}, {62, 22, 0.45f}}) {
                    for (int p = 0; p < 5; p++) {
                        double a = p * Math.PI * 2 / 5;
                        if (dot(u, v, f[0] + (float) Math.sin(a) * 15 * f[2], f[1] - (float) Math.cos(a) * 15 * f[2], 10 * f[2])) c = 0xFFFFF0F8;
                    }
                    if (dot(u, v, f[0], f[1], 7 * f[2])) c = 0xFFFFD45E;
                }
                c = leaf(c, u, v, 54, 90, 30, 2.3f, 0xFF3E8E5A, 0xFF9BE07A);
                return c;
            }
            case "night" -> {
                int c = mix(0xFF0B0E2A, 0xFF2E2A6B, t);
                int cell = ((int) (u / 10) * 73 + (int) (v / 10) * 151) % 17;
                if (cell % 3 == 0 && dot(u % 10, v % 10, 2 + cell % 6, 2 + cell % 5, cell == 0 ? 2.2f : 1.1f)) c = 0xFFFFF6D0;
                if (dot(u, v, 50, 34, 15) && !dot(u, v, 57, 29, 13)) c = 0xFFFFE9A0;
                return v > 112 - 9 * (float) Math.sin(u / 17) ? 0xFF070918 : c;
            }
            case "sunset" -> {
                int c = t < 0.4f ? mix(0xFF4A2E7D, 0xFFD94F8C, t / 0.4f) : mix(0xFFD94F8C, 0xFFFFB45C, (t - 0.4f) / 0.35f);
                if (dot(u, v, 40, 88, 22) && !(v > 80 && (int) v % 7 < 2)) c = 0xFFFFE08A;
                if (v > 96) c = mix(0xFF6A2F6B, 0xFF2A1740, (v - 96) / 32);
                if (v > 98 && (int) v % 8 < 2 && Math.abs(u - 40) < 22 - (v - 96) * 0.6f) c = 0xFFFF9E6B;
                return c;
            }
            case "aurora" -> {
                int c = mix(0xFF081426, 0xFF10283A, t);
                for (int k = 0; k < 3; k++) {
                    float mid = 30 + k * 24 + 13 * (float) Math.sin(u / 15 + k * 2);
                    float d = v - mid;
                    if (d > -26 && d < 5) c = mix(c, new int[] {0xFF5CF2B0, 0xFF52D6E8, 0xFFB98CFF}[k], d < 0 ? 1 + d / 26 : 1 - d / 5);
                }
                return c;
            }
            case "vine" -> {
                int c = mix(0xFF1B2B22, 0xFF101A16, t);
                for (int k = 0; k < 2; k++) {
                    float x = 22 + k * 36 + 9 * (float) Math.sin(v / 14 + k * 3);
                    if (Math.abs(u - x) < 2) c = 0xFF4E9F4A;
                }
                for (int n = 0; n < 10; n++) {
                    int k = n % 2;
                    float y = 12 + n * 11.5f, x = 22 + k * 36 + 9 * (float) Math.sin(y / 14 + k * 3), side = n % 4 < 2 ? 1 : -1;
                    c = leaf(c, u, v, x + side * 8, y - 3, 18, side * 1.1f, n % 3 == 0 ? 0xFF9BE07A : 0xFF5FB558, 0xFF2F7D4A);
                }
                return dot(u, v, 40, 30, 4) || dot(u, v, 38, 96, 4) ? 0xFFFF8FD0 : c;
            }
            case "ember" -> {
                int c = mix(0xFF1D141C, 0xFF3A1822, t);
                float flame = 88 + 14 * (float) Math.sin(u / 7) + 7 * (float) Math.sin(u / 3.1f);
                if (v > flame) c = 0xFFD9463A;
                if (v > flame + 13) c = 0xFFFF8A3D;
                if (v > flame + 26) c = 0xFFFFD45E;
                for (float[] s : new float[][] {{20, 62}, {55, 48}, {38, 30}, {64, 72}, {14, 34}}) if (dot(u, v, s[0], s[1], 2.2f)) c = 0xFFFF9E4D;
                return c;
            }
            default -> {
                int c = mix(mix(accent, 0xFFFFFFFF, 0.15f), mix(accent, 0xFF000000, 0.35f), t);
                // dark leaf on a light accent, light leaf on a dark one
                boolean light = (accent >> 16 & 255) * 3 + (accent >> 8 & 255) * 6 + (accent & 255) > 1500;
                int ink = mix(accent, light ? 0xFF000000 : 0xFFFFFFFF, 0.8f);
                if (edge) return ink;
                return leaf(c, u, v, 40, 60, 54, 0.6f, ink, c);
            }
        }
    }
}
