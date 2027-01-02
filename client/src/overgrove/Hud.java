package overgrove;

import com.mojang.blaze3d.platform.InputConstants;
import java.time.LocalTime;
import java.util.*;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.numbers.StyledFormat;
import net.minecraft.world.scores.DisplaySlot;
import net.minecraft.world.scores.PlayerScoreEntry;
import net.minecraft.world.scores.PlayerTeam;
import net.minecraft.server.packs.repository.Pack;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;

/** The pieces on the screen. Each works out its size, then draws itself at 0,0. */
final class Hud {
    abstract static class Piece {
        int w, h;

        /** False when there is nothing to show. With sample, there always is, so that it can be placed. */
        abstract boolean update(Minecraft mc, Features.F f, boolean sample);

        abstract void draw(GuiGraphicsExtractor g, Minecraft mc, Features.F f);
    }

    static void back(GuiGraphicsExtractor g, Features.F f, int x, int y, int w, int h) {
        if (f.back) Ui.round(g, x, y, w, h, 3, Ui.alpha(Ui.hud(), f.opacity));
    }

    static void text(GuiGraphicsExtractor g, Font font, Features.F f, String s, int x, int y, int color) {
        draw(g, font, s, x, y, Ui.faded(color != 0 ? color : f.color != 0 ? f.color : Ui.theme.text()), f.shadow);
    }

    private static final String[] DIGITS = {"0", "1", "2", "3", "4", "5", "6", "7", "8", "9"};
    /** A line cut into digits and the words between them, so that it is not cut again for every picture. */
    private static final Map<String, String[]> parts = new HashMap<>();

    private static String[] split(String s) {
        String[] known = parts.get(s);
        if (known != null) return known;
        List<String> list = new ArrayList<>();
        int from = 0;
        for (int i = 0; i < s.length(); i++) {
            int digit = s.charAt(i) - '0';
            if (digit < 0 || digit > 9) continue;
            if (i > from) list.add(s.substring(from, i));
            list.add(DIGITS[digit]);
            from = i + 1;
        }
        if (from < s.length()) list.add(s.substring(from));
        if (parts.size() > 256) parts.clear();
        known = list.toArray(String[]::new);
        parts.put(s, known);
        return known;
    }

    private static boolean digit(String part) {
        return part.length() == 1 && part.charAt(0) >= '0' && part.charAt(0) <= '9';
    }

    /** The room a line would take with every digit as wide as a zero, so that a changing number does not resize its box. */
    static int textWidth(Font font, String s) {
        if (font == Minecraft.getInstance().font) return font.width(s);
        int w = 0, cell = font.width("0");
        for (String part : split(s)) w += digit(part) ? cell : font.width(part);
        return Math.max(w, font.width(s));
    }

    static void draw(GuiGraphicsExtractor g, Font font, String s, int x, int y, int color, boolean shadow) {
        if (shadow) {
            // one real pixel, whatever the size: a wider one makes small letters look doubled
            var pose = g.pose();
            float pixel = 1 / Math.max(0.01f, pose.m00() * (float) Minecraft.getInstance().getWindow().getGuiScale());
            pose.pushMatrix();
            pose.translate(pixel, pixel);
            g.text(font, s, x, y, color & 0xFF000000, false);
            pose.popMatrix();
        }
        g.text(font, s, x, y, color, false);
    }

    /** A piece made of lines of text. */
    abstract static class Lines extends Piece {
        private final String[] lines = new String[12];
        private final int[] colors = new int[12];
        private final int[] widths = new int[12];
        private Font measured;
        private int n;

        abstract void lines(Minecraft mc, Features.F f, boolean sample);

        final void add(String s, int color) {
            if (n == lines.length || s == null) return;
            // text is measured only when it changes
            if (!s.equals(lines[n])) {
                lines[n] = s;
                widths[n] = textWidth(measured, s);
            }
            colors[n++] = color;
        }

