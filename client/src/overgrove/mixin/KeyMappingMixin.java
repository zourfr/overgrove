package overgrove.mixin;

import com.mojang.blaze3d.platform.InputConstants;
import net.minecraft.client.KeyMapping;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Overgrove;

@Mixin(KeyMapping.class)
abstract class KeyMappingMixin {
    // every press in the game, also those faster than a tick; only counted, never made
    @Inject(method = "click", at = @At("HEAD"), require = 0)
    private static void overgrove$count(InputConstants.Key key, CallbackInfo ci) {
        Overgrove.clicked(key);
    }
}
