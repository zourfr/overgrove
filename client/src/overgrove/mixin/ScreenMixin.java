package overgrove.mixin;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Brand;

@Mixin(Screen.class)
abstract class ScreenMixin {
    @Inject(method = "extractRenderStateWithTooltipAndSubtitles", at = @At("TAIL"), require = 0)
    private void overgrove$mark(GuiGraphicsExtractor g, CallbackInfo ci) {
        Brand.menu(g, (Screen) (Object) this);
        overgrove.Shot.draw(g);
        overgrove.Chat.tabs(g);
        overgrove.Tools.cards(g);
    }
}
