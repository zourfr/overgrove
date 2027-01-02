package overgrove;

import net.minecraft.client.CameraType;
import net.minecraft.client.Minecraft;
import net.minecraft.client.model.HumanoidModel;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;

/** Emotes: our own keyframes laid over Minecraft's pose, seen by the player only. */
public final class Emotes {
    static final Features.F feature = Features.get("emotes");
    static final String[] IDS = {"wave", "dance", "clap", "point", "bow", "sit", "cheer", "facepalm"};
    static final String[] NAMES = {"Wave", "Dance", "Clap", "Point", "Bow", "Sit", "Cheer", "Facepalm"};
    /**
     * A frame is: time in seconds; head x, y; body lean, twist; right arm x, y, z; left arm x, y, z; right leg x, left leg x (degrees);
     * and how far the whole body sinks, in sixteenths of a block. The right arm goes outward with +z, the left with -z.
     */
    private static final float[][][] FRAMES = {
        { // wave
            {0, 0, 0, 0, 0, 0, 0, 152, 0, 0, -4, 0, 0, 0}, {0.3f, 0, 0, 0, 0, 0, 0, 122, 0, 0, -4, 0, 0, 0}, {0.6f, 0, 0, 0, 0, 0, 0, 152, 0, 0, -4, 0, 0, 0}},
        { // dance
            {0, 8, -12, 0, -22, -150, 0, 20, -20, 0, -20, -25, 10, 0}, {0.25f, -4, 0, 0, 0, -80, 0, 30, -80, 0, -30, 0, 0, 1},
            {0.5f, 8, 12, 0, 22, -20, 0, 20, -150, 0, -20, 10, -25, 0}, {0.75f, -4, 0, 0, 0, -80, 0, 30, -80, 0, -30, 0, 0, 1},
            {1, 8, -12, 0, -22, -150, 0, 20, -20, 0, -20, -25, 10, 0}},
        { // clap
            {0, 6, 0, 0, 0, -78, -8, 0, -78, 8, 0, 0, 0, 0}, {0.18f, 6, 0, 0, 0, -78, -34, 0, -78, 34, 0, 0, 0, 0}, {0.4f, 6, 0, 0, 0, -78, -8, 0, -78, 8, 0, 0, 0, 0}},
        { // point
            {0, 0, 0, 0, 0, -92, 0, 0, 0, 0, -30, 0, 0, 0}, {0.5f, 0, 24, 4, -6, -96, 38, 0, 0, 0, -30, 0, 0, 0}, {2.5f, 0, 24, 4, -6, -96, 38, 0, 0, 0, -30, 0, 0, 0}},
        { // bow
            {0, 0, 0, 0, 0, 0, 0, 4, 0, 0, -4, 0, 0, 0}, {0.6f, 36, 0, 44, 0, -30, -25, 2, 12, 0, -6, 0, 0, 0}, {1.6f, 36, 0, 44, 0, -30, -25, 2, 12, 0, -6, 0, 0, 0},
            {2.4f, 0, 0, 0, 0, 0, 0, 4, 0, 0, -4, 0, 0, 0}},
        { // sit
            {0, 0, -6, 0, 0, -32, -6, 4, -32, 6, -4, -90, -90, 10}, {2, 4, 6, 0, 0, -30, -6, 4, -30, 6, -4, -90, -90, 10}, {4, 0, -6, 0, 0, -32, -6, 4, -32, 6, -4, -90, -90, 10}},
        { // cheer
            {0, -18, 0, 0, 0, -10, 0, 158, -10, 0, -158, 0, 0, 0}, {0.22f, -24, 0, -4, 0, -20, 0, 134, -20, 0, -134, -12, 12, -2.5f}, {0.5f, -18, 0, 0, 0, -10, 0, 158, -10, 0, -158, 0, 0, 0}},
        { // facepalm
            {0, 22, -8, 6, 0, -132, -38, 0, 6, 0, -6, 0, 0, 0}, {0.5f, 28, 8, 8, 0, -136, -38, 0, 6, 0, -6, 0, 0, 0}, {1, 22, -8, 6, 0, -132, -38, 0, 6, 0, -6, 0, 0, 0}}};
    /** Seconds; 0 lasts until the player moves. The frames repeat inside that. */
    private static final float[] LASTS = {3, 8, 3, 2.5f, 2.4f, 0, 3, 3};
    private static final float BLEND = 0.25f;

    private static int playing = -1;
    private static long since;
    private static double x, y, z;
    private static boolean turned;
    /** The emote the picture in our menu shows. */
    static int shown;
    private static final float[] now = new float[14];

