package overgrove.mixin;

import net.minecraft.client.renderer.culling.Frustum;
import net.minecraft.client.renderer.debug.DebugRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Extras;

@Mixin(DebugRenderer.class)
abstract class DebugMixin {
    @Inject(method = "emitGizmos", at = @At("HEAD"), require = 0)
    private void overgrove$debug(Frustum frustum, double x, double y, double z, float partial, CallbackInfo ci) {
        Extras.debug(frustum, x, y, z, partial);
    }
}