        @Override
        boolean update(Minecraft mc, Features.F f, boolean sample) {
            n = 0;
            Font font = Fonts.hud(1);
            if (font != measured) {
                measured = font;
                java.util.Arrays.fill(lines, null);
            }
            lines(mc, f, sample);
            int widest = 0;
            for (int i = 0; i < n; i++) widest = Math.max(widest, widths[i]);
            w = widest + 8;
            h = 4 + 10 * n;
            return n > 0;
        }

        @Override
        void draw(GuiGraphicsExtractor g, Minecraft mc, Features.F f) {
            back(g, f, 0, 0, w, h);
            for (int i = 0; i < n; i++) text(g, Fonts.hud(scale(f)), f, lines[i], 4, 3 + 10 * i, colors[i]);
        }
    }

    private static final String[] WAYS = {T.t("South"), T.t("West"), T.t("North"), T.t("East")};
    private static final long STARTED = System.nanoTime();

    private static final class Fps extends Lines {
        private int last = -1;
        private String s;

        void lines(Minecraft mc, Features.F f, boolean sample) {
            if (mc.getFps() != last) s = T.t("%d FPS", last = mc.getFps());
            add(s, 0);
        }
    }

    private static final class Coords extends Lines {
        private int x, y, z, way = -1;
        private String s;

        void lines(Minecraft mc, Features.F f, boolean sample) {
            LocalPlayer p = mc.player;
            if (Features.streamer) {
                if (sample) add(T.t("Coordinates hidden"), 0);
            } else if (mc.showOnlyReducedInfo()) {
                add(T.t("Coordinates are off here"), 0);
            } else if (p == null) {
                if (sample) add("-128  64  256   " + WAYS[2], 0);
            } else {
                int nx = p.getBlockX(), ny = p.getBlockY(), nz = p.getBlockZ(), nw = Math.floorMod(Math.round(p.getYRot() / 90), 4);
                if (nx != x || ny != y || nz != z || nw != way) {
                    x = nx;
                    y = ny;
                    z = nz;
                    way = nw;
                    s = x + "  " + y + "  " + z + "   " + WAYS[way];
                }
                add(s, 0);
            }
        }
    }

    static void stand(GuiGraphicsExtractor g, String icon, int x, int y) {
        float k = g.pose().m00() * (float) Minecraft.getInstance().getWindow().getGuiScale();
        var pose = g.pose();
        pose.pushMatrix();
        pose.translate(x, y);
        pose.scale(1 / k);
        Art.icon(g, icon, 0, 0, Math.round(16 * k), Ui.faded(Ui.theme.text()));
        pose.popMatrix();
    }

    /** A compass strip that turns with the player. */
    private static final class Direction extends Piece {
        private static final String[] MARKS = {"S", "SW", "W", "NW", "N", "NE", "E", "SE"};

        boolean update(Minecraft mc, Features.F f, boolean sample) {
            w = 160;
            h = 18;
            return mc.player != null || sample;
        }

        void draw(GuiGraphicsExtractor g, Minecraft mc, Features.F f) {
            back(g, f, 0, 0, w, h);
            float yaw = mc.player == null ? 0 : mc.player.getYRot();
            // one step every 15 degrees, one pixel per degree
            int first = (int) Math.ceil((yaw - 72) / 15);
            for (int i = first; i * 15 <= yaw + 72; i++) {
                int x = w / 2 + Math.round(i * 15 - yaw);
                if (Math.floorMod(i, 3) == 0) {
                    String s = MARKS[Math.floorMod(i / 3, 8)];
                    text(g, Fonts.hud(scale(f)), f, s, x - Fonts.hud(scale(f)).width(s) / 2, 6, 0);
                } else {
                    Ui.fill(g, x, 8, 1, 4, Ui.theme.muted());
                }
            }
            Ui.fill(g, w / 2, 1, 1, 4, Ui.theme.accent());
        }
    }

    private static final class Keys extends Piece {
        private final Map<String, String> names = new HashMap<>();

        boolean update(Minecraft mc, Features.F f, boolean sample) {
            w = 64;
            h = 70;
            return true;
        }

