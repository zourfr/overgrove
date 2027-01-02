package overgrove.mixin;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.PauseScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Menus;

@Mixin(PauseScreen.class)
abstract class PauseScreenMixin {
    @Inject(method = "init", at = @At("TAIL"), require = 0)
    private void overgrove$own(CallbackInfo ci) {
        Menus.init((PauseScreen) (Object) this);
    }

    @Inject(method = "extractRenderState", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$draw(GuiGraphicsExtractor g, CallbackInfo ci) {
        if (Menus.draw((PauseScreen) (Object) this, g)) ci.cancel();
    }

    @Inject(method = "extractBackground", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$behind(GuiGraphicsExtractor g, CallbackInfo ci) {
        if (Menus.owns((PauseScreen) (Object) this)) ci.cancel();
    }
}
