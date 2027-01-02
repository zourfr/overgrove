package overgrove.mixin;

import net.minecraft.client.Camera;
import net.minecraft.client.DeltaTracker;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.renderer.fog.FogData;
import net.minecraft.client.renderer.fog.FogRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import overgrove.Extras;

@Mixin(FogRenderer.class)
abstract class FogMixin {
    @Inject(method = "setupFog", at = @At("RETURN"), require = 0)
    private void overgrove$fog(Camera camera, int distance, DeltaTracker delta, float darken, ClientLevel level, boolean foggy, CallbackInfoReturnable<FogData> cir) {
        if (Extras.fog != 1) Extras.fog(camera, cir.getReturnValue());
    }
}
