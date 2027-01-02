package overgrove.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.math.Axis;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.entity.ItemEntityRenderer;
import net.minecraft.client.renderer.entity.state.ItemEntityRenderState;
import net.minecraft.client.renderer.state.level.CameraRenderState;
import net.minecraft.world.phys.AABB;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Redirect;
import overgrove.Extras;

/** A dropped item does not bob or turn; a flat one lies on the ground. Only how it is drawn changes. */
@Mixin(ItemEntityRenderer.class)
abstract class DroppedItemMixin {
    private static final String SUBMIT = "submit(Lnet/minecraft/client/renderer/entity/state/ItemEntityRenderState;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;Lnet/minecraft/client/renderer/state/level/CameraRenderState;)V";

    @Redirect(method = SUBMIT, at = @At(value = "INVOKE", target = "Lcom/mojang/blaze3d/vertex/PoseStack;translate(FFF)V"), require = 0)
    private void overgrove$rest(PoseStack pose, float x, float y, float z, ItemEntityRenderState state, PoseStack same, SubmitNodeCollector nodes, CameraRenderState camera) {
        if (!Extras.itemPhysics) {
            pose.translate(x, y, z);
            return;
        }
        AABB box = state.item.getModelBoundingBox();
        boolean flat = box.getZsize() <= 0.0625;
        pose.translate(0, (float) (flat ? box.maxZ + 0.01 : -box.minY + 0.005), 0);
    }

    @Redirect(method = SUBMIT, at = @At(value = "INVOKE", target = "Lcom/mojang/blaze3d/vertex/PoseStack;rotate(Lcom/mojang/math/Axis;F)V"), require = 0)
    private void overgrove$lie(PoseStack pose, Axis axis, float angle, ItemEntityRenderState state, PoseStack same, SubmitNodeCollector nodes, CameraRenderState camera) {
        if (!Extras.itemPhysics) {
            pose.rotate(axis, angle);
            return;
        }
        // each item keeps a direction of its own
        pose.rotate(Axis.YP, state.bobOffset);
        if (state.item.getModelBoundingBox().getZsize() <= 0.0625) pose.rotate(Axis.XP, (float) (Math.PI / 2));
    }
}