        void draw(GuiGraphicsExtractor g, Minecraft mc, Features.F f) {
            var o = mc.options;
            cap(g, Fonts.hud(scale(f)), f, o.keyUp, 22, 0, 20);
            cap(g, Fonts.hud(scale(f)), f, o.keyLeft, 0, 18, 20);
            cap(g, Fonts.hud(scale(f)), f, o.keyDown, 22, 18, 20);
            cap(g, Fonts.hud(scale(f)), f, o.keyRight, 44, 18, 20);
            cap(g, Fonts.hud(scale(f)), f, o.keyAttack, 0, 36, 31);
            cap(g, Fonts.hud(scale(f)), f, o.keyUse, 33, 36, 31);
            cap(g, Fonts.hud(scale(f)), f, o.keyJump, 0, 54, 64);
        }

        private void cap(GuiGraphicsExtractor g, Font font, Features.F f, net.minecraft.client.KeyMapping key, int x, int y, int w) {
            // keyed by the bound key, so a rebind makes a new entry
            String bound = key.saveString();
            String s = names.get(bound);
            if (s == null) {
                s = key.getTranslatedKeyMessage().getString().replace("Left Button", "LMB").replace("Right Button", "RMB").replace("Middle Button", "MMB");
                names.put(bound, s = font.plainSubstrByWidth(s, w - 2));
            }
            boolean down = key.isDown();
            if (down) Ui.round(g, x, y, w, 16, 2, Ui.alpha(Ui.theme.accent(), 0.82f));
            else back(g, f, x, y, w, 16);
            g.text(font, s, x + (w - font.width(s)) / 2, y + 4, Ui.faded(down ? Ui.theme.onAccent() : f.color != 0 ? f.color : Ui.theme.text()), false);
        }
    }

    /** The times of the last clicks, per mouse button. */
    private static final long[][] clicks = new long[2][32];
    private static final int[] clickAt = new int[2];

    static void click(InputConstants.Key key) {
        var o = Minecraft.getInstance().options;
        int side = o.keyAttack.matches(key) ? 0 : o.keyUse.matches(key) ? 1 : -1;
        if (side < 0) return;
        clicks[side][clickAt[side]] = System.nanoTime();
        clickAt[side] = (clickAt[side] + 1) % clicks[side].length;
    }

    private static int perSecond(int side) {
        long now = System.nanoTime();
        int n = 0;
        for (long at : clicks[side]) if (at != 0 && now - at < 1_000_000_000L) n++;
        return n;
    }

    private static final class Cps extends Lines {
        private int last = -1;
        private String s;

        void lines(Minecraft mc, Features.F f, boolean sample) {
            int l = perSecond(0), r = perSecond(1);
            if (l * 100 + r != last) {
                last = l * 100 + r;
                s = T.t("%d | %d CPS", l, r);
            }
            add(s, 0);
        }
    }

    private static final class Ping extends Lines {
        private int last = -2;
        private String s, ip, shown;

        void lines(Minecraft mc, Features.F f, boolean sample) {
            ServerData server = mc.getSingleplayerServer() == null ? mc.getCurrentServer() : null;
            if (server == null) {
                add(T.t("Singleplayer"), 0);
                return;
            }
            PlayerInfo info = mc.getConnection() == null || mc.player == null ? null : mc.getConnection().getPlayerInfo(mc.player.getUUID());
            int ms = info == null ? -1 : info.getLatency();
            if (ms != last) {
                last = ms;
                s = ms < 0 ? T.t("Ping ?") : T.t("%d ms", ms);
            }
            add(s, 0);
            if (Features.streamer) return;
            if (!server.ip.equals(ip)) shown = Overgrove.clean(ip = server.ip, 48);
            add(shown, Ui.theme.muted());
        }
    }

    private static final class Saturation extends Lines {
        private float last = -1;
        private String s;

        void lines(Minecraft mc, Features.F f, boolean sample) {
            if (mc.player == null) return;
            float now = mc.player.getFoodData().getSaturationLevel();
            if (now != last) s = T.t("Saturation %.1f", last = now);
            add(s, 0);
        }
    }

