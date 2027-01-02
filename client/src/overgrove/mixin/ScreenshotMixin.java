package overgrove.mixin;

import com.mojang.blaze3d.platform.NativeImage;
import java.io.File;
import java.util.function.Consumer;
import net.minecraft.client.Screenshot;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import overgrove.Brand;
import overgrove.Shot;

@Mixin(Screenshot.class)
abstract class ScreenshotMixin {
    // the step that writes the file, on the game's own saving thread
    @Inject(method = "lambda$grab$3", at = @At("HEAD"), require = 0)
    private static void overgrove$mark(NativeImage shot, File file, Consumer<Component> done, CallbackInfo ci) {
        Brand.stamp(shot, file.getName());
    }

    @Inject(method = "lambda$grab$3", at = @At("TAIL"), require = 0)
    private static void overgrove$card(NativeImage shot, File file, Consumer<Component> done, CallbackInfo ci) {
        Shot.taken(file);
    }
}
