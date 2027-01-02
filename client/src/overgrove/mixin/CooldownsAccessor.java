package overgrove.mixin;

import java.util.Map;
import net.minecraft.resources.Identifier;
import net.minecraft.world.item.ItemCooldowns;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

@Mixin(ItemCooldowns.class)
public interface CooldownsAccessor {
    @Accessor("cooldowns") Map<Identifier, Object> overgrove$running();
    @Accessor("tickCount") int overgrove$tick();
}
