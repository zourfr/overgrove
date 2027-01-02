package overgrove;

import net.minecraft.client.Minecraft;

/** Looking around while the player keeps facing the same way. Off where the server rules say so (Rules). */
public final class Freelook {
    private static final Features.F feature = Features.get("freelook");
    private static float yaw, pitch;
    /** Only the camera's first turn of a frame gets the offset: the front view mirrors that result. */
    private static boolean first;

    public static boolean active() {
        if (!feature.on) return false;
        Minecraft mc = Minecraft.getInstance();
        return mc.player != null && mc.gui.screen() == null && Overgrove.FREELOOK_KEY.isDown();
    }

    public static void turn(double dx, double dy) {
        yaw += (float) dx * 0.15f;
        float own = Minecraft.getInstance().player.getXRot();
        pitch = Math.clamp(pitch + (float) dy * 0.15f, -90 - own, 90 - own);
    }

    public static void frame() {
        first = active();
        if (!first) yaw = pitch = 0;
    }

    public static float yaw(float y) {
        return first ? y + yaw : y;
    }

    public static float pitch(float x) {
        return first ? Math.clamp(x + pitch, -90, 90) : x;
    }

    public static void turned() {
        first = false;
    }
}
