package overgrove.mixin;

import net.minecraft.client.renderer.GameRenderer;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.Redirect;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(GameRenderer.class)
public class WorldDrawnMixin {
    @Inject(method = "renderLevel", at = @At("TAIL"), require = 0)
    private void overgrove$still(CallbackInfo ci) {
        overgrove.Still.worldDrawn();
    }

    // on top of Minecraft's own "damage tilt" setting, which stays as the player has it
    @Redirect(method = "bobHurt", at = @At(value = "FIELD", opcode = Opcodes.GETFIELD,
        target = "Lnet/minecraft/client/renderer/state/OptionsRenderState;damageTiltStrength:D"), require = 0)
    private double overgrove$shake(net.minecraft.client.renderer.state.OptionsRenderState options) {
        return options.damageTiltStrength * overgrove.Extras.hurtShake;
    }
}