    private static long watchFrom, watched;

    static void watch() {
        if (watchFrom == 0) {
            watchFrom = System.nanoTime();
        } else {
            watched += System.nanoTime() - watchFrom;
            watchFrom = 0;
        }
    }

    static void watchReset() {
        watched = 0;
        if (watchFrom != 0) watchFrom = System.nanoTime();
    }

    static boolean watching() {
        return watchFrom != 0;
    }

    private static String span(long seconds) {
        return String.format(seconds >= 3600 ? "%1$d:%2$02d:%3$02d" : "%2$d:%3$02d", seconds / 3600, seconds / 60 % 60, seconds % 60);
    }

    private static final class Clock extends Lines {
        private long second = -1, day = -1, session = -1, watch = -1;
        private String time, dayText, sessionText, watchText;

        private int version = -1;
        private boolean showTime, showDay, showSession, showWatch;

        void lines(Minecraft mc, Features.F f, boolean sample) {
            long now = System.nanoTime();
            if (version != Features.version) {
                version = Features.version;
                showTime = Features.flag(f, "time", true);
                showDay = Features.flag(f, "day", true);
                showSession = Features.flag(f, "session", true);
                showWatch = Features.flag(f, "stopwatch", false);
            }
            if (showTime) {
                long s = System.currentTimeMillis() / 1000;
                if (s != second) {
                    second = s;
                    LocalTime t = LocalTime.now();
                    time = String.format("%02d:%02d", t.getHour(), t.getMinute());
                }
                add(time, 0);
            }
            if (showDay && mc.level != null) {
                long d = mc.level.getOverworldClockTime() / 24000 + 1;
                if (d != day) dayText = T.t("Day %d", day = d);
                add(dayText, 0);
            }
            if (showSession) {
                long s = (now - STARTED) / 1_000_000_000L;
                if (s != session) sessionText = T.t("Played %s", span(session = s));
                add(sessionText, 0);
            }
            if (showWatch) {
                long nanos = watched + (watchFrom == 0 ? 0 : now - watchFrom), tenths = nanos / 100_000_000L;
                if (tenths != watch) {
                    watch = tenths;
                    watchText = T.t("Stopwatch %s", span(tenths / 10) + "." + tenths % 10);
                }
                add(watchText, watchFrom != 0 ? Ui.theme.accent() : 0);
            }
        }
    }

    private static final class Memory extends Lines {
        private long at;
        private String s;

        void lines(Minecraft mc, Features.F f, boolean sample) {
            long now = System.nanoTime();
            if (s == null || now - at > 500_000_000L) {
                at = now;
                Runtime r = Runtime.getRuntime();
                long used = r.totalMemory() - r.freeMemory(), max = r.maxMemory();
                s = T.t("Memory %d%%  %d / %d MB", used * 100 / max, used >> 20, max >> 20);
            }
            add(s, 0);
        }
    }

    private static final class Packs extends Lines {
        private long at;
        private final List<String> names = new ArrayList<>();

        void lines(Minecraft mc, Features.F f, boolean sample) {
            long now = System.nanoTime();
            if (at == 0 || now - at > 2_000_000_000L) {
                at = now;
                names.clear();
                for (Pack p : mc.getResourcePackRepository().getSelectedPacks()) {
                    if (!p.isRequired() && !p.getId().equals("vanilla") && names.size() < 8) names.add(Overgrove.clean(p.getTitle().getString(), 32));
                }
            }
            if (names.isEmpty() && !sample) return;
            add(names.isEmpty() ? T.t("No resource packs") : T.t("Resource packs"), Ui.theme.accent());
            for (int i = names.size() - 1; i >= 0; i--) add(names.get(i), 0);
        }
    }

    private static final class Potions extends Lines {
        private long at;
        private final List<String> names = new ArrayList<>();
        private final List<Integer> tints = new ArrayList<>();

