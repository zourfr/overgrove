package overgrove;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.entity.EntityRenderer;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import net.minecraft.client.resources.DefaultPlayerSkin;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.Pose;
import org.joml.Quaternionf;
import org.joml.Vector3f;

/** The turning picture of the player in the panels of capes, hats, wings and emotes. */
final class Preview {
    static boolean wants(Features.F f) {
        return f.id.equals("capes") || f.id.equals("hats") || f.id.equals("wings") || f.id.equals("emotes");
    }

    /** Without a world there is no player to copy: a plain one with the account's default skin. */
    private static AvatarRenderState plain() {
        AvatarRenderState s = new AvatarRenderState();
        s.entityType = EntityTypes.PLAYER;
        s.skin = DefaultPlayerSkin.get(Cosmetics.local());
        s.showHat = s.showJacket = s.showLeftPants = s.showRightPants = s.showLeftSleeve = s.showRightSleeve = true;
        s.pose = Pose.STANDING;
        s.scale = s.ageScale = 1;
        s.boundingBoxWidth = 0.6f;
        s.boundingBoxHeight = 1.8f;
        s.eyeHeight = 1.62f;
        return s;
    }

    /** In gui units; the corners are those of the box it stands in. */
    @SuppressWarnings("unchecked")
    static boolean draw(GuiGraphicsExtractor g, Features.F f, int x0, int y0, int x1, int y1) {
        Cosmetics.previewing = f.id;
        if (f.id.equals("emotes")) Emotes.shown = java.util.Arrays.asList(Emotes.IDS).indexOf(Extras.choice(f, "emote", Emotes.IDS));
        try {
            Minecraft mc = Minecraft.getInstance();
            AvatarRenderState s;
            if (mc.player != null && mc.level != null) {
                var renderer = (EntityRenderer<net.minecraft.world.entity.Entity, ?>) (Object) mc.getEntityRenderDispatcher().getRenderer(mc.player);
                s = (AvatarRenderState) renderer.createRenderState((net.minecraft.world.entity.Entity) mc.player, 1);
                s.shadowPieces.clear();
                s.outlineColor = 0;
                s.nameTag = null;
                s.isCrouching = s.isVisuallySwimming = s.isFallFlying = s.isPassenger = false;
                s.swimAmount = 0;
                s.pose = Pose.STANDING;
            } else {
                s = plain();
            }
            s.id = Cosmetics.PREVIEW;
            s.lightCoords = 0xF000F0;
            s.xRot = s.yRot = 0;
            s.walkAnimationSpeed = 0;
            float seconds = System.nanoTime() / 1e9f % 3600;
            s.ageInTicks = seconds * 20;
            // cosmetics turn all the way round, back first; an emote only sways, seen from the front
            s.bodyRot = f.id.equals("emotes") ? 180 + (Ui.motion() ? 25 * (float) Math.sin(seconds) : 20)
                : f.id.equals("hats") ? 180 + (Ui.motion() ? seconds * 45 % 360 : 25) : Ui.motion() ? seconds * 45 % 360 : 25;
            float size = (y1 - y0) / 2.5f;
            g.entity(s, size, new Vector3f(0, 1.01f, 0), new Quaternionf().rotateZ((float) Math.PI), new Quaternionf(), x0, y0, x1, y1);
            return true;
        } catch (Exception | LinkageError e) {
            System.err.println("[overgrove] preview: " + e);
            return false;
        }
    }
}
