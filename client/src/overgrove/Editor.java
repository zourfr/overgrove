package overgrove;

import com.google.gson.JsonObject;
import com.mojang.blaze3d.platform.InputConstants;
import java.util.*;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

/** Drag pieces to place them; they snap to the edges, the middle and each other. */
final class Editor extends Screen {
    // shared with the menu, so that a changed setting can be taken back too
    static final Deque<JsonObject> undo = new ArrayDeque<>(), redo = new ArrayDeque<>();
    private Features.F chosen;
    private boolean dragging, sizing, moved;
    private double grabX, grabY;
    private int guideX = -1, guideY = -1;

    Editor() {
        super(Component.literal("HUD editor"));
        Features.reload();
    }

    private static boolean in(double mx, double my, float x, float y, float w, float h) {
        return mx >= x && mx < x + w && my >= y && my < y + h;
    }

    private static boolean there(Features.F f) {
        return f.on && Hud.piece(f).w > 0;
    }

    static void keep() {
        undo.push(Features.config.root.deepCopy());
        if (undo.size() > 50) undo.removeLast();
        redo.clear();
    }

    static void back(Deque<JsonObject> from, Deque<JsonObject> to) {
        if (from.isEmpty()) return;
        to.push(Features.config.root.deepCopy());
        Features.config.root = from.pop();
        Features.touched();
    }

    private void reset(boolean all) {
        keep();
        for (Features.F f : Hud.shown) if (all || f == chosen) Features.config.reset(f.global ? null : Features.profile, f.id);
        Features.touched();
    }

    private void resize(float to) {
        Features.set(chosen, "size", Math.round(Math.clamp(to, 0.5f, 3) * 20) / 20.0);
    }

    // the bar floats at the bottom, in our own units: x of each button, then its width
    private static final String[] ICONS = {"undo", "redo", "reset", "options"};
    private static final String[] NAMES = {"Undo", "Redo", "Reset one", "Settings", "Reset all", "Done"};
    private final float[][] bar = new float[6][2];
    private float barX, barY, barW;

    private void measureBar() {
        Draw.measure();
        float x = 0;
        for (int i = 0; i < 6; i++) {
            bar[i][0] = x;
            bar[i][1] = i < 4 ? 40 : i == 4 ? Draw.width(T.t("Reset all"), 14, false) + 28 : Draw.width(T.t("Done"), 14, true) + 48;
            x += bar[i][1] + 4;
        }
        barW = x - 4 + 16 + 36;
        barX = (Draw.width() - barW) / 2;
        barY = 64;
    }

    private int button(double x, double y) {
        for (int i = 0; i < 6; i++) if (in(x, y, barX + 44 + bar[i][0], barY + 4, bar[i][1], 40)) return i;
        return -1;
    }

    @Override
    public void extractBackground(GuiGraphicsExtractor g) {
        g.fill(0, 0, width, height, 0x50000000);
    }

    @Override
    public void extractRenderState(GuiGraphicsExtractor g) {
        Hud.draw(g, minecraft, true);
        Draw.begin(g);
        try {
            picture(g);
        } finally {
            Draw.end();
        }
    }

    /** The piece under the mouse. */
    private Features.F under() {
        float s = Draw.guiScale() / Draw.u;
        for (int i = Hud.shown.length - 1; i >= 0; i--) {
            Features.F f = Hud.shown[i];
            if (there(f) && in(Draw.mouseX(), Draw.mouseY(), Hud.x(f, width) * s, Hud.y(f, height) * s, Hud.width(f) * s, Hud.height(f) * s)) return f;
        }
        return null;
    }

    /** Whether a box in our units covers no piece. */
    private boolean free(float x, float y, float w, float h) {
        float s = Draw.guiScale() / Draw.u;
        for (Features.F f : Hud.shown) {
            if (there(f) && x < (Hud.x(f, width) + Hud.width(f)) * s && Hud.x(f, width) * s < x + w && y < (Hud.y(f, height) + Hud.height(f)) * s && Hud.y(f, height) * s < y + h) return false;
        }
        return true;
    }

