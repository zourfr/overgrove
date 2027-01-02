package overgrove.mixin;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(Screen.class)
abstract class PanoramaMixin {
    @Inject(method = "extractPanorama", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$before(GuiGraphicsExtractor g, CallbackInfo ci) {
        if (!overgrove.Panorama.before(g)) return;
        overgrove.Panorama.after((Screen) (Object) this, g);
        ci.cancel();
    }

    @Inject(method = "extractPanorama", at = @At("TAIL"), require = 0)
    private void overgrove$after(GuiGraphicsExtractor g, CallbackInfo ci) {
        overgrove.Panorama.after((Screen) (Object) this, g);
    }
}
