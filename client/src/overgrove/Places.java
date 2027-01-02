package overgrove;

import java.util.ArrayList;
import java.util.List;

/**
 * Where screen pieces go while the player has not put them anywhere: as near their own corner as they can, never over
 * each other or over what Minecraft draws. All in the units of the screen. Nothing of Minecraft is needed, so that
 * test/Check.java can try it at every window size.
 */
final class Places {
    static final int GAP = 4;

    /** Hotbar with hearts and hunger, chat, boss bar. Each is x, y, width, height. */
    static List<int[]> blocked(int sw, int sh) {
        List<int[]> b = new ArrayList<>();
        b.add(new int[] {sw / 2 - 91, sh - 52, 182, 52});
        int chat = Math.min(80, sh / 4);
        b.add(new int[] {0, sh - 40 - chat, Math.clamp(sw / 2 - 95, 60, 200), chat});
        b.add(new int[] {sw / 2 - 91, 0, 182, 19});
        return b;
    }

    /**
     * The free spot for a w by h box nearest to where it wants to be, (fx, fy) being fractions of the room there is.
     * Sideways counts for more, so that pieces of one corner stack above each other. Where nothing is free it stays put.
     */
    static int[] find(int sw, int sh, int margin, List<int[]> taken, int w, int h, float fx, float fy) {
        int maxX = Math.max(margin, sw - margin - w), maxY = Math.max(margin, sh - margin - h);
        int wantX = margin + Math.round(fx * (maxX - margin)), wantY = margin + Math.round(fy * (maxY - margin));
        List<Integer> xs = new ArrayList<>(), ys = new ArrayList<>();
        xs.add(wantX);
        xs.add(margin);
        xs.add(maxX);
        ys.add(wantY);
        ys.add(margin);
        ys.add(maxY);
        for (int[] r : taken) {
            xs.add(r[0] + r[2] + GAP);
            xs.add(r[0] - GAP - w);
            ys.add(r[1] + r[3] + GAP);
            ys.add(r[1] - GAP - h);
        }
        int[] best = {wantX, wantY};
        long least = Long.MAX_VALUE;
        for (int x : xs) {
            if (x < margin || x > maxX) continue;
            for (int y : ys) {
                if (y < margin || y > maxY) continue;
                long dx = x - wantX, dy = y - wantY, cost = 3 * dx * dx + dy * dy;
                if (cost >= least || over(taken, x, y, w, h)) continue;
                least = cost;
                best = new int[] {x, y};
            }
        }
        return best;
    }

    static boolean over(List<int[]> taken, int x, int y, int w, int h) {
        for (int[] r : taken) if (x < r[0] + r[2] && r[0] < x + w && y < r[1] + r[3] && r[1] < y + h) return true;
        return false;
    }

    /** A ready arrangement: which pieces, near which corner, and how large. */
    record Preset(String name, String[] ids, float[][] at) {}

    // x, y as fractions of the room, then the size
    static final Preset[] PRESETS = {
        new Preset("PvP", new String[] {"keys", "cps", "fps", "ping", "armor", "potions"},
            new float[][] {{0, 0.55f, 1}, {0, 0.25f, 1}, {0, 0, 1}, {0, 0.12f, 1}, {1, 0.62f, 1}, {1, 0, 1}}),
        new Preset("Survival", new String[] {"coords", "clock", "armor", "potions", "saturation", "direction"},
            new float[][] {{0, 0, 1}, {0, 0.15f, 1}, {1, 0.65f, 1}, {1, 0, 1}, {0.75f, 1, 1}, {0.5f, 0.1f, 1}}),
        new Preset("Building", new String[] {"coords", "direction", "item-counter", "fps"},
            new float[][] {{0, 0, 1}, {0.5f, 0.1f, 1}, {1, 1, 1}, {1, 0, 1}}),
        new Preset("Recording", new String[] {}, new float[][] {}),
        new Preset("Minimal", new String[] {"fps", "coords"}, new float[][] {{0, 0, 1}, {0, 0.1f, 1}})
    };

    /** About how large each piece is, for the small pictures and the check. */
    static int[] usual(String id) {
        return switch (id) {
            case "keys" -> new int[] {64, 70};
            case "minimap" -> new int[] {96, 110};
            case "direction" -> new int[] {160, 18};
            case "armor" -> new int[] {50, 74};
            case "potions" -> new int[] {112, 34};
            case "coords", "memory" -> new int[] {144, 14};
            case "clock" -> new int[] {72, 34};
            case "packs", "friends" -> new int[] {100, 24};
            case "music" -> new int[] {128, 14};
            case "item-counter" -> new int[] {40, 20};
            default -> new int[] {72, 14};
        };
    }
}
