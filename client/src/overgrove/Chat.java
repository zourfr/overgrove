package overgrove;

import java.time.LocalTime;
import java.time.format.DateTimeFormatter;
import java.util.*;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.gui.components.PlayerFaceExtractor;
import net.minecraft.client.gui.screens.ChatScreen;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.client.multiplayer.chat.GuiMessage;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MutableComponent;
import net.minecraft.util.FormattedCharSequence;
import net.minecraft.world.entity.player.PlayerSkin;

/** What we do to the chat. Only how it is shown changes; the messages themselves are kept as they came. */
public final class Chat {
    private static final Features.F chat = Features.get("chat"), heads = Features.get("chat-heads");
    public static boolean options, faces;
    public static double scale = 1;
    public static double background;
    public static int history = 100;
    private static boolean timestamps, stack;
    private static String applied = "";

    private static final class Meta {
        int count = 1;
        String sender;
        PlayerSkin skin;
        boolean looked;
    }

    private static final Map<GuiMessage, Meta> known = new WeakHashMap<>();
    private static final Map<FormattedCharSequence, PlayerSkin> shown = new WeakHashMap<>();
    private static GuiMessage lastShown;
    private static final DateTimeFormatter CLOCK = DateTimeFormatter.ofPattern("HH:mm");
    static final String[] TABS = {"All", "Friends", "Mentions"};
    private static int tab;
    private static final int[] tabX = new int[4];
    private static int tabY = -100;

    static void refresh() {
        options = chat.on;
        faces = heads.on;
        scale = options ? Features.number(chat, "scale", 1, 0.5f, 2) : 1;
        background = options ? Features.number(chat, "bg", 0.5f, 0, 1) : -1;
        history = options ? Math.round(Features.number(chat, "history", 500, 100, 2000)) : 100;
        timestamps = options && Features.flag(chat, "time", true);
        stack = options && Features.flag(chat, "stack", true);
        if (!faces) tab = 0;
        String now = scale + " " + timestamps + " " + stack + " " + faces + " " + history;
        Minecraft mc = Minecraft.getInstance();
        if (!now.equals(applied) && mc != null && mc.gui != null && mc.gui.hud != null) {
            // nothing to redraw while both have never been on
            if (!applied.isEmpty() || options || faces) mc.gui.hud.getChat().rescaleChat();
            applied = now;
        }
    }

    private static Meta meta(GuiMessage m) {
        Meta meta = known.computeIfAbsent(m, k -> new Meta());
        if (faces && !meta.looked) {
            meta.looked = true;
            var connection = Minecraft.getInstance().getConnection();
            if (connection != null) {
                String s = m.content().getString();
                // the sender stands before the message: "<Name> hi", "[Rank] Name: hi"
                int end = s.indexOf('>'), colon = s.indexOf(':');
                if (end < 0 || colon >= 0 && colon < end) end = colon;
                if (end > 0 && end < 64) {
                    String head = s.substring(0, end);
                    for (PlayerInfo p : connection.getListedOnlinePlayers()) {
                        String name = p.getProfile().name();
                        if (!name.isEmpty() && word(head, name)) {
                            meta.sender = name;
                            meta.skin = p.getSkin();
                            break;
                        }
                    }
                }
            }
        }
        return meta;
    }

    private static boolean word(String s, String name) {
        for (int at = s.indexOf(name); at >= 0; at = s.indexOf(name, at + 1)) {
            int after = at + name.length();
            if ((at == 0 || !part(s.charAt(at - 1))) && (after >= s.length() || !part(s.charAt(after)))) return true;
        }
        return false;
    }

    private static boolean part(char c) {
        return c == '_' || c < 128 && Character.isLetterOrDigit(c);
    }

    /** A message that says what the newest one said takes its place, with a count. */
    public static void arrived(GuiMessage m, List<GuiMessage> all, List<GuiMessage.Line> lines) {
        if (!stack || all.isEmpty() || !all.getFirst().content().equals(m.content())) return;
        GuiMessage old = all.removeFirst();
        meta(m).count = meta(old).count + 1;
        if (!lines.isEmpty() && lastShown != null && lines.getFirst().parent() == lastShown) {
            lines.removeFirst();
            while (!lines.isEmpty() && !lines.getFirst().endOfEntry()) lines.removeFirst();
        }
    }

