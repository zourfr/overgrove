package overgrove;

import com.mojang.blaze3d.platform.InputConstants;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.network.chat.Component;

/** Asks for a name; Enter adds the waypoint where the player stood. */
final class NewPoint extends Screen {
    private final Overgrove.Point point = new Overgrove.Point();
    private EditBox name;
    private String typed;

    NewPoint() {
        super(Component.literal("New waypoint"));
        var p = minecraft.player;
        point.x = p.getBlockX();
        point.y = p.getBlockY();
        point.z = p.getBlockZ();
        var list = Overgrove.here();
        int n = list == null ? 0 : list.size();
        point.color = n % Overgrove.COLORS.length;
        typed = "Waypoint " + (n + 1);
    }

    @Override
    protected void init() {
        name = new EditBox(Fonts.menu(), width / 2 - 90, height / 2 - 8, 180, 18, title);
        name.setMaxLength(32);
        name.setValue(typed);
        name.setResponder(s -> typed = s);
        addRenderableWidget(name);
        setInitialFocus(name);
    }

    @Override
    public boolean keyPressed(KeyEvent e) {
        if (e.key() == InputConstants.KEY_RETURN) {
            var list = Overgrove.here();
            if (list != null && list.size() < 200) {
                point.rename(typed.isBlank() ? "Waypoint" : typed);
                list.add(point);
                Overgrove.savePoints();
            }
            onClose();
            return true;
        }
        return super.keyPressed(e);
    }

    @Override
    public void extractBackground(GuiGraphicsExtractor g) {
        Ui.round(g, width / 2 - 100, height / 2 - 32, 200, 64, 5, Ui.theme.solid());
        g.text(Fonts.menu(), "New waypoint", width / 2 - 90, height / 2 - 24, Ui.theme.accent());
        g.text(Fonts.menu(), "Enter saves, Escape cancels", width / 2 - 90, height / 2 + 17, Ui.theme.muted());
    }

    @Override
    public boolean isPauseScreen() {
        return false;
    }
}
