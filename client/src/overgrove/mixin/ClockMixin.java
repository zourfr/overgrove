package overgrove.mixin;

import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import overgrove.Extras;

// the client's clocks only: what is sent or saved does not come from them
@Mixin(targets = "net.minecraft.client.ClientClockManager$ClientClockInstance")
abstract class ClockMixin {
    @Inject(method = "totalTicks", at = @At("RETURN"), cancellable = true, require = 0)
    private void overgrove$time(CallbackInfoReturnable<Long> cir) {
        if (Extras.dayTime >= 0) cir.setReturnValue(cir.getReturnValueJ() - Math.floorMod(cir.getReturnValueJ(), 24000L) + Extras.dayTime);
    }
}
