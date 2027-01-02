package overgrove.mixin;

import net.minecraft.client.resources.sounds.SoundInstance;
import net.minecraft.client.sounds.SoundEngine;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import overgrove.Tools;

@Mixin(SoundEngine.class)
abstract class SoundMixin {
    @Inject(method = "play", at = @At("HEAD"), require = 0)
    private void overgrove$heard(SoundInstance sound, CallbackInfoReturnable<?> cir) {
        if (Tools.soundMixer) Tools.played(sound.getIdentifier());
    }

    @Inject(method = "calculateVolume(Lnet/minecraft/client/resources/sounds/SoundInstance;)F", at = @At("RETURN"), cancellable = true, require = 0)
    private void overgrove$volume(SoundInstance sound, CallbackInfoReturnable<Float> cir) {
        if (Tools.soundMixer) cir.setReturnValue(Tools.volume(sound.getIdentifier(), cir.getReturnValueF()));
    }
}
