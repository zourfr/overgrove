package overgrove.mixin;

import net.minecraft.client.renderer.LightmapRenderStateExtractor;
import net.minecraft.client.renderer.state.LightmapRenderState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Extras;

@Mixin(LightmapRenderStateExtractor.class)
abstract class LightmapMixin {
    @Inject(method = "extract", at = @At("TAIL"), require = 0)
    private void overgrove$bright(LightmapRenderState state, float partial, CallbackInfo ci) {
        if (Extras.fullBright) state.ambientColor = LightmapRenderStateExtractor.WHITE;
    }
}
