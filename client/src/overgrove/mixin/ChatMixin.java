package overgrove.mixin;

import java.util.List;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.multiplayer.chat.GuiMessage;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.ModifyConstant;
import org.spongepowered.asm.mixin.injection.ModifyVariable;
import org.spongepowered.asm.mixin.injection.Constant;
import org.spongepowered.asm.mixin.injection.Redirect;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import net.minecraft.client.OptionInstance;
import overgrove.Chat;

@Mixin(ChatComponent.class)
abstract class ChatMixin {
    @Shadow @Final private List<GuiMessage> allMessages;
    @Shadow @Final private List<GuiMessage.Line> trimmedMessages;

    @Inject(method = "logChatMessage", at = @At("HEAD"), require = 0)
    private void overgrove$stack(GuiMessage message, CallbackInfo ci) {
        if (Chat.options) Chat.arrived(message, allMessages, trimmedMessages);
    }

    @Inject(method = "addMessageToDisplayQueue", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$tab(GuiMessage message, CallbackInfo ci) {
        if (Chat.faces && Chat.hidden(message)) ci.cancel();
    }

    @ModifyVariable(method = "addMessageToDisplayQueue", at = @At("HEAD"), argsOnly = true, require = 0)
    private GuiMessage overgrove$dress(GuiMessage message) {
        return Chat.decorate(message);
    }

    @Inject(method = "addMessageToDisplayQueue", at = @At("TAIL"), require = 0)
    private void overgrove$lines(GuiMessage message, CallbackInfo ci) {
        Chat.queued(trimmedMessages);
    }

    @ModifyConstant(method = {"addMessageToDisplayQueue", "addMessageToQueue"}, constant = @Constant(intValue = 100), require = 0)
    private int overgrove$history(int most) {
        return Chat.history;
    }

    @Inject(method = "getScale", at = @At("RETURN"), cancellable = true, require = 0)
    private void overgrove$size(CallbackInfoReturnable<Double> cir) {
        if (Chat.options) cir.setReturnValue(cir.getReturnValueD() * Chat.scale);
    }

    // the second value read there is the strength of the background
    @Redirect(method = "extractRenderState(Lnet/minecraft/client/gui/components/ChatComponent$ChatGraphicsAccess;IILnet/minecraft/client/gui/components/ChatComponent$DisplayMode;)V",
        at = @At(value = "INVOKE", target = "Lnet/minecraft/client/OptionInstance;get()Ljava/lang/Object;", ordinal = 1), require = 0)
    private Object overgrove$back(OptionInstance<?> option) {
        return Chat.options ? (Object) Chat.background : option.get();
    }
}