    static void play(int emote) {
        Minecraft mc = Minecraft.getInstance();
        if (!feature.on || mc.player == null || mc.player.isPassenger()) return;
        boolean again = playing >= 0;
        playing = emote;
        since = System.nanoTime();
        x = mc.player.getX();
        y = mc.player.getY();
        z = mc.player.getZ();
        if (!again && mc.options.getCameraType() == CameraType.FIRST_PERSON && Rules.view(Features.entry)) {
            mc.options.setCameraType(CameraType.THIRD_PERSON_FRONT);
            turned = true;
        }
    }

    static void stop() {
        if (playing < 0) return;
        playing = -1;
        var options = Minecraft.getInstance().options;
        // a view the player chose meanwhile stays
        if (turned && options.getCameraType() == CameraType.THIRD_PERSON_FRONT) options.setCameraType(CameraType.FIRST_PERSON);
        turned = false;
    }

    static void tick(Minecraft mc) {
        while (Overgrove.EMOTE_KEY.consumeClick()) {
            if (feature.on && mc.gui.screen() == null && mc.player != null) mc.gui.setScreen(new EmoteWheel());
        }
        if (playing < 0) return;
        var p = mc.player;
        var o = mc.options;
        float t = (System.nanoTime() - since) / 1e9f;
        if (!feature.on || p == null || !p.isAlive() || p.isPassenger() || p.hurtTime > 0 || LASTS[playing] > 0 && t > LASTS[playing]
            || o.keyUp.isDown() || o.keyDown.isDown() || o.keyLeft.isDown() || o.keyRight.isDown() || o.keyJump.isDown() || o.keyShift.isDown() && !Features.get("toggle-sneak").on
            || o.keyAttack.isDown() || o.keyUse.isDown() || p.distanceToSqr(x, y, z) > 0.04) stop();
    }

    /** After Minecraft has posed a player's model, its armor or its cape. */
    public static void pose(HumanoidModel<?> m, AvatarRenderState state) {
        boolean preview = state.id == Cosmetics.PREVIEW;
        if (preview ? !Cosmetics.previewing.equals(feature.id) : playing < 0) return;
        try {
            var mc = Minecraft.getInstance();
            if (!preview && (mc.player == null || state.id != mc.player.getId())) return;
            int emote = preview ? shown : playing;
            float t = (System.nanoTime() - (preview ? 0 : since)) / 1e9f, weight = 1;
            if (!preview) {
                weight = Math.clamp(t / BLEND, 0, 1);
                if (LASTS[emote] > 0) weight = Math.min(weight, Math.clamp((LASTS[emote] - t) / BLEND, 0, 1));
            }
            at(FRAMES[emote], preview ? t % 3600 : t);
            apply(m, weight);
        } catch (Exception | LinkageError e) {
            Features.fail(feature, e);
        }
    }

    private static void at(float[][] frames, float t) {
        float length = frames[frames.length - 1][0];
        t %= length;
        int i = 1;
        while (frames[i][0] < t) i++;
        float[] a = frames[i - 1], b = frames[i];
        float k = (t - a[0]) / (b[0] - a[0]);
        k = k * k * (3 - 2 * k);
        for (int c = 0; c < now.length; c++) now[c] = a[c] + (b[c] - a[c]) * k;
    }

    private static void turn(ModelPart p, float w, float x, float y, float z) {
        float r = (float) (Math.PI / 180);
        p.xRot += (x * r - p.xRot) * w;
        p.yRot += (y * r - p.yRot) * w;
        p.zRot += (z * r - p.zRot) * w;
    }

    private static void apply(HumanoidModel<?> m, float w) {
        turn(m.head, w, now[1], now[2], 0);
        turn(m.body, w, now[3], now[4], 0);
        turn(m.rightArm, w, now[5], now[6], now[7]);
        turn(m.leftArm, w, now[8], now[9], now[10]);
        turn(m.rightLeg, w, now[11], 4, 2);
        turn(m.leftLeg, w, now[12], -4, -2);
        // the body bends at the hips, so its top and what hangs on it move along
        float lean = (float) Math.toRadians(now[3]) * w, twist = (float) Math.toRadians(now[4]) * w;
        float down = now[13] * w, dy = 12 * (1 - (float) Math.cos(lean)), dz = -12 * (float) Math.sin(lean);
        for (ModelPart p : new ModelPart[] {m.head, m.body}) {
            p.y += dy + down;
            p.z += dz;
        }
        for (int side = -1; side <= 1; side += 2) {
            ModelPart arm = side < 0 ? m.rightArm : m.leftArm;
            arm.y += dy + down - 2 * (1 - (float) Math.cos(lean));
            arm.z += dz + 2 * (float) Math.sin(lean) - side * 5 * (float) Math.sin(twist);
            arm.x -= side * 5 * (1 - (float) Math.cos(twist));
        }
        // legs stay on the ground while the body jumps or bobs, and come down with it when it sits
        m.rightLeg.y += down;
        m.leftLeg.y += down;
    }
}
