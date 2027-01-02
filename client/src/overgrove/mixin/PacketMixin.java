package overgrove.mixin;

import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.protocol.game.ClientboundDamageEventPacket;
import net.minecraft.network.protocol.game.ClientboundEntityEventPacket;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Tools;

@Mixin(ClientPacketListener.class)
abstract class PacketMixin {
    // at the end: by then the packet is being handled on the game's own thread
    @Inject(method = "handleDamageEvent", at = @At("TAIL"), require = 0)
    private void overgrove$hurt(ClientboundDamageEventPacket packet, CallbackInfo ci) {
        Tools.damaged(packet.entityId(), packet.sourceCauseId());
    }

    @Inject(method = "handleEntityEvent", at = @At("TAIL"), require = 0)
    private void overgrove$event(ClientboundEntityEventPacket packet, CallbackInfo ci) {
        var level = Minecraft.getInstance().level;
        if (Tools.session && packet.getEventId() == 3 && level != null) Tools.died(packet.getEntity(level));
    }
}
