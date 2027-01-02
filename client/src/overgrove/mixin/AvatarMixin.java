package overgrove.mixin;

import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import net.minecraft.client.renderer.entity.LivingEntityRenderer;
import net.minecraft.client.renderer.entity.layers.RenderLayer;
import net.minecraft.client.renderer.entity.player.AvatarRenderer;
import org.spongepowered.asm.mixin.Shadow;

@Mixin(LivingEntityRenderer.class)
abstract class AvatarMixin {
    @SuppressWarnings("rawtypes")
    @Shadow protected abstract boolean addLayer(RenderLayer layer);

    @SuppressWarnings("unchecked")
    @Inject(method = "<init>", at = @At("TAIL"), require = 0)
    private void overgrove$layer(CallbackInfo ci) {
        if ((Object) this instanceof AvatarRenderer<?> r) {
            addLayer(new overgrove.SkinLayer(r));
            addLayer(new overgrove.Cosmetics(r));
        }
    }
}
