package overgrove;

/** Snapping in the HUD editor, one axis at a time. */
final class Snap {
    static final int REACH = 5, GAP = 2;

    /**
     * @param others start and length of the other pieces on this axis
     * @return where the piece goes, and where to draw the guide line (-1 for none)
     */
    static int[] snap(int pos, int size, int screen, int[][] others) {
        int[] best = {pos, -1, REACH + 1};
        near(best, pos, 0, 0);
        near(best, pos, screen - size, screen - 1);
        near(best, pos, (screen - size) / 2, screen / 2);
        for (int[] o : others) {
            int start = o[0], end = o[0] + o[1];
            near(best, pos, start, start);
            near(best, pos, end - size, end - 1);
            near(best, pos, start + (o[1] - size) / 2, start + o[1] / 2);
            near(best, pos, end + GAP, end);
            near(best, pos, start - size - GAP, start - 1);
        }
        return new int[] {Math.clamp(best[0], 0, Math.max(0, screen - size)), best[1]};
    }

    private static void near(int[] best, int pos, int target, int guide) {
        int off = Math.abs(pos - target);
        if (off >= best[2]) return;
        best[0] = target;
        best[1] = guide;
        best[2] = off;
    }
}