    private void picture(GuiGraphicsExtractor g) {
        if (Draw.seen != null) Draw.seen.clear();
        float s = Draw.guiScale();
        int w = Math.round(width * s), h = Math.round(height * s);
        for (Features.F f : Hud.shown) {
            if (!there(f)) continue;
            g.outline(Math.round(Hud.x(f, width) * s) - 1, Math.round(Hud.y(f, height) * s) - 1, Math.round(Hud.width(f) * s) + 2, Math.round(Hud.height(f) * s) + 2,
                f == chosen ? Ui.theme.accent() : f == under() ? 0xD0FFFFFF : 0x33FFFFFF);
        }
        // one real pixel wide
        if (guideX >= 0) g.fill(Math.round(guideX * s), 0, Math.round(guideX * s) + 1, h, Ui.theme.accent());
        if (guideY >= 0) g.fill(0, Math.round(guideY * s), w, Math.round(guideY * s) + 1, Ui.theme.accent());
        measureBar();
        if (chosen != null && there(chosen)) {
            float x = Hud.x(chosen, width) * s / Draw.u, y = Hud.y(chosen, height) * s / Draw.u;
            float right = (Hud.x(chosen, width) + Hud.width(chosen)) * s / Draw.u, under = (Hud.y(chosen, height) + Hud.height(chosen)) * s / Draw.u;
            Draw.box(right - 6, under - 6, 12, 12, 6, Ui.theme.accent());
            String info = chosen.name + "  " + Math.round(chosen.size * 100) + "%   " + Math.round(chosen.x * 100) + ", " + Math.round(chosen.y * 100);
            float iw = Draw.width(info, 12.5f, false) + 20;
            // below the piece, else above, right or left of it: the first side that covers nothing
            float[][] sides = {{x, under + 10}, {x, y - 34}, {right + 10, y}, {x - iw - 10, y}};
            float ix = 4, iy = 4;
            for (int i = sides.length - 1; i >= 0; i--) {
                float tx = Math.clamp(sides[i][0], 4, Draw.width() - iw - 4), ty = Math.clamp(sides[i][1], 4, Draw.height() - 28);
                if (i == 0 || free(tx, ty, iw, 24)) {
                    ix = tx;
                    iy = ty;
                }
                if (i == 0 && !free(tx, ty, iw, 24)) {
                    for (float[] o : sides) {
                        float ox = Math.clamp(o[0], 4, Draw.width() - iw - 4), oy = Math.clamp(o[1], 4, Draw.height() - 28);
                        if (free(ox, oy, iw, 24)) {
                            ix = ox;
                            iy = oy;
                            break;
                        }
                    }
                }
            }
            Draw.box(ix, iy, iw, 24, 12, Ui.theme.solid());
            Draw.text(info, ix + 10, iy + 3, 14, false, Ui.theme.text());
        }
        if (dragging || sizing) return;
        Draw.shadow(barX, barY, barW, 48, 22);
        Draw.box(barX, barY, barW, 48, 22, Ui.theme.solid());
        Art.mark(g, Draw.px(barX + 14), Draw.px(barY + 12), Draw.px(24), Ui.theme.accent());
        int over = button(Draw.mouseX(), Draw.mouseY());
        for (int i = 0; i < 6; i++) {
            float x = barX + 44 + bar[i][0], bw = bar[i][1];
            boolean dim = i == 0 && undo.isEmpty() || i == 1 && redo.isEmpty() || i == 2 && chosen == null;
            if (i == 5) Draw.box(x, barY + 6, bw, 36, 18, Ui.theme.accent());
            else if (i == over && !dim) Draw.box(x, barY + 6, bw, 36, 12, Ui.theme.hover());
            if (i < 4) Draw.icon(ICONS[i], x + 10, barY + 14, 20, dim ? Ui.alpha(Ui.theme.muted(), 0.35f) : Ui.theme.text());
            else Draw.centred(T.t(NAMES[i]), x, barY + 15, bw, 14, true, i == 5 ? Ui.theme.onAccent() : Ui.theme.text());
        }
        String hint = over >= 0 && over < 4 ? T.t(NAMES[over]) : T.t("Drag to move. Wheel or corner: size. Shift: no snapping.");
        float hw = Draw.width(hint, 12.5f, false) + 24;
        Draw.box((Draw.width() - hw) / 2, barY + 56, hw, 24, 12, Ui.alpha(Ui.theme.solid(), 0.85f));
        Draw.centred(hint, 0, barY + 59, Draw.width(), 14, false, Ui.theme.muted());
    }

