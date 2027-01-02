package overgrove.mixin;

import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.ModifyVariable;

@Mixin(net.minecraft.client.Camera.class)
abstract class FreelookCameraMixin {
    @Inject(method = "alignWithEntity", at = @At("HEAD"), require = 0)
    private void overgrove$frame(float partial, CallbackInfo ci) {
        overgrove.Freelook.frame();
    }

    @ModifyVariable(method = "setRotation", at = @At("HEAD"), ordinal = 0, argsOnly = true, require = 0)
    private float overgrove$yaw(float yaw) {
        return overgrove.Freelook.yaw(yaw);
    }

    @ModifyVariable(method = "setRotation", at = @At("HEAD"), ordinal = 1, argsOnly = true, require = 0)
    private float overgrove$pitch(float pitch) {
        return overgrove.Freelook.pitch(pitch);
    }

    @Inject(method = "setRotation", at = @At("TAIL"), require = 0)
    private void overgrove$turned(float yaw, float pitch, CallbackInfo ci) {
        overgrove.Freelook.turned();
    }
}
