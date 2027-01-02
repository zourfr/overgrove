package overgrove.mixin;

import net.minecraft.util.StringDecomposer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyVariable;
import overgrove.Extras;

// every text that is measured or drawn passes here; nothing that is sent does
@Mixin(StringDecomposer.class)
abstract class TextMixin {
    @ModifyVariable(method = "iterateFormatted(Ljava/lang/String;ILnet/minecraft/network/chat/Style;Lnet/minecraft/network/chat/Style;Lnet/minecraft/util/FormattedCharSink;)Z",
        at = @At("HEAD"), argsOnly = true, ordinal = 0, require = 0)
    private static String overgrove$nick(String text) {
        return Extras.nick(text);
    }
}
