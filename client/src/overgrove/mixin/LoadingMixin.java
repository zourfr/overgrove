package overgrove.mixin;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.LoadingOverlay;
import net.minecraft.client.gui.screens.Screen;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import overgrove.Brand;

@Mixin(LoadingOverlay.class)
abstract class LoadingMixin {
    @Shadow @Final private Minecraft minecraft;
    @Shadow @Final private boolean fadeIn;
    @Shadow private float currentProgress;

    @Shadow private float fadeOutAnim() {
        throw new AssertionError();
    }

    @Shadow private float fadeInAnim() {
        throw new AssertionError();
    }

    /** How far the flight is, moved on once per picture; it waits while the game is still busy making its menu. */
    @Unique private float overgrove$flown;
    @Unique private long overgrove$last, overgrove$waiting;
    @Unique private int overgrove$calm;

    // the game takes the screen away when this reaches 2
    @Inject(method = "fadeOutAnim", at = @At("RETURN"), cancellable = true, require = 0)
    private void overgrove$own(CallbackInfoReturnable<Float> cir) {
        if (cir.getReturnValueF() >= 0 && Brand.ready()) cir.setReturnValue(overgrove$flown * 2);
    }

    @Unique private void overgrove$step() {
        long now = System.nanoTime();
        float ms = overgrove$last == 0 ? 1000 : (now - overgrove$last) / 1e6f;
        overgrove$last = now;
        if (overgrove$waiting == 0) overgrove$waiting = now;
        if (overgrove$calm < 4 && now - overgrove$waiting < 1_200_000_000L) overgrove$calm = ms < 40 ? overgrove$calm + 1 : 0;
        // one slow picture slows the flight instead of making it jump
        else overgrove$flown = Math.min(1, overgrove$flown + Math.min(ms, 34) / Brand.FLY);
    }

    @Inject(method = "extractRenderState", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$fly(GuiGraphicsExtractor g, CallbackInfo ci) {
        if (!Brand.ready()) return;
        if (fadeOutAnim() >= 0) overgrove$step();
        float out = fadeOutAnim(), in = fadeInAnim();
        float open = out >= 0 ? out / 2 : fadeIn ? 1 - Math.clamp(in * 2, 0, 1) : 0;
        overgrove.Menus.covering(open < 0.7f);
        Screen behind = minecraft.gui.screen();
        if ((open > 0 || out >= 0) && behind != null) g.extractWithoutMouse(() -> behind.extractRenderStateWithTooltipAndSubtitles(g));
        else minecraft.gui.hud.extractDeferredSubtitles();
        g.nextStratum();
        Brand.startup(g, out >= 0 ? 1 : currentProgress, open);
        ci.cancel();
    }
}
