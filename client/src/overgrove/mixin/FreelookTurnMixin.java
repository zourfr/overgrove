package overgrove.mixin;

import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Redirect;

@Mixin(net.minecraft.client.MouseHandler.class)
abstract class FreelookTurnMixin {
    @Redirect(method = "turnPlayer", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;turn(DD)V"), require = 0)
    private void overgrove$look(net.minecraft.client.player.LocalPlayer player, double dx, double dy) {
        if (overgrove.Freelook.active()) overgrove.Freelook.turn(dx, dy);
        else player.turn(dx, dy);
    }
}
