package overgrove.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.renderer.ScreenEffectRenderer;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Extras;

@Mixin(ScreenEffectRenderer.class)
abstract class FireMixin {
    @Inject(method = "submitFire", at = @At("HEAD"), require = 0)
    private static void overgrove$lower(PoseStack pose, SubmitNodeCollector nodes, TextureAtlasSprite sprite, CallbackInfo ci) {
        pose.pushPose();
        pose.translate(0, -Extras.fireDrop, 0);
    }

    @Inject(method = "submitFire", at = @At("RETURN"), require = 0)
    private static void overgrove$back(PoseStack pose, SubmitNodeCollector nodes, TextureAtlasSprite sprite, CallbackInfo ci) {
        pose.popPose();
    }
}
