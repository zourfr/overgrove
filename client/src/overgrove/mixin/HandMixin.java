package overgrove.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.renderer.FirstPersonHandsAndItemsRenderer;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.state.level.FirstPersonHandsAndItemsRenderState;
import net.minecraft.client.renderer.state.level.PlayerRenderState;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.ShieldItem;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Extras;

@Mixin(FirstPersonHandsAndItemsRenderer.class)
abstract class HandMixin {
    @Inject(method = "submitArmWithItem", at = @At("HEAD"), require = 0)
    private void overgrove$lower(PlayerRenderState player, FirstPersonHandsAndItemsRenderState hands, float a, float b, InteractionHand hand, float c, ItemStack item, float d,
        PoseStack pose, SubmitNodeCollector nodes, int light, CallbackInfo ci) {
        pose.pushPose();
        if (Extras.shieldDrop != 0 && item.getItem() instanceof ShieldItem) pose.translate(0, -Extras.shieldDrop, 0);
    }

    @Inject(method = "submitArmWithItem", at = @At("RETURN"), require = 0)
    private void overgrove$back(PlayerRenderState player, FirstPersonHandsAndItemsRenderState hands, float a, float b, InteractionHand hand, float c, ItemStack item, float d,
        PoseStack pose, SubmitNodeCollector nodes, int light, CallbackInfo ci) {
        pose.popPose();
    }
}