        void lines(Minecraft mc, Features.F f, boolean sample) {
            long now = System.nanoTime();
            if (at == 0 || now - at > 250_000_000L) {
                at = now;
                names.clear();
                tints.clear();
                if (mc.player != null) {
                    for (MobEffectInstance e : mc.player.getActiveEffects()) {
                        String s = e.getEffect().value().getDisplayName().getString();
                        if (e.getAmplifier() > 0) s += " " + (e.getAmplifier() + 1);
                        names.add(s + "  " + (e.isInfiniteDuration() ? "--:--" : span(e.getDuration() / 20)));
                        tints.add(0xFF000000 | e.getEffect().value().getColor());
                    }
                }
            }
            for (int i = 0; i < names.size(); i++) add(names.get(i), tints.get(i));
            if (names.isEmpty() && sample) add(T.t("Speed 2  1:30"), 0xFF8FD8FF);
        }
    }

    private static final class Friends extends Lines {
        private int count = -1;
        private String many;

        void lines(Minecraft mc, Features.F f, boolean sample) {
            List<String> list = Overgrove.friends();
            if (Features.streamer && !list.isEmpty()) {
                add(T.t("%d friends online", list.size()), Ui.theme.accent());
                return;
            }
            if (list.isEmpty()) {
                if (sample) add(T.t("No friends online"), Ui.theme.accent());
                return;
            }
            if (Features.streamer) {
                if (list.size() != count) many = T.t("%d friends online", count = list.size());
                add(many, Ui.theme.accent());
                return;
            }
            add(T.t("Friends online"), Ui.theme.accent());
            for (int i = 0; i < list.size(); i++) add(list.get(i), 0);
        }
    }

    private static final EquipmentSlot[] WORN = {EquipmentSlot.HEAD, EquipmentSlot.CHEST, EquipmentSlot.LEGS, EquipmentSlot.FEET, EquipmentSlot.MAINHAND};
    private static ItemStack[] samples;

    /** Items with their durability, one per row. */
    private static final class Armor extends Piece {
        private final ItemStack[] stacks = new ItemStack[WORN.length];
        private final String[] left = new String[WORN.length];
        private final int[] tint = new int[WORN.length], seen = new int[WORN.length];
        private int n;
        private boolean fake;

        private void add(ItemStack s) {
            int max = s.isDamageableItem() ? s.getMaxDamage() : 0;
            int now = max > 0 ? max - s.getDamageValue() : -s.getCount();
            if (left[n] == null || now != seen[n]) {
                seen[n] = now;
                left[n] = String.valueOf(Math.abs(now));
            }
            tint[n] = max > 0 && now * 5 < max ? 0xFFFF8F8F : 0;
            stacks[n++] = s;
        }

        boolean update(Minecraft mc, Features.F f, boolean sample) {
            n = 0;
            fake = sample && mc.level == null;
            if (fake) {
                w = 50;
                h = 38;
                return true;
            }
            if (mc.player != null) {
                for (EquipmentSlot slot : WORN) {
                    ItemStack s = mc.player.getItemBySlot(slot);
                    if (!s.isEmpty()) add(s);
                }
            }
            if (n == 0 && sample && mc.level != null) {
                if (samples == null) samples = new ItemStack[] {new ItemStack(Items.DIAMOND_HELMET), new ItemStack(Items.DIAMOND_CHESTPLATE), new ItemStack(Items.IRON_PICKAXE)};
                for (ItemStack s : samples) add(s);
            }
            w = 50;
            h = 2 + 18 * n;
            return n > 0;
        }

        void draw(GuiGraphicsExtractor g, Minecraft mc, Features.F f) {
            back(g, f, 0, 0, w, h);
            if (fake) {
                stand(g, "helmet", 2, 2);
                stand(g, "chest", 2, 20);
                text(g, Fonts.hud(scale(f)), f, "363", 22, 6, 0);
                text(g, Fonts.hud(scale(f)), f, "528", 22, 24, 0);
                return;
            }
            for (int i = 0; i < n; i++) {
                g.item(stacks[i], 2, 2 + 18 * i);
                text(g, Fonts.hud(scale(f)), f, left[i], 22, 6 + 18 * i, tint[i]);
            }
        }
    }

