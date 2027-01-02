package overgrove.mixin;

import java.util.function.BooleanSupplier;
import net.minecraft.client.ToggleKeyMapping;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Redirect;
import overgrove.Extras;

@Mixin(ToggleKeyMapping.class)
abstract class ToggleKeyMixin {
    @Redirect(method = {"setDown", "release", "shouldRestoreStateOnScreenClosed", "shouldSetOnIngameFocus"},
        at = @At(value = "INVOKE", target = "Ljava/util/function/BooleanSupplier;getAsBoolean()Z"), require = 0)
    private boolean overgrove$toggle(BooleanSupplier needsToggle) {
        return needsToggle.getAsBoolean() || Extras.toggles(this);
    }
}
