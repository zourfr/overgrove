package overgrove.mixin;

import java.util.List;
import java.util.Optional;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.tooltip.TooltipComponent;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.TooltipFlag;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import overgrove.Box;
import overgrove.Extras;

@Mixin(ItemStack.class)
abstract class ItemStackMixin {
    @Inject(method = "getTooltipLines", at = @At("RETURN"), require = 0)
    private void overgrove$more(Item.TooltipContext context, Player player, TooltipFlag flag, CallbackInfoReturnable<List<Component>> cir) {
        Extras.tooltip((ItemStack) (Object) this, flag, cir.getReturnValue());
    }

    @Inject(method = "getTooltipImage", at = @At("HEAD"), cancellable = true, require = 0)
    private void overgrove$inside(CallbackInfoReturnable<Optional<TooltipComponent>> cir) {
        if (!Extras.shulkerPreview) return;
        Box box = Box.of((ItemStack) (Object) this);
        if (box != null) cir.setReturnValue(Optional.of(box));
    }
}