    @Override
    public boolean mouseClicked(MouseButtonEvent e, boolean again) {
        if (e.button() != InputConstants.MOUSE_BUTTON_LEFT) return false;
        double mx = e.x(), my = e.y();
        measureBar();
        int pressed = button(mx * Draw.guiScale() / Draw.u, my * Draw.guiScale() / Draw.u);
        if (pressed >= 0) {
            switch (pressed) {
                case 0 -> back(undo, redo);
                case 1 -> back(redo, undo);
                case 2 -> {
                    if (chosen != null) reset(false);
                }
                case 3 -> minecraft.gui.setScreen(chosen == null ? new Settings() : new Settings(chosen));
                case 4 -> reset(true);
                default -> onClose();
            }
            return true;
        }
        moved = false;
        if (chosen != null && there(chosen) && in(mx, my, Hud.x(chosen, width) + Hud.width(chosen) - 4, Hud.y(chosen, height) + Hud.height(chosen) - 4, 9, 9)) {
            sizing = true;
            return true;
        }
        chosen = null;
        for (int i = Hud.shown.length - 1; i >= 0; i--) {
            Features.F f = Hud.shown[i];
            if (there(f) && in(mx, my, Hud.x(f, width), Hud.y(f, height), Hud.width(f), Hud.height(f))) {
                chosen = f;
                dragging = true;
                grabX = mx - Hud.x(f, width);
                grabY = my - Hud.y(f, height);
                break;
            }
        }
        return true;
    }

    @Override
    public boolean mouseDragged(MouseButtonEvent e, double dx, double dy) {
        if (chosen == null || !(dragging || sizing)) return false;
        if (!moved) {
            keep();
            moved = true;
        }
        if (sizing) {
            Hud.Piece p = Hud.piece(chosen);
            float big = Features.bigText ? 1.25f : 1;
            resize((float) Math.max((e.x() - Hud.x(chosen, width)) / p.w, (e.y() - Hud.y(chosen, height)) / p.h) / big);
            return true;
        }
        int w = Hud.width(chosen), h = Hud.height(chosen);
        int x = (int) Math.round(e.x() - grabX) - Hud.MARGIN, y = (int) Math.round(e.y() - grabY) - Hud.MARGIN;
        int across0 = width - 2 * Hud.MARGIN, down0 = height - 2 * Hud.MARGIN;
        if (e.hasShiftDown()) {
            guideX = guideY = -1;
        } else {
            List<int[]> across = new ArrayList<>(), down = new ArrayList<>();
            for (Features.F f : Hud.shown) {
                if (f == chosen || !there(f)) continue;
                across.add(new int[] {Hud.x(f, width) - Hud.MARGIN, Hud.width(f)});
                down.add(new int[] {Hud.y(f, height) - Hud.MARGIN, Hud.height(f)});
            }
            int[] sx = Snap.snap(x, w, across0, across.toArray(int[][]::new)), sy = Snap.snap(y, h, down0, down.toArray(int[][]::new));
            x = sx[0];
            guideX = sx[1] < 0 ? -1 : sx[1] + Hud.MARGIN;
            y = sy[0];
            guideY = sy[1] < 0 ? -1 : sy[1] + Hud.MARGIN;
        }
        Features.set(chosen, "x", Math.clamp(x / (float) Math.max(1, across0 - w), 0, 1));
        Features.set(chosen, "y", Math.clamp(y / (float) Math.max(1, down0 - h), 0, 1));
        return true;
    }

    @Override
    public boolean mouseReleased(MouseButtonEvent e) {
        dragging = sizing = false;
        guideX = guideY = -1;
        return true;
    }

    @Override
    public boolean mouseScrolled(double x, double y, double sx, double sy) {
        if (chosen == null || sy == 0) return true;
        keep();
        resize(chosen.size + (float) Math.signum(sy) * 0.1f);
        return true;
    }

    @Override
    public boolean keyPressed(KeyEvent e) {
        if (e.hasControlDown() && e.key() == InputConstants.KEY_Z) {
            if (e.hasShiftDown()) back(redo, undo);
            else back(undo, redo);
            return true;
        }
        if (e.hasControlDown() && e.key() == InputConstants.KEY_Y) {
            back(redo, undo);
            return true;
        }
        if (e.isEscape()) {
            minecraft.gui.setScreen(new Settings());
            return true;
        }
        if (Overgrove.MENU_KEY.matches(e)) {
            onClose();
            return true;
        }
        return super.keyPressed(e);
    }

    @Override
    public void removed() {
        Features.save();
    }

    @Override
    public boolean isPauseScreen() {
        return false;
    }
}
