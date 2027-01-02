package overgrove.mixin;

import net.minecraft.client.multiplayer.ClientCommonPacketListenerImpl;
import net.minecraft.network.protocol.common.ClientboundDisconnectPacket;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Tools;

@Mixin(ClientCommonPacketListenerImpl.class)
abstract class KickMixin {
    @Inject(method = "handleDisconnect", at = @At("HEAD"), require = 0)
    private void overgrove$kicked(ClientboundDisconnectPacket packet, CallbackInfo ci) {
        Tools.refused(packet.reason());
    }
}
