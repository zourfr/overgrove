package overgrove;

import java.lang.reflect.Method;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;

/**
 * Flashback and Simple Voice Chat from our menu, if the player has them. Only their public classes, by name, so that
 * neither is needed; anything that does not fit switches only that feature off.
 */
final class Mods {
    static final boolean FLASHBACK = FabricLoader.getInstance().isModLoaded("flashback");
    static final boolean VOICE = FabricLoader.getInstance().isModLoaded("voicechat");
    private static final Features.F replays = Features.get("replays"), voice = Features.get("voice-chat");

    private static Class<?> type(String name) throws ReflectiveOperationException {
        return Class.forName(name, true, Mods.class.getClassLoader());
    }

    private static void screen(String name, Screen back) throws ReflectiveOperationException {
        var c = type(name);
        Minecraft.getInstance().gui.setScreen((Screen) (back == null ? c.getConstructor().newInstance() : c.getConstructor(Screen.class).newInstance(back)));
    }

    // ---- Flashback ----

    private static final String FLASH = "com.moulberry.flashback.";

    static boolean recording() {
        try {
            return FLASHBACK && type(FLASH + "Flashback").getField("RECORDER").get(null) != null;
        } catch (Exception | LinkageError e) {
            Features.fail(replays, e);
            return false;
        }
    }

    static boolean watching() {
        try {
            return FLASHBACK && (boolean) type(FLASH + "Flashback").getMethod("isInReplay").invoke(null);
        } catch (Exception | LinkageError e) {
            Features.fail(replays, e);
            return false;
        }
    }

    static void record(boolean start) {
        try {
            type(FLASH + "Flashback").getMethod(start ? "startRecordingReplay" : "finishRecordingReplay").invoke(null);
        } catch (Exception | LinkageError e) {
            Features.fail(replays, e);
        }
    }

    static void openReplays(Screen back) {
        try {
            screen(FLASH + "screen.select_replay.SelectReplayScreen", back);
        } catch (Exception | LinkageError e) {
            Features.fail(replays, e);
        }
    }

    // ---- Simple Voice Chat ----

    private static final String SVC = "de.maxhenkel.voicechat.";
    private static Method states, canEnable, client, disconnected, disabled, muted, setMuted, setDisabled, mic, talking;

    private static Object states() throws ReflectiveOperationException {
        if (states == null) {
            var manager = type(SVC + "voice.client.ClientManager");
            var state = type(SVC + "voice.client.ClientPlayerStateManager");
            client = manager.getMethod("getClient");
            disconnected = state.getMethod("isDisconnected");
            disabled = state.getMethod("isDisabled");
            muted = state.getMethod("isMuted");
            setMuted = state.getMethod("setMuted", boolean.class);
            setDisabled = state.getMethod("setDisabled", boolean.class);
            mic = type(SVC + "voice.client.ClientVoicechat").getMethod("getMicThread");
            talking = type(SVC + "voice.client.MicThread").getMethod("isTalking");
            canEnable = state.getMethod("canEnable");
            states = manager.getMethod("getPlayerStateManager");
        }
        return states.invoke(null);
    }

    static boolean muted() {
        return voiceFlag(true);
    }

    static boolean off() {
        return voiceFlag(false);
    }

    private static boolean voiceFlag(boolean mute) {
        try {
            Object s = states();
            return (boolean) (mute ? muted : disabled).invoke(s);
        } catch (Exception | LinkageError e) {
            Features.fail(voice, e);
            return false;
        }
    }

    /** False while there is nothing to turn off or on: not connected, or no speaker. The mod then reports "off". */
    static boolean canTurnOff() {
        try {
            Object s = states();
            return (boolean) canEnable.invoke(s);
        } catch (Exception | LinkageError e) {
            Features.fail(voice, e);
            return false;
        }
    }

    static void mute(boolean on) {
        set(true, on);
    }

    static void turnOff(boolean on) {
        set(false, on);
    }

    private static void set(boolean mute, boolean on) {
        try {
            Object s = states();
            (mute ? setMuted : setDisabled).invoke(s, on);
        } catch (Exception | LinkageError e) {
            Features.fail(voice, e);
        }
    }

    static void voiceSettings(Screen back) {
        try {
            screen(SVC + "gui.VoiceChatSettingsScreen", back);
        } catch (Exception | LinkageError e) {
            Features.fail(voice, e);
        }
    }

    static void volumes() {
        try {
            screen(SVC + "gui.volume.AdjustVolumesScreen", null);
        } catch (Exception | LinkageError e) {
            Features.fail(voice, e);
        }
    }

    /** The small sign: nothing while you are only listening, or while voice chat is not connected. */
    static final class Sign extends Hud.Piece {
        private static final String TALKING = T.t("Talking"), MUTED = T.t("Muted"), OFF = T.t("Voice off");
        private String words;
        private int color;

        @Override
        boolean update(Minecraft mc, Features.F f, boolean sample) {
            words = null;
            if (VOICE && mc.player != null) {
                try {
                    Object s = states();
                    // not connected, or no speaker: no sign (the mod would call that "off")
                    if (!(boolean) disconnected.invoke(s) && (boolean) canEnable.invoke(s)) {
                        if ((boolean) disabled.invoke(s)) words = OFF;
                        else if ((boolean) muted.invoke(s)) words = MUTED;
                        else {
                            Object c = client.invoke(null), m = c == null ? null : mic.invoke(c);
                            if (m != null && (boolean) talking.invoke(m)) words = TALKING;
                        }
                    }
                } catch (Exception | LinkageError e) {
                    Features.fail(voice, e);
                }
            }
            if (words == null && sample) words = TALKING;
            if (words == null) return false;
            color = words == TALKING ? 0xFF6FE08A : words == MUTED ? 0xFFFF7A7A : 0xFFB8BCC6;
            w = Hud.textWidth(Fonts.hud(1), words) + 18;
            h = 14;
            return true;
        }

        @Override
        void draw(GuiGraphicsExtractor g, Minecraft mc, Features.F f) {
            Font font = Fonts.hud(Hud.scale(f));
            Hud.back(g, f, 0, 0, w, h);
            Ui.round(g, 5, 4, 6, 6, 3, Ui.faded(color));
            Hud.text(g, font, f, words, 14, 3, 0);
        }
    }
}
