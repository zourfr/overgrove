package overgrove;

import java.util.*;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.LerpingBossEvent;
import net.minecraft.client.resources.sounds.SimpleSoundInstance;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.Identifier;
import net.minecraft.sounds.SoundEvents;
import net.minecraft.world.BossEvent;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.ItemCooldowns;
import overgrove.mixin.*;

/** The screen pieces of the fights and of what Minecraft itself draws at the top and in the middle. */
final class Pieces {
    static final class Combo extends Hud.Lines {
        private int last = -1;
        private String s;

        void lines(Minecraft mc, Features.F f, boolean sample) {
            int n = System.nanoTime() - Tools.lastHit > Features.number(f, "timeout", 3, 1, 10) * 1e9f ? 0 : Tools.combo;
            if (n == 0) {
                Tools.combo = 0;
                if (!sample) return;
                n = 5;
            }
            if (n != last) s = T.t("%d combo", last = n);
            add(s, 0);
        }
    }

    private static final EquipmentSlot[] ARMOR = {EquipmentSlot.HEAD, EquipmentSlot.CHEST, EquipmentSlot.LEGS, EquipmentSlot.FEET};
    private static final String[] PARTS = {"Helmet", "Chestplate", "Leggings", "Boots"};

    static final class ArmorWarning extends Hud.Lines {
        private final int[] percent = {-1, -1, -1, -1};
        private final String[] text = new String[4];
        private final boolean[] warned = new boolean[4];

        void lines(Minecraft mc, Features.F f, boolean sample) {
            float below = Features.number(f, "below", 0.1f, 0.05f, 0.5f);
            boolean any = false, fresh = false;
            for (int i = 0; i < 4 && mc.player != null; i++) {
                ItemStack s = mc.player.getItemBySlot(ARMOR[i]);
                int max = s.isDamageableItem() ? s.getMaxDamage() : 0, left = max - (max > 0 ? s.getDamageValue() : 0);
                boolean low = max > 0 && left <= max * below;
                if (low) {
                    int now = left * 100 / max;
                    if (now != percent[i]) text[i] = T.t("%s %d%%", T.t(PARTS[i]), percent[i] = now);
                    add(text[i], 0xFFFF8F8F);
                    any = true;
                    fresh |= !warned[i];
                }
                warned[i] = low;
            }
            if (fresh && !sample && Features.flag(f, "sound", false)) mc.getSoundManager().play(SimpleSoundInstance.forUI(SoundEvents.NOTE_BLOCK_PLING, 0.7f, 1f));
            if (!any && sample) add(T.t("%s %d%%", T.t(PARTS[0]), 8), 0xFFFF8F8F);
        }
    }

    private static ItemStack[] ammo;

    static final class Ammo extends Hud.Piece {
        private final int[] count = new int[3], seen = {-1, -1, -1};
        private final String[] text = new String[3];
        private static final String[] SAMPLE = {"2", "64", "16"};
        private boolean sampled;

        boolean update(Minecraft mc, Features.F f, boolean sample) {
            if (ammo == null && mc.level != null) ammo = new ItemStack[] {new ItemStack(Items.TOTEM_OF_UNDYING), new ItemStack(Items.ARROW), new ItemStack(Items.ENDER_PEARL)};
            Arrays.fill(count, 0);
            if (mc.player != null) {
                var inventory = mc.player.getInventory();
                for (int i = 0; i < inventory.getContainerSize(); i++) {
                    ItemStack s = inventory.getItem(i);
                    if (s.is(Items.TOTEM_OF_UNDYING)) count[0] += s.getCount();
                    else if (s.is(Items.ARROW) || s.is(Items.SPECTRAL_ARROW) || s.is(Items.TIPPED_ARROW)) count[1] += s.getCount();
                    else if (s.is(Items.ENDER_PEARL)) count[2] += s.getCount();
                }
            }
            sampled = sample && count[0] + count[1] + count[2] == 0;
            w = 2;
            for (int i = 0; i < 3; i++) {
                if (count[i] != seen[i]) text[i] = String.valueOf(seen[i] = count[i]);
                if (sampled || count[i] > 0) w += 22 + Hud.textWidth(Fonts.hud(1), sampled ? SAMPLE[i] : text[i]);
            }
            h = 20;
            return w > 2;
        }

        void draw(GuiGraphicsExtractor g, Minecraft mc, Features.F f) {
            Hud.back(g, f, 0, 0, w, h);
            int x = 2;
            for (int i = 0; i < 3; i++) {
                if (!sampled && count[i] == 0) continue;
                String s = sampled ? SAMPLE[i] : text[i];
                if (ammo != null) g.item(ammo[i], x, 2);
                else Hud.stand(g, i == 0 ? "comfort" : i == 1 ? "arrow" : "globe", x, 2);
                Hud.text(g, Fonts.hud(Hud.scale(f)), f, s, x + 18, 6, 0);
                x += 22 + Hud.textWidth(Fonts.hud(1), s);
            }
        }
    }

    private static final int ROWS = 5;

    static final class Cooldowns extends Hud.Piece {
        private final ItemStack[] stacks = new ItemStack[ROWS];
        private final Identifier[] groups = new Identifier[ROWS];
        private final int[] tenths = new int[ROWS], seen = new int[ROWS];
        private final String[] text = new String[ROWS];
        private int n;
        private boolean fake;

        private void add(ItemStack stack, Identifier group, int left) {
            if (text[n] == null || seen[n] != left) text[n] = (seen[n] = left) / 10 + "." + left % 10 + " s";
            stacks[n] = stack;
            groups[n++] = group;
        }