    private static final class ItemCounter extends Piece {
        private ItemStack held;
        private int count = -1;
        private String s;
        private boolean fake;

        boolean update(Minecraft mc, Features.F f, boolean sample) {
            fake = sample && mc.level == null;
            if (fake) {
                w = 44;
                h = 20;
                return true;
            }
            held = mc.player == null ? null : mc.player.getMainHandItem();
            if (held == null || held.isEmpty()) {
                if (!sample || mc.level == null) return false;
                held = new ItemStack(Items.ARROW);
            }
            int total = 0;
            var inventory = mc.player.getInventory();
            for (int i = 0; i < inventory.getContainerSize(); i++) {
                ItemStack other = inventory.getItem(i);
                if (other.getItem() == held.getItem()) total += other.getCount();
            }
            if (total != count) s = String.valueOf(count = total);
            w = 26 + textWidth(Fonts.hud(1), s);
            h = 20;
            return true;
        }

        void draw(GuiGraphicsExtractor g, Minecraft mc, Features.F f) {
            back(g, f, 0, 0, w, h);
            if (fake) {
                stand(g, "arrow", 2, 2);
                text(g, Fonts.hud(scale(f)), f, "64", 22, 6, 0);
                return;
            }
            g.item(held, 2, 2);
            text(g, Fonts.hud(scale(f)), f, s, 22, 6, 0);
        }
    }

    /** Says that a key is being kept down. */
    private static final class Toggled extends Lines {
        private final String on;
        private final boolean sneak;

        Toggled(boolean sneak) {
            this.sneak = sneak;
            on = sneak ? T.t("Sneaking") : T.t("Sprinting");
        }

        void lines(Minecraft mc, Features.F f, boolean sample) {
            if (Features.flag(f, "text", true) && (sample || (sneak ? mc.options.keyShift : mc.options.keySprint).isDown())) add(on, 0);
        }
    }

    /** The scoreboard at the side, drawn by us so that it can be moved and resized. */
    private static final class Scores extends Piece {
        private final List<Component> names = new ArrayList<>(), values = new ArrayList<>();
        private Component title;
        private long at;
        private int version;

        private void read(Minecraft mc, boolean numbers) {
            names.clear();
            values.clear();
            title = null;
            if (mc.level == null || mc.player == null) return;
            var board = mc.level.getScoreboard();
            var team = board.getPlayersTeam(mc.player.getScoreboardName());
            var own = team == null ? null : team.getColor().map(c -> board.getDisplayObjective(c.displaySlot())).orElse(null);
            var objective = own != null ? own : board.getDisplayObjective(DisplaySlot.SIDEBAR);
            if (objective == null) return;
            title = objective.getDisplayName();
            var format = objective.numberFormatOrDefault(StyledFormat.SIDEBAR_DEFAULT);
            board.listPlayerScores(objective).stream().filter(e -> !e.isHidden())
                .sorted(Comparator.comparingInt(PlayerScoreEntry::value).reversed().thenComparing(PlayerScoreEntry::owner, String.CASE_INSENSITIVE_ORDER))
                .limit(15).forEach(e -> {
                    names.add(PlayerTeam.formatNameForTeam(board.getPlayersTeam(e.owner()), e.ownerName()));
                    values.add(numbers ? e.formatValue(format) : Component.empty());
                });
        }

        boolean update(Minecraft mc, Features.F f, boolean sample) {
            long now = System.nanoTime();
            if (version != Features.version || now - at > 200_000_000L || sample) {
                version = Features.version;
                at = now;
                boolean numbers = !Features.flag(f, "numbers", false);
                read(mc, numbers);
                if (title == null && sample) {
                    title = Component.literal(T.t("Scoreboard"));
                    for (int i = 3; i > 0; i--) {
                        names.add(Component.literal(T.t("Player %d", 4 - i)));
                        values.add(Component.literal(numbers ? "\u00a7c" + i * 5 : ""));
                    }
                }
                if (title != null) {
                    var font = mc.font;
                    int widest = font.width(title);
                    for (int i = 0; i < names.size(); i++) widest = Math.max(widest, font.width(names.get(i)) + (numbers ? font.width(values.get(i)) + 8 : 0));
                    w = widest + 8;
                    h = 14 + 9 * names.size();
                }
            }
            return title != null;
        }

