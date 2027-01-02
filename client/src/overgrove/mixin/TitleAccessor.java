package overgrove.mixin;

import net.minecraft.client.gui.Hud;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

@Mixin(Hud.class)
public interface TitleAccessor {
    @Accessor("title") Component overgrove$title();
    @Accessor("subtitle") Component overgrove$subtitle();
    @Accessor("titleTime") int overgrove$time();
    @Accessor("titleFadeInTime") int overgrove$in();
    @Accessor("titleStayTime") int overgrove$stay();
    @Accessor("titleFadeOutTime") int overgrove$out();
}
