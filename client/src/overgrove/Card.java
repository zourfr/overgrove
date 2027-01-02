package overgrove;

import com.mojang.blaze3d.platform.InputConstants;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

/** A small panel with a few words and two buttons: the first-time tour, and the notice after a crash. */
final class Card extends Screen {
    private static final Features.F tour = Features.get("tour");
    private static boolean offered;

    private final Screen back;
    /** The crash notice instead of the tour. */
    private final boolean safe;
    private int page;
    // the two buttons as last drawn, in our units
    private final float[] first = new float[4], second = new float[4];

    private Card(Screen back, boolean safe) {
        super(Component.literal("Overgrove"));
        this.back = back;
        this.safe = safe;
    }

    static void tour(Screen back) {
        Minecraft.getInstance().gui.setScreen(new Card(back, false));
    }

    /** Called every tick: once, on the first title screen. */
    static void tick(Minecraft mc) {
        if (offered || !(mc.gui.screen() instanceof TitleScreen title) || mc.gui.overlay() != null) return;
        offered = true;
        if (Safe.active()) mc.gui.setScreen(new Card(title, true));
        else if (tour.on && Features.text("tourSeen", "").isEmpty()) tour(title);
    }

    @Override
    public void extractBackground(GuiGraphicsExtractor g) {
        if (minecraft.level == null) extractPanorama(g);
        if (Background.themed() || Background.blur) extractBlurredBackground(g);
        g.fill(0, 0, width, height, Background.themed() ? 0x73080B14 : Palette.VEIL);
    }

    @Override
    public void extractRenderState(GuiGraphicsExtractor graphics) {
        Draw.begin(graphics);
        try {
            if (Draw.seen != null) Draw.seen.clear();
            float w = 440, h = 250, x = Math.round((Draw.width() - w) / 2), y = Math.round((Draw.height() - h) / 2);
            Background.panel(x, y, w, h, false);
            String title, text, icon;
            if (safe) {
                title = T.t("Started without our features");
                text = T.t("The game crashed last time, so Overgrove's features are off for this start. Your settings are kept.");
                icon = "shield";
            } else if (page == 0) {
                title = T.t("Open the menu");
                text = T.t("Press %s at any time to open Overgrove and turn features on or off.", Overgrove.MENU_KEY.getTranslatedKeyMessage().getString());
                icon = "info";
            } else if (page == 1) {
                title = T.t("Arrange your screen");
                text = T.t("Choose Edit HUD in the menu, then drag the pieces to where you want them.");
                icon = "edit";
            } else {
                title = T.t("Pick your colors");
                text = T.t("The Themes page in the menu changes the colors and what is behind the menu.");
                icon = "palette";
            }
            Draw.icon(icon, x + 28, y + 28, 32, Ui.theme.accent());
            Draw.mid(title, x + 28, y + 88, 22, true, Ui.theme.text());
            Draw.wrap(text, x + 28, y + 112, w - 56, 15, 4, Ui.theme.text());
            if (!safe) Draw.mid(T.t("%d of 3", page + 1), x + 28, y + h - 42, 13, false, Ui.theme.muted());
            button(first, safe ? T.t("Turn them on again") : page < 2 ? T.t("Next") : T.t("Done"), x + w - 28, y + h - 58, true);
            button(second, safe ? T.t("Keep them off") : T.t("Skip"), first[0] - 10, y + h - 58, false);
        } finally {
            Draw.end();
        }
    }

    private void button(float[] at, String label, float right, float y, boolean main) {
        float tw = Draw.width(label, 14, true), w = Math.max(96, (float) Math.ceil(tw) + 32), x = right - w;
        at[0] = x;
        at[1] = y;
        at[2] = w;
        at[3] = 32;
        boolean hover = in(at, Draw.mouseX(), Draw.mouseY());
        Draw.saw("button", label, x, y, w, 32, y + 16);
        Draw.saw("inner", label, x + (w - tw) / 2, y + 6, tw, 20, y + 16);
        Draw.box(x, y, w, 32, 12, main ? Ui.theme.accent() : hover ? Ui.theme.off() : Ui.theme.hover());
        Draw.mid(label, x + (w - tw) / 2, y + 16, 14, true, main ? Ui.theme.onAccent() : Ui.theme.text());
    }

    private static boolean in(float[] r, double x, double y) {
        return x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3];
    }

    private void forward() {
        if (safe) {
            Safe.resume();
            // a new title screen, so that our own one takes over again
            minecraft.gui.setScreen(new TitleScreen());
        } else if (page < 2) {
            page++;
        } else {
            onClose();
        }
    }

    @Override
    public boolean mouseClicked(MouseButtonEvent e, boolean again) {
        if (e.button() != InputConstants.MOUSE_BUTTON_LEFT) return false;
        double x = e.x() * Draw.guiScale() / Draw.u, y = e.y() * Draw.guiScale() / Draw.u;
        if (in(first, x, y)) forward();
        else if (in(second, x, y)) onClose();
        return true;
    }

    @Override
    public boolean keyPressed(KeyEvent e) {
        if (e.key() == InputConstants.KEY_RETURN) {
            forward();
            return true;
        }
        return super.keyPressed(e);
    }

    @Override
    public void onClose() {
        minecraft.gui.setScreen(back);
    }

    @Override
    public void removed() {
        if (!safe) {
            Features.put("tourSeen", "yes");
            Features.save();
        }
    }
}
