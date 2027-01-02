package overgrove.mixin;

import net.minecraft.client.renderer.GameRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Background;

@Mixin(GameRenderer.class)
abstract class BlurMixin {
    @Inject(method = "processBlurEffect", at = @At("HEAD"), require = 0)
    private void overgrove$keep(CallbackInfo ci) {
        Background.beforeBlur();
    }

    @Inject(method = "processBlurEffect", at = @At("TAIL"), require = 0)
    private void overgrove$restore(CallbackInfo ci) {
        Background.afterBlur();
    }
}
