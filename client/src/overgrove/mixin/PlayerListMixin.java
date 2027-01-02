package overgrove.mixin;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.client.multiplayer.PlayerInfo;
import org.spongepowered.asm.mixin.injection.Constant;
import org.spongepowered.asm.mixin.injection.ModifyConstant;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Extras;

@Mixin(PlayerTabOverlay.class)
abstract class PlayerListMixin {
    @Inject(method = "extractRenderState", at = @At("HEAD"), require = 0)
    private void overgrove$size(GuiGraphicsExtractor g, CallbackInfo ci) {
        var pose = g.pose();
        pose.pushMatrix();
        // around the middle of its top edge
        pose.translate(g.guiWidth() / 2f, 10);
        pose.scale(Extras.listScale);
        pose.translate(-g.guiWidth() / 2f, -10);
    }

    @Inject(method = "extractRenderState", at = @At("RETURN"), require = 0)
    private void overgrove$done(GuiGraphicsExtractor g, CallbackInfo ci) {
        g.pose().popMatrix();
    }

    @ModifyConstant(method = "getPlayerInfos", constant = @Constant(longValue = 80), require = 0)
    private long overgrove$most(long most) {
        return Extras.listRows * 4L;
    }

    @ModifyConstant(method = "extractContents", constant = @Constant(intValue = 20), require = 0)
    private int overgrove$rows(int rows) {
        return Extras.listRows;
    }

    // the room kept for the ping bars, widened for a number
    @ModifyConstant(method = "extractContents", constant = @Constant(intValue = 13), require = 0)
    private int overgrove$room(int room) {
        return Extras.listPing ? 30 : room;
    }

    @Inject(method = "extractPingIcon", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$ping(GuiGraphicsExtractor g, int width, int x, int y, PlayerInfo info, CallbackInfo ci) {
        if (!Extras.listPing) return;
        int ms = info.getLatency();
        var font = net.minecraft.client.Minecraft.getInstance().font;
        String s = Extras.number(ms);
        g.text(font, s, x + width - 1 - font.width(s), y, ms < 0 ? 0xFFAAAAAA : ms < 150 ? 0xFF7CE07C : ms < 300 ? 0xFFF5D76E : 0xFFFF8F8F);
        ci.cancel();
    }
}
