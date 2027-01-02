package overgrove;

import java.lang.foreign.*;
import java.lang.invoke.MethodHandle;
import java.util.function.IntConsumer;
import net.minecraft.client.Minecraft;
import net.minecraft.network.chat.Component;
import net.minecraft.sounds.SoundSource;

/** What Minecraft is playing, and the Windows media keys for other players. Named apart from Minecraft's own Music. */
final class MusicPiece extends Hud.Lines {
    // the Windows codes for the three keys
    static final int PLAY = 0xB3, NEXT = 0xB0, PREVIOUS = 0xB1;

    private static String key, name;

    /** The song Minecraft is playing and the player can hear, else null: other players' songs are not known. */
    static String now() {
        Minecraft mc = Minecraft.getInstance();
        String k = mc.getMusicManager().getCurrentMusicTranslationKey();
        if (k == null || mc.options.getFinalSoundSourceVolume(SoundSource.MUSIC) <= 0) return null;
        if (!k.equals(key)) {
            key = k;
            name = Component.translatable(k.replace("/", ".")).getString();
        }
        return name;
    }

    static void nextSong() {
        Minecraft mc = Minecraft.getInstance();
        var music = mc.getSituationalMusic();
        mc.getMusicManager().stopPlaying();
        if (music != null) mc.getMusicManager().startPlaying(music);
    }

    private static final MethodHandle KEYBD = find();
    /** Replaced in tests, so that no key reaches the real PC. */
    static IntConsumer press = MusicPiece::send;

    private static MethodHandle find() {
        try {
            if (!System.getProperty("os.name").startsWith("Windows")) return null;
            var at = SymbolLookup.libraryLookup("user32", Arena.global()).find("keybd_event").orElseThrow();
            return Linker.nativeLinker().downcallHandle(at, FunctionDescriptor.ofVoid(ValueLayout.JAVA_BYTE, ValueLayout.JAVA_BYTE, ValueLayout.JAVA_INT, ValueLayout.JAVA_LONG));
        } catch (Throwable e) {
            System.err.println("[overgrove] media keys: " + e);
            return null;
        }
    }

    static boolean keys() {
        return KEYBD != null;
    }

    private static void send(int code) {
        try {
            // down, then up; both marked as a key of the extended block
            KEYBD.invokeExact((byte) code, (byte) 0, 1, 0L);
            KEYBD.invokeExact((byte) code, (byte) 0, 3, 0L);
        } catch (Throwable e) {
            System.err.println("[overgrove] media keys: " + e);
        }
    }

    @Override
    void lines(Minecraft mc, Features.F f, boolean sample) {
        String s = now();
        if (s != null) add(s, 0);
        else if (sample) add(T.t("Song name"), 0);
    }
}
