package overgrove.mixin;

import net.minecraft.client.multiplayer.ClientHandshakePacketListenerImpl;
import net.minecraft.network.protocol.login.ClientboundLoginDisconnectPacket;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Tools;

@Mixin(ClientHandshakePacketListenerImpl.class)
abstract class LoginKickMixin {
    @Inject(method = "handleDisconnect", at = @At("HEAD"), require = 0)
    private void overgrove$refused(ClientboundLoginDisconnectPacket packet, CallbackInfo ci) {
        Tools.refused(packet.reason());
    }
}
