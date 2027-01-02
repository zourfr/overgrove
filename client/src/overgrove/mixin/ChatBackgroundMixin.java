package overgrove.mixin;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.util.FormattedCharSequence;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import overgrove.Chat;

@Mixin(targets = "net.minecraft.client.gui.components.ChatComponent$DrawingBackgroundGraphicsAccess")
abstract class ChatBackgroundMixin {
    @Shadow @Final private GuiGraphicsExtractor graphics;

    @Inject(method = "handleMessage", at = @At("RETURN"), require = 0)
    private void overgrove$face(int y, float opacity, FormattedCharSequence line, CallbackInfoReturnable<Boolean> cir) {
        Chat.face(graphics, y, opacity, line);
    }
}
