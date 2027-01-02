package overgrove;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.model.geom.builders.CubeDeformation;
import net.minecraft.client.model.geom.builders.LayerDefinition;
import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.entity.RenderLayerParent;
import net.minecraft.client.renderer.entity.LivingEntityRenderer;
import net.minecraft.client.renderer.entity.layers.RenderLayer;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import net.minecraft.client.renderer.rendertype.RenderTypes;

/** The outer skin layer drawn twice more, each a little further out, so that it has sides. Near players only. */
public final class SkinLayer extends RenderLayer<AvatarRenderState, PlayerModel> {
    private static final Features.F feature = Features.get("skin-layers");
    private static final float NEAR = 12 * 12;
    static int drawn;
    /** Wide arms, then slim ones. */
    private PlayerModel[][] shells;

    public SkinLayer(RenderLayerParent<AvatarRenderState, PlayerModel> parent) {
        super(parent);
    }

    private static PlayerModel shell(float out, boolean slim) {
        ModelPart root = LayerDefinition.create(PlayerModel.createMesh(new CubeDeformation(out), slim), 64, 64).bakeRoot();
        PlayerModel m = new PlayerModel(root, slim);
        // only the parts that hang on these (hat, jacket, sleeves, trouser legs) are drawn
        for (ModelPart p : new ModelPart[] {m.head, m.body, m.leftArm, m.rightArm, m.leftLeg, m.rightLeg}) p.skipDraw = true;
        return m;
    }

    @Override
    public void submit(PoseStack pose, SubmitNodeCollector nodes, int light, AvatarRenderState state, float yRot, float xRot) {
        if (!feature.on || state.isInvisible || state.isSpectator || state.distanceToCameraSq > NEAR) return;
        try {
            if (shells == null) shells = new PlayerModel[][] {{shell(0.12f, false), shell(0.24f, false)}, {shell(0.12f, true), shell(0.24f, true)}};
            var type = RenderTypes.entityTranslucent(state.skin.body().texturePath());
            for (PlayerModel m : shells[state.skin.model().getSerializedName().equals("slim") ? 1 : 0]) {
                nodes.submitModel(m, state, pose, type, light, LivingEntityRenderer.getOverlayCoords(state, 0), state.outlineColor);
            }
            drawn++;
        } catch (Exception | LinkageError e) {
            Features.fail(feature, e);
        }
    }
}