    public static boolean hidden(GuiMessage m) {
        if (tab == 0 || !faces) return false;
        Meta meta = meta(m);
        String own = Minecraft.getInstance().getUser().getName();
        if (tab == 2) return own.equals(meta.sender) || !word(m.content().getString(), own);
        if (meta.sender != null) for (String f : Overgrove.friends()) if (f.equals(meta.sender) || f.startsWith(meta.sender + " - ")) return false;
        return true;
    }

    /** The message as it is shown: room for a face, the time, the words, and how often it came. */
    public static GuiMessage decorate(GuiMessage m) {
        if (!options && !faces) return lastShown = m;
        Meta meta = meta(m);
        boolean face = faces && meta.skin != null;
        if (!face && !timestamps && meta.count == 1) return lastShown = m;
        MutableComponent text = Component.literal(face ? "    " : "");
        if (timestamps) {
            long ago = Math.max(0, Minecraft.getInstance().gui.hud.getGuiTicks() - m.addedTime()) * 50L;
            text.append(Component.literal("\u00a78" + CLOCK.format(LocalTime.now().minusNanos(ago * 1_000_000)) + " "));
        }
        text.append(m.content());
        if (meta.count > 1) text.append(Component.literal(" \u00a77x" + meta.count));
        lastShown = new GuiMessage(m.addedTime(), text, m.signature(), m.source(), m.tag());
        if (face) known.put(lastShown, meta);
        return lastShown;
    }

    /** Remembers which drawn line gets a face: the first of its message, which stands highest. */
    public static void queued(List<GuiMessage.Line> lines) {
        if (!faces || lines.isEmpty()) return;
        GuiMessage parent = lines.getFirst().parent();
        Meta meta = known.get(parent);
        if (meta == null || meta.skin == null) return;
        int i = 0;
        while (i + 1 < lines.size() && lines.get(i + 1).parent() == parent) i++;
        shown.put(lines.get(i).content(), meta.skin);
    }

    public static void face(GuiGraphicsExtractor g, int y, float opacity, FormattedCharSequence line) {
        if (!faces) return;
        PlayerSkin skin = shown.get(line);
        if (skin != null) PlayerFaceExtractor.extractRenderState(g, skin, 0, y, 8, (int) (Math.clamp(opacity, 0, 1) * 255) << 24 | 0xFFFFFF);
    }

    // ---- tabs ----

    public static void tabs(GuiGraphicsExtractor g) {
        Minecraft mc = Minecraft.getInstance();
        if (!faces || !(mc.gui.screen() instanceof ChatScreen)) {
            tabY = -100;
            return;
        }
        var font = mc.font;
        tabY = g.guiHeight() - 30;
        int x = g.guiWidth() - 4;
        for (String name : TABS) x -= font.width(name) + 14;
        for (int i = 0; i < TABS.length; i++) {
            int w = font.width(TABS[i]) + 12;
            tabX[i] = x;
            g.fill(x, tabY, x + w, tabY + 13, i == tab ? Ui.alpha(Ui.theme.accent(), 0.9f) : 0xA0000000);
            g.text(font, TABS[i], x + 6, tabY + 3, i == tab ? Ui.theme.onAccent() : 0xFFFFFFFF, false);
            x += w + 2;
        }
        tabX[3] = x;
    }

    static boolean click(double mx, double my) {
        Minecraft mc = Minecraft.getInstance();
        if (!faces || !(mc.gui.screen() instanceof ChatScreen) || my < tabY || my >= tabY + 13 || mx < tabX[0] || mx >= tabX[3]) return false;
        for (int i = 2; i >= 0; i--) {
            if (mx >= tabX[i]) {
                show(i);
                break;
            }
        }
        return true;
    }

    static void show(int which) {
        tab = which;
        ChatComponent c = Minecraft.getInstance().gui.hud.getChat();
        c.resetChatScroll();
        c.rescaleChat();
    }
}
