package overgrove.mixin;

import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;

/** The controls screen names a key by its saved name; ours is shown under a newer one. */
@Mixin(targets = "net.minecraft.client.gui.screens.options.controls.KeyBindsList$KeyEntry")
abstract class KeyLabelMixin {
    @ModifyArg(method = "<init>", require = 0, index = 0,
        at = @At(value = "INVOKE", target = "Lnet/minecraft/network/chat/Component;translatable(Ljava/lang/String;)Lnet/minecraft/network/chat/MutableComponent;"))
    private static String overgrove$label(String name) {
        return overgrove.Overgrove.keyLabel(name);
    }
}
