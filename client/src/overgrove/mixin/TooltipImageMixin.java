package overgrove.mixin;

import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipComponent;
import net.minecraft.world.inventory.tooltip.TooltipComponent;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import overgrove.Box;

@Mixin(ClientTooltipComponent.class)
interface TooltipImageMixin {
    @Inject(method = "create(Lnet/minecraft/world/inventory/tooltip/TooltipComponent;)Lnet/minecraft/client/gui/screens/inventory/tooltip/ClientTooltipComponent;",
        at = @At("HEAD"), cancellable = true, require = 0)
    private static void overgrove$box(TooltipComponent data, CallbackInfoReturnable<ClientTooltipComponent> cir) {
        if (data instanceof Box box) cir.setReturnValue(box);
    }
}