        void draw(GuiGraphicsExtractor g, Minecraft mc, Features.F f) {
            back(g, f, 0, 0, w, h);
            var font = mc.font;
            int color = Ui.faded(f.color != 0 ? f.color : Ui.theme.text());
            g.text(font, title, (w - font.width(title)) / 2, 3, color, f.shadow);
            for (int i = 0; i < names.size(); i++) {
                g.text(font, names.get(i), 4, 13 + 9 * i, color, f.shadow);
                g.text(font, values.get(i), w - 4 - font.width(values.get(i)), 13 + 9 * i, color, f.shadow);
            }
        }
    }

    /** Pieces that a ready arrangement may switch on and off; the others are features of their own. */
    static boolean arranged(Features.F f) {
        return f.category.equals("HUD") && !f.id.equals("scoreboard") && !fixed(f);
    }

    /** These stand where Minecraft would draw them until moved; nothing else makes room for them. */
    private static boolean fixed(Features.F f) {
        return f.id.equals("boss-bar") || f.id.equals("titles");
    }

    private static final Piece[] pieces = new Piece[Features.all.size()];
    /** The features that are a piece on the screen, in drawing order. */
    static final Features.F[] shown;

    static {
        List<Features.F> found = new ArrayList<>();
        for (Features.F f : Features.all) {
            Piece p = switch (f.id) {
                case "fps" -> new Fps();
                case "coords" -> new Coords();
                case "keys" -> new Keys();
                case "direction" -> new Direction();
                case "cps" -> new Cps();
                case "ping" -> new Ping();
                case "armor" -> new Armor();
                case "potions" -> new Potions();
                case "item-counter" -> new ItemCounter();
                case "saturation" -> new Saturation();
                case "clock" -> new Clock();
                case "memory" -> new Memory();
                case "packs" -> new Packs();
                case "friends" -> new Friends();
                case "music" -> new MusicPiece();
                case "toggle-sneak" -> new Toggled(true);
                case "toggle-sprint" -> new Toggled(false);
                case "scoreboard" -> new Scores();
                case "combo" -> new Pieces.Combo();
                case "armor-warning" -> new Pieces.ArmorWarning();
                case "ammo-counter" -> new Pieces.Ammo();
                case "cooldowns" -> new Pieces.Cooldowns();
                case "boss-bar" -> new Pieces.Boss();
                case "titles" -> new Pieces.Titles();
                case "minimap" -> new Minimap();
                case "voice-chat" -> new Mods.Sign();
                default -> null;
            };
            if (p != null) {
                pieces[f.index] = p;
                found.add(f);
            }
        }
        shown = found.toArray(Features.F[]::new);
    }

    static Piece piece(Features.F f) {
        return f.index < pieces.length ? pieces[f.index] : null;
    }

    static float scale(Features.F f) {
        return f.size * (Features.bigText ? 1.25f : 1);
    }

    static int width(Features.F f) {
        return Math.round(piece(f).w * scale(f));
    }

    static int height(Features.F f) {
        return Math.round(piece(f).h * scale(f));
    }

    /** Nothing touches the edge of the window. */
    static final int MARGIN = 4;

    /** Where the pieces the player never moved have been put; worked out again only when something changes. */
    private static final int[][] auto = new int[64][];
    private static long arranged;

    private static String profile(Features.F f) {
        return f.global ? null : Features.profile;
    }

    static boolean moved(Features.F f) {
        var c = Features.config;
        String p = profile(f);
        if (c.has(p, f.id, "x") || c.has(p, f.id, "y")) return true;
        // a preset used in this profile outranks where the piece was put without one
        return p != null && !c.has(p, f.id, "ax") && (c.has(null, f.id, "x") || c.has(null, f.id, "y"));
    }

