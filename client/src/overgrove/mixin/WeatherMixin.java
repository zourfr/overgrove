package overgrove.mixin;

import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import overgrove.Extras;

@Mixin(Level.class)
abstract class WeatherMixin {
    // a server's world in the same process is left alone
    @Inject(method = "getRainLevel", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$rain(float partial, CallbackInfoReturnable<Float> cir) {
        if (Extras.sky >= 0 && ((Level) (Object) this).isClientSide()) cir.setReturnValue(Extras.sky > 0 ? 1f : 0f);
    }

    @Inject(method = "getThunderLevel", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$thunder(float partial, CallbackInfoReturnable<Float> cir) {
        if (Extras.sky >= 0 && ((Level) (Object) this).isClientSide()) cir.setReturnValue(Extras.sky > 1 ? 1f : 0f);
    }
}
