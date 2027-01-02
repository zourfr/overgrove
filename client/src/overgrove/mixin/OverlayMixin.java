package overgrove.mixin;

import com.mojang.renderpearl.api.textures.GpuTexture;
import com.mojang.renderpearl.api.textures.GpuTextureView;
import net.minecraft.client.renderer.texture.OverlayTexture;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.Redirect;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Extras;

@Mixin(OverlayTexture.class)
abstract class OverlayMixin {
    @Shadow @Final private GpuTextureView textureView;

    @Inject(method = "<init>", at = @At("TAIL"), require = 0)
    private void overgrove$tint(CallbackInfo ci) {
        Extras.tint(textureView);
    }

    // the game lets go of the picture once it is filled; kept open, it can be filled again (one 16 by 16 texture)
    @Redirect(method = "<init>", at = @At(value = "INVOKE", target = "Lcom/mojang/renderpearl/api/textures/GpuTexture;close()V"), require = 0)
    private void overgrove$keep(GpuTexture texture) {
    }
}