    /** Called with every piece's size known and before any is drawn. */
    static void arrange(int sw, int sh) {
        long now = sw * 31L + sh;
        for (Features.F f : shown) {
            Piece p = piece(f);
            if (!f.on || p.w <= 0 || fixed(f)) continue;
            // sizes in steps of eight, so that a number growing by a digit moves nothing
            boolean own = moved(f);
            now = now * 31 + f.index * 7L + ((width(f) + 7) / 8) * 131L + height(f) + (own ? Float.floatToIntBits(f.x) * 3L + Float.floatToIntBits(f.y) : ax(f) > 0.5f ? 1 : 0)
                + Float.floatToIntBits(ax(f)) * 5L + Float.floatToIntBits(ay(f)) * 11L;
        }
        if (now == arranged) return;
        arranged = now;
        java.util.Arrays.fill(auto, null);
        List<int[]> taken = Places.blocked(sw, sh);
        // what the player placed stays; the others make room for it
        for (Features.F f : shown) {
            if (f.on && piece(f).w > 0 && moved(f) && !fixed(f)) taken.add(new int[] {x(f, sw), y(f, sh), width(f), height(f)});
        }
        for (Features.F f : shown) {
            if (!f.on || piece(f).w <= 0 || moved(f) || f.index >= auto.length || fixed(f)) continue;
            int w = (width(f) + 7) / 8 * 8, h = height(f);
            int[] at = Places.find(sw, sh, MARGIN, taken, w, h, ax(f), ay(f));
            taken.add(new int[] {at[0], at[1], w, h});
            // on the right half a piece keeps its right edge
            if (at[0] + w / 2 > sw / 2) at[0] += w - width(f);
            auto[f.index] = at;
        }
    }

    /** The corner a piece leans to while not moved: the preset's, else the usual one. */
    private static float ax(Features.F f) {
        return Features.number(f, "ax", f.x, 0, 1);
    }

    private static float ay(Features.F f) {
        return Features.number(f, "ay", f.y, 0, 1);
    }

    private static int[] placed(Features.F f) {
        return f.index < auto.length && !moved(f) ? auto[f.index] : null;
    }

    static int x(Features.F f, int screen) {
        int[] at = placed(f);
        int room = Math.max(0, screen - 2 * MARGIN - width(f));
        return at != null ? Math.clamp(at[0], MARGIN, MARGIN + room) : MARGIN + Math.round(f.x * room);
    }

    static int y(Features.F f, int screen) {
        int[] at = placed(f);
        int room = Math.max(0, screen - 2 * MARGIN - height(f));
        return at != null ? Math.clamp(at[1], MARGIN, MARGIN + room) : MARGIN + Math.round(f.y * room);
    }

    static void at(GuiGraphicsExtractor g, Minecraft mc, Features.F f, float x, float y, float scale) {
        var pose = g.pose();
        pose.pushMatrix();
        try {
            pose.translate(x, y);
            pose.scale(scale);
            piece(f).draw(g, mc, f);
        } finally {
            pose.popMatrix();
        }
    }

    /** Draws every piece that is on. Returns nothing; each piece keeps the size it was drawn at. */
    static void draw(GuiGraphicsExtractor g, Minecraft mc, boolean sample) {
        // first every piece learns its size, then they are put in place, then drawn
        for (Features.F f : shown) {
            if (!f.on) continue;
            try {
                if (!piece(f).update(mc, f, sample)) piece(f).w = 0;
            } catch (Exception | LinkageError e) {
                piece(f).w = 0;
                Features.fail(f, e);
            }
        }
        arrange(g.guiWidth(), g.guiHeight());
        for (Features.F f : shown) {
            if (!f.on || piece(f).w <= 0) continue;
            try {
                at(g, mc, f, x(f, g.guiWidth()), y(f, g.guiHeight()), scale(f));
            } catch (Exception | LinkageError e) {
                Features.fail(f, e);
            }
        }
    }
}
