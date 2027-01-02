package overgrove.mixin;

import java.util.Arrays;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Options;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Mutable;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Overgrove;

@Mixin(Options.class)
abstract class OptionsMixin {
    @Shadow @Final @Mutable public KeyMapping[] keyMappings;

    // before load, so that saved bindings are applied to these keys too
    @Inject(method = "load", at = @At("HEAD"), require = 0)
    private void overgrove$keys(CallbackInfo ci) {
        if (Arrays.asList(keyMappings).contains(Overgrove.ZOOM_KEY)) return;
        KeyMapping[] more = Arrays.copyOf(keyMappings, keyMappings.length + Overgrove.KEYS.length);
        System.arraycopy(Overgrove.KEYS, 0, more, keyMappings.length, Overgrove.KEYS.length);
        keyMappings = more;
    }
}
