package overgrove.mixin;

import net.minecraft.client.renderer.entity.EntityRenderer;
import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Overgrove;

@Mixin(EntityRenderer.class)
abstract class NameTagMixin {
    @Inject(method = "extractNameTags(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/client/renderer/entity/state/EntityRenderState;FDD)V", at = @At("TAIL"), require = 0)
    private void overgrove$hide(Entity entity, EntityRenderState state, float partial, double a, double b, CallbackInfo ci) {
        if (entity instanceof Player && Overgrove.hiddenName() != null) state.nameTag = null;
    }
}
