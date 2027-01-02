package overgrove;

import com.mojang.blaze3d.platform.InputConstants;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

/** The small round chooser: click an emote or press its number. */
final class EmoteWheel extends Screen {
    private static final float R = 190, RING = 133, W = 96, H = 38;

    EmoteWheel() {
        super(Component.literal("Emotes"));
    }

    private static float cx(int i) {
        return Draw.width() / 2f + RING * (float) Math.sin(i * Math.PI / 4);
    }

    private static float cy(int i) {
        return Draw.height() / 2f - RING * (float) Math.cos(i * Math.PI / 4);
    }

    /** The emote under this spot, in our units, or -1. */
    private static int at(double mx, double my) {
        for (int i = 0; i < Emotes.IDS.length; i++) if (Math.abs(mx - cx(i)) <= W / 2 && Math.abs(my - cy(i)) <= H / 2) return i;
        return -1;
    }

    @Override
    public void extractBackground(GuiGraphicsExtractor g) {}

    @Override
    public void extractRenderState(GuiGraphicsExtractor g) {
        Draw.scene = false;
        Draw.begin(g);
        try {
            float x = Draw.width() / 2f, y = Draw.height() / 2f;
            Draw.shadow(x - R, y - R, R * 2, R * 2, R);
            Draw.box(x - R, y - R, R * 2, R * 2, R, Ui.alpha(Ui.theme.solid(), 0.82f));
            int over = at(Draw.mouseX(), Draw.mouseY());
            for (int i = 0; i < Emotes.IDS.length; i++) {
                boolean on = i == over;
                Draw.box(cx(i) - W / 2, cy(i) - H / 2, W, H, H / 2, on ? Ui.theme.accent() : Ui.theme.sunk());
                Draw.centred(T.t(Emotes.NAMES[i]), cx(i) - W / 2, cy(i) - 9.6f, W, 14, on, on ? Ui.theme.onAccent() : Ui.theme.text());
            }
            Draw.centred(T.t("Emotes"), x - 70, y - 20, 140, 18, true, Ui.theme.text());
            Draw.centred(T.t("1-8 or click"), x - 70, y + 8, 140, 12.5f, false, Ui.theme.muted());
        } finally {
            Draw.end();
        }
    }

    private void choose(int emote) {
        onClose();
        Emotes.play(emote);
    }

    @Override
    public boolean mouseClicked(MouseButtonEvent e, boolean again) {
        Draw.measure();
        int i = at(e.x() * Draw.guiScale() / Draw.u, e.y() * Draw.guiScale() / Draw.u);
        if (i >= 0) choose(i);
        else onClose();
        return true;
    }

    @Override
    public boolean keyPressed(KeyEvent e) {
        int n = e.key() - InputConstants.KEY_1;
        if (n >= 0 && n < Emotes.IDS.length) {
            choose(n);
            return true;
        }
        if (Overgrove.EMOTE_KEY.matches(e)) {
            onClose();
            return true;
        }
        return super.keyPressed(e);
    }

    @Override
    public boolean isPauseScreen() {
        return false;
    }
}
