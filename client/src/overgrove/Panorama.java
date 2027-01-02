package overgrove;

import com.mojang.blaze3d.platform.NativeImage;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;

/** Changes Minecraft's own panorama: how fast it turns, where it looks, how dark and sharp it is, or the player's picture in its place. */
public final class Panorama {
    private static final Features.F feature = Features.get("panorama");
    static final String[] IDS = {"minecraft", "picture"};
    private static Still picture;
    private static boolean loading, tried;
    private static float turned;
    private static long last;
    static String message;

    static boolean blurred() {
        return feature.on && Features.flag(feature, "blur", false);
    }

    private static Path copy() {
        return Minecraft.getInstance().gameDirectory.toPath().resolve("config").resolve("overgrove-panorama.png");
    }

    static void choose() {
        Background.choose(path -> load(path, true), why -> message = why);
    }

    /** Away from the render thread; a chosen picture is also copied, smaller, into our config folder. */
    private static void load(Path from, boolean chosen) {
        if (loading) return;
        loading = tried = true;
        Thread.ofPlatform().daemon().name("overgrove panorama").start(() -> {
            NativeImage read = null;
            try {
                read = Background.decode(Files.readAllBytes(from));
                if (chosen) {
                    Files.createDirectories(copy().getParent());
                    read.writeToFile(copy());
                }
            } catch (Exception | LinkageError | OutOfMemoryError e) {
                System.err.println("[overgrove] the panorama picture could not be read: " + e);
                if (read != null) read.close();
                read = null;
            }
            NativeImage image = read;
            Minecraft.getInstance().execute(() -> {
                loading = false;
                message = image != null ? null : chosen ? T.t("That file is not a PNG or JPG picture we can read.") : T.t("Choose a picture first. Until then Minecraft's is shown.");
                if (image == null) return;
                try (image) {
                    if (picture != null) picture.close();
                    picture = new Still(image, false);
                }
                if (chosen) Features.set(feature, "source", "picture");
            });
        });
    }

    /** Before Minecraft draws its panorama; true when the player's picture was drawn instead. */
    public static boolean before(GuiGraphicsExtractor g) {
        if (!feature.on) return false;
        long now = System.nanoTime();
        // Minecraft's own speed is two degrees a second
        if (Ui.motion()) turned = (turned + Math.min(0.1f, (now - last) / 1e9f) * 2 * Features.number(feature, "speed", 1, 0, 4)) % 360;
        last = now;
        float at = turned + Features.number(feature, "view", 0, 0, 360);
        if (Extras.choice(feature, "source", IDS).equals("picture")) {
            if (picture == null && !tried) load(copy(), false);
            if (picture != null) {
                float side = 0.5f + 0.5f * (float) Math.sin(Math.toRadians(at));
                int w = Math.round(g.guiWidth() * Draw.guiScale()), h = Math.round(g.guiHeight() * Draw.guiScale());
                picture.draw(g, 0, 0, w, h, 0, 0, side, 0.5f, 1.15f, 0xFFFFFFFF);
                return true;
            }
        }
        ((overgrove.mixin.PanoramaAccessor) Minecraft.getInstance().gameRenderer.panorama()).overgrove$spin(at % 360);
        return false;
    }

    public static void after(Screen s, GuiGraphicsExtractor g) {
        if (!feature.on) return;
        float dim = Features.number(feature, "dim", 0, 0, 0.8f);
        if (dim > 0) g.fill(0, 0, g.guiWidth(), g.guiHeight(), Math.round(dim * 255) << 24);
        // what shares a layer with the blur is drawn after it and would stay sharp
        g.nextStratum();
        // one blur a frame is all the game allows: other screens blur by themselves, and our title screen does it with its panel
        if (blurred() && s instanceof TitleScreen && !Menus.owns(s)) g.blurBeforeThisStratum();
    }
}
