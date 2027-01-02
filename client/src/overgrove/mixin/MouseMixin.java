package overgrove.mixin;

import com.mojang.blaze3d.platform.InputConstants;
import net.minecraft.client.Minecraft;
import net.minecraft.client.MouseHandler;
import net.minecraft.client.input.MouseButtonInfo;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Overgrove;

@Mixin(MouseHandler.class)
abstract class MouseMixin {
    @Shadow private double accumulatedDX;
    @Shadow private double accumulatedDY;

    @Inject(method = "onButton", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$card(long window, MouseButtonInfo button, int action, CallbackInfo ci) {
        Minecraft mc = Minecraft.getInstance();
        if (action != 1 || button.button() != InputConstants.MOUSE_BUTTON_LEFT || mc.gui.screen() == null) return;
        MouseHandler mouse = (MouseHandler) (Object) this;
        double x = mouse.getScaledXPos(mc.getWindow()), y = mouse.getScaledYPos(mc.getWindow());
        if (overgrove.Shot.click(x, y) || overgrove.Tools.click(x, y)) ci.cancel();
    }

    @Inject(method = "turnPlayer", at = @At("HEAD"), require = 0)
    private void overgrove$slow(double time, CallbackInfo ci) {
        accumulatedDX *= Overgrove.factor();
        accumulatedDY *= Overgrove.factor();
    }

    @Inject(method = "onScroll", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$strength(long window, double x, double y, CallbackInfo ci) {
        if (Overgrove.zooming()) {
            Overgrove.scroll(y);
            ci.cancel();
        }
    }
}
