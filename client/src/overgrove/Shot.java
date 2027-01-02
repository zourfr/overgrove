package overgrove;

import com.mojang.blaze3d.Blaze3D;
import java.io.File;
import java.nio.file.Files;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.util.Util;

/** The small card after a screenshot: open, copy or delete it. It can be clicked whenever the mouse is free. */
public final class Shot {
    private static final long SHOWN = 10_000_000_000L;
    private static volatile File file;
    private static volatile long since;
    private static boolean asking, copied;
    /** Where the card and its three buttons were last drawn, in screen units. */
    private static int x, y;
    private static final int W = 168, H = 44;
    private static final int[] AT = {6, 48, 90, 162};

    /** Called on the game's saving thread, after the file was written. */
    public static void taken(File written) {
        if (!Extras.screenshots || !written.isFile()) return;
        file = written;
        since = System.nanoTime();
        asking = copied = false;
    }

    public static void draw(GuiGraphicsExtractor g) {
        File f = file;
        if (f == null) return;
        if (!Extras.screenshots || System.nanoTime() - since > SHOWN) {
            file = null;
            return;
        }
        Minecraft mc = Minecraft.getInstance();
        x = g.guiWidth() - W - 4;
        y = g.guiHeight() - H - 40;
        var font = Fonts.hud(1);
        Ui.round(g, x, y, W, H, 5, Ui.alpha(Ui.theme.panel(), 0.94f));
        g.text(font, mc.gui.screen() == null ? T.t("Saved. Open chat to click.") : T.t("Screenshot saved"), x + 8, y + 7, Ui.theme.text());
        String[] labels = {copied ? T.t("Copied") : T.t("Copy"), T.t("Open"), asking ? T.t("Really delete?") : T.t("Delete")};
        int[] order = {1, 0, 2};
        for (int i = 0; i < 3; i++) {
            int left = x + AT[i], wide = AT[i + 1] - AT[i] - 4;
            Ui.round(g, left, y + 22, wide, 16, 3, i == 2 && asking ? Ui.theme.accent() : Ui.theme.hover());
            String s = labels[order[i]];
            g.text(font, s, left + (wide - font.width(s)) / 2, y + 26, i == 2 && asking ? Ui.theme.onAccent() : Ui.theme.text());
        }
    }

    /** A left click at a place in screen units; true when the card took it. */
    public static boolean click(double mx, double my) {
        File f = file;
        if (f == null || mx < x || mx >= x + W || my < y || my >= y + H) return false;
        since = System.nanoTime();
        if (my < y + 22 || my >= y + 38) return true;
        try {
            if (mx >= x + AT[2]) {
                if (!asking) {
                    asking = true;
                    return true;
                }
                Files.deleteIfExists(f.toPath());
                file = null;
                return true;
            }
            asking = false;
            if (mx < x + AT[1]) {
                Blaze3D.openPath(f.toPath().toAbsolutePath());
            } else if (mx < x + AT[2]) {
                copy(f);
                copied = true;
            }
        } catch (Exception e) {
            System.err.println("[overgrove] screenshot: " + e);
        }
        return true;
    }

    /** Java cannot put a picture on the clipboard here (it runs headless), so Windows does it; elsewhere the path is copied. */
    private static void copy(File f) throws Exception {
        if (Util.getPlatform() != Util.OS.WINDOWS) {
            Minecraft.getInstance().keyboardHandler.setClipboard(f.getAbsolutePath());
            return;
        }
        var run = new ProcessBuilder("powershell", "-NoProfile", "-STA", "-Command",
            "Add-Type -A System.Windows.Forms,System.Drawing; $i = [Drawing.Image]::FromFile($env:OG_SHOT); [Windows.Forms.Clipboard]::SetImage($i); $i.Dispose()");
        // the path goes in as a variable, never as part of the command
        run.environment().put("OG_SHOT", f.getAbsolutePath());
        run.redirectOutput(ProcessBuilder.Redirect.DISCARD).redirectError(ProcessBuilder.Redirect.DISCARD).start();
    }
}
