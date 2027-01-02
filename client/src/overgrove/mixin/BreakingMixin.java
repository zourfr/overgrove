package overgrove.mixin;

import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.world.level.block.state.BlockState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Extras;

@Mixin(ClientLevel.class)
abstract class BreakingMixin {
    @Inject(method = "addDestroyBlockEffect", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$broken(BlockPos pos, BlockState state, CallbackInfo ci) {
        if (Extras.noBreaking) ci.cancel();
    }

    @Inject(method = "addBreakingBlockEffects", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$breaking(BlockPos pos, Direction side, boolean sound, CallbackInfo ci) {
        if (Extras.noBreaking) ci.cancel();
    }
}
