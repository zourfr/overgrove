package overgrove;

import com.mojang.blaze3d.resource.GraphicsResourceAllocator;
import java.util.*;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.*;
import net.minecraft.resources.Identifier;
import org.joml.Vector2f;

/** Motion blur: Minecraft's own box blur along the way the camera turns, wider the faster it turns. */
public final class Blur {
    private static final Features.F feature = Features.get("motion-blur");
    private static final int[] RADII = {2, 4, 8, 14};
    /** Made when first needed: sideways in 0-3, up and down in 4-7. */
    private static final PostChain[] chains = new PostChain[8];
    private static Projection projection;
    private static ProjectionMatrixBuffer buffer;
    private static float lastYaw, lastPitch;
    static int used;

    public static void world(GraphicsResourceAllocator pool) {
        if (!feature.on) return;
        Minecraft mc = Minecraft.getInstance();
        var camera = mc.gameRenderer.mainCamera();
        float yaw = camera.yRot(), pitch = camera.xRot();
        float dx = Math.abs(net.minecraft.util.Mth.wrapDegrees(yaw - lastYaw)), dy = Math.abs(pitch - lastPitch);
        lastYaw = yaw;
        lastPitch = pitch;
        if (mc.gui.screen() != null) return;
        float by = Math.max(dx, dy) * Features.number(feature, "power", 0.5f, 0, 1) * 6;
        // a still camera is a sharp picture; a jump (a teleport) is not a turn
        if (by < 1.5f || Math.max(dx, dy) > 90) return;
        int step = by < 3 ? 0 : by < 6 ? 1 : by < 11 ? 2 : 3, at = (dx >= dy ? 0 : 4) + step;
        try {
            if (chains[at] == null) chains[at] = make(mc, at < 4, RADII[step], at);
            chains[at].process(mc.gameRenderer.mainRenderTarget(), pool);
            used++;
        } catch (Exception | LinkageError e) {
            Features.fail(feature, e);
        }
    }

    private static PostChain make(Minecraft mc, boolean sideways, int radius, int n) throws Exception {
        if (projection == null) {
            projection = new Projection();
            buffer = new ProjectionMatrixBuffer("overgrove blur");
        }
        var swap = Identifier.withDefaultNamespace("swap");
        var screen = Identifier.withDefaultNamespace("core/screentriangle");
        var config = new PostChainConfig(
            Map.of(swap, new PostChainConfig.InternalTarget(Optional.empty(), Optional.empty(), false, 0)),
            List.of(
                new PostChainConfig.Pass(screen, Identifier.withDefaultNamespace("post/box_blur"),
                    List.of(new PostChainConfig.TargetInput("In", PostChain.MAIN_TARGET_ID, false, true)), swap,
                    Map.of("BlurConfig", List.of(new UniformValue.Vec2Uniform(new Vector2f(sideways ? 1 : 0, sideways ? 0 : 1)), new UniformValue.FloatUniform(radius)))),
                new PostChainConfig.Pass(screen, Identifier.withDefaultNamespace("post/blit"),
                    List.of(new PostChainConfig.TargetInput("In", swap, false, false)), PostChain.MAIN_TARGET_ID,
                    Map.of("BlitConfig", List.of(new UniformValue.Vec4Uniform(new org.joml.Vector4f(1, 1, 1, 1)))))));
        return PostChain.load(config, mc.getTextureManager(), Set.of(PostChain.MAIN_TARGET_ID), Identifier.fromNamespaceAndPath("overgrove", "blur" + n), projection, buffer);
    }
}
