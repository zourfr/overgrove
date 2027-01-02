package overgrove.mixin;

import net.minecraft.client.gui.screens.DisconnectedScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Tools;

@Mixin(DisconnectedScreen.class)
abstract class DisconnectedMixin {
    @Inject(method = "init", at = @At("TAIL"), require = 0)
    private void overgrove$again(CallbackInfo ci) {
        Tools.disconnected((DisconnectedScreen) (Object) this);
    }
}
