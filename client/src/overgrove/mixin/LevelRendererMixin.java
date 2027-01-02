package overgrove.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.renderer.LevelRenderer;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.state.level.LevelRenderState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Extras;

@Mixin(LevelRenderer.class)
abstract class LevelRendererMixin {
    @Inject(method = "submitBlockOutline", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$outline(PoseStack pose, SubmitNodeCollector nodes, LevelRenderState state, CallbackInfo ci) {
        if (!Extras.blockOutline || state.blockOutlineRenderState == null) return;
        Extras.outline((LevelRenderer) (Object) this, state.blockOutlineRenderState);
        ci.cancel();
    }
}
