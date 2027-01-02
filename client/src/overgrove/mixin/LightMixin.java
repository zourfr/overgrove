package overgrove.mixin;

import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import net.minecraft.core.BlockPos;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin(net.minecraft.util.LightCoordsUtil.class)
abstract class LightMixin {
    @Inject(method = "getLightCoords(Lnet/minecraft/util/LightCoordsUtil$BrightnessGetter;Lnet/minecraft/world/level/BlockAndLightGetter;Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/core/BlockPos;)I",
        at = @At("RETURN"), cancellable = true, require = 0)
    private static void overgrove$lit(net.minecraft.util.LightCoordsUtil.BrightnessGetter getter, net.minecraft.world.level.BlockAndLightGetter level,
        net.minecraft.world.level.block.state.BlockState state, BlockPos pos, CallbackInfoReturnable<Integer> cir) {
        int now = overgrove.Lights.lit(cir.getReturnValueI(), pos);
        if (now != cir.getReturnValueI()) cir.setReturnValue(now);
    }
}