        boolean update(Minecraft mc, Features.F f, boolean sample) {
            n = 0;
            fake = false;
            if (mc.player != null) {
                ItemCooldowns all = mc.player.getCooldowns();
                var running = ((CooldownsAccessor) all).overgrove$running();
                if (!running.isEmpty()) {
                    int now = ((CooldownsAccessor) all).overgrove$tick();
                    var inventory = mc.player.getInventory();
                    next:
                    for (int i = 0; i < inventory.getContainerSize() && n < ROWS; i++) {
                        ItemStack s = inventory.getItem(i);
                        if (s.isEmpty() || !all.isOnCooldown(s)) continue;
                        Identifier group = all.getCooldownGroup(s);
                        for (int k = 0; k < n; k++) if (group.equals(groups[k])) continue next;
                        if (running.get(group) instanceof Object one) add(s, group, Math.max(0, ((CooldownAccessor) one).overgrove$end() - now) / 2);
                    }
                }
            }
            if (n == 0 && sample) {
                fake = mc.level == null;
                if (fake) text[0] = "0.8 s";
                else add(new ItemStack(Items.ENDER_PEARL), null, 8);
            }
            w = 52;
            h = 2 + 18 * Math.max(fake ? 1 : 0, n);
            return n > 0 || fake;
        }

        void draw(GuiGraphicsExtractor g, Minecraft mc, Features.F f) {
            Hud.back(g, f, 0, 0, w, h);
            if (fake) {
                Hud.stand(g, "reset", 2, 2);
                Hud.text(g, Fonts.hud(Hud.scale(f)), f, text[0], 22, 6, 0);
                return;
            }
            for (int i = 0; i < n; i++) {
                g.item(stacks[i], 2, 2 + 18 * i);
                Hud.text(g, Fonts.hud(Hud.scale(f)), f, text[i], 22, 6 + 18 * i, 0);
            }
        }
    }

    /** The boss bars, drawn by us with the game's own pictures so that they can be moved and resized. */
    static final class Boss extends Hud.Piece {
        private final List<BossEvent> events = new ArrayList<>();
        private BossEvent sampleBar;

        boolean update(Minecraft mc, Features.F f, boolean sample) {
            events.clear();
            events.addAll(((BossAccessor) mc.gui.hud.getBossOverlay()).overgrove$events().values());
            if (events.isEmpty() && sample) {
                if (sampleBar == null) sampleBar = new LerpingBossEvent(new UUID(0, 0), Component.literal(T.t("Boss bar")), 0.7f,
                    BossEvent.BossBarColor.PINK, BossEvent.BossBarOverlay.PROGRESS, false, false, false);
                events.add(sampleBar);
            }
            w = 182;
            for (int i = 0; i < events.size(); i++) w = Math.max(w, mc.font.width(events.get(i).getName()));
            w += 4;
            h = 19 * events.size();
            return !events.isEmpty();
        }

        void draw(GuiGraphicsExtractor g, Minecraft mc, Features.F f) {
            Hud.back(g, f, 0, 0, w, h);
            var overlay = (BossAccessor) mc.gui.hud.getBossOverlay();
            int color = Ui.faded(f.color != 0 ? f.color : 0xFFFFFFFF);
            for (int i = 0; i < events.size(); i++) {
                BossEvent e = events.get(i);
                g.text(mc.font, e.getName(), (w - mc.font.width(e.getName())) / 2, 19 * i, color, f.shadow);
                overlay.overgrove$bar(g, (w - 182) / 2, 19 * i + 9, e);
            }
        }
    }

    /** The big title and the line under it. */
    static final class Titles extends Hud.Piece {
        private Component title, subtitle, sampleTitle, sampleSub;
        private int alpha;

        boolean update(Minecraft mc, Features.F f, boolean sample) {
            var hud = (TitleAccessor) mc.gui.hud;
            int time = hud.overgrove$time();
            title = time > 0 ? hud.overgrove$title() : null;
            subtitle = hud.overgrove$subtitle();
            alpha = 255;
            if (title != null) {
                float left = time - mc.getDeltaTracker().getGameTimeDeltaPartialTick(false);
                int in = hud.overgrove$in(), stay = hud.overgrove$stay(), out = hud.overgrove$out();
                if (time > out + stay && in > 0) alpha = (int) ((in + stay + out - left) * 255 / in);
                if (time <= out && out > 0) alpha = (int) (left * 255 / out);
                alpha = Math.clamp(alpha, 0, 255);
            } else if (sample) {
                if (sampleTitle == null) {
                    sampleTitle = Component.literal(T.t("Title"));
                    sampleSub = Component.literal(T.t("Subtitle"));
                }
                title = sampleTitle;
                subtitle = sampleSub;
            }
            if (title == null) return false;
            w = 8 + Math.max(4 * mc.font.width(title), subtitle == null ? 0 : 2 * mc.font.width(subtitle));
            h = 62;
            return alpha >= 8;
        }

        void draw(GuiGraphicsExtractor g, Minecraft mc, Features.F f) {
            Hud.back(g, f, 0, 0, w, h);
            int color = Ui.faded(alpha << 24 | (f.color != 0 ? f.color : 0xFFFFFFFF) & 0xFFFFFF);
            line(g, mc, f, title, 4, 2, color);
            if (subtitle != null) line(g, mc, f, subtitle, 2, 42, color);
        }

        private void line(GuiGraphicsExtractor g, Minecraft mc, Features.F f, Component text, int size, int y, int color) {
            var pose = g.pose();
            pose.pushMatrix();
            pose.translate(w / 2f, y);
            pose.scale(size);
            g.text(mc.font, text, -mc.font.width(text) / 2, 0, color, f.shadow);
            pose.popMatrix();
        }
    }
}
