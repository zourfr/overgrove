package overgrove.mixin;

import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import overgrove.Overgrove;

@Mixin(PlayerTabOverlay.class)
abstract class TabMixin {
    @Inject(method = "getNameForDisplay", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$hide(PlayerInfo info, CallbackInfoReturnable<Component> cir) {
        Component hidden = Overgrove.hiddenName();
        if (hidden != null) cir.setReturnValue(hidden);
    }
}
