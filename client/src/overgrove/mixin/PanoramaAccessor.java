package overgrove.mixin;

import net.minecraft.client.renderer.Panorama;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

@Mixin(Panorama.class)
public interface PanoramaAccessor {
    @Accessor("spin")
    void overgrove$spin(float degrees);
}
