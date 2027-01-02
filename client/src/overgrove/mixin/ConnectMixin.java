package overgrove.mixin;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.ConnectScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.multiplayer.TransferState;
import net.minecraft.client.multiplayer.resolver.ServerAddress;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Tools;

@Mixin(ConnectScreen.class)
abstract class ConnectMixin {
    @Inject(method = "startConnecting", at = @At("HEAD"), require = 0)
    private static void overgrove$to(Screen parent, Minecraft mc, ServerAddress address, ServerData server, boolean quick, TransferState transfer, CallbackInfo ci) {
        Tools.connecting(server);
    }
}
