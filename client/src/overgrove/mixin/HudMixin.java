package overgrove.mixin;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.Hud;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import net.minecraft.client.gui.GuiPipeline;
import net.minecraft.resources.Identifier;
import org.spongepowered.asm.mixin.injection.Redirect;
import overgrove.Extras;
import overgrove.Overgrove;

@Mixin(Hud.class)
abstract class HudMixin {
    @Shadow public abstract boolean isHidden();

    @Inject(method = "extractRenderState", at = @At("TAIL"), require = 0)
    private void overgrove$draw(GuiGraphicsExtractor g, CallbackInfo ci) {
        Overgrove.hud(g, isHidden());
    }

    @Inject(method = "extractEffects", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$effects(GuiGraphicsExtractor g, CallbackInfo ci) {
        if (Overgrove.hidesEffects()) ci.cancel();
    }

    // the crosshair only; the attack indicator under it stays
    @Redirect(method = "extractCrosshair", at = @At(value = "INVOKE", ordinal = 0,
        target = "Lnet/minecraft/client/gui/GuiGraphicsExtractor;blitSprite(Lnet/minecraft/client/gui/GuiPipeline;Lnet/minecraft/resources/Identifier;IIII)V"), require = 0)
    private void overgrove$crosshair(GuiGraphicsExtractor g, GuiPipeline pipeline, Identifier sprite, int x, int y, int w, int h) {
        if (Extras.crosshair) Extras.crosshair(g, x + w / 2, y + h / 2);
        else g.blitSprite(pipeline, sprite, x, y, w, h);
    }

    @Inject(method = "extractBossOverlay", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$boss(GuiGraphicsExtractor g, CallbackInfo ci) {
        if (Extras.bossBar) ci.cancel();
    }

    @Inject(method = "extractTitle", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$title(GuiGraphicsExtractor g, CallbackInfo ci) {
        if (Extras.titles) ci.cancel();
    }

    @Inject(method = "extractScoreboardSidebar", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$scores(GuiGraphicsExtractor g, CallbackInfo ci) {
        if (Extras.scoreboard) ci.cancel();
    }
}
