package overgrove;

import java.io.File;
import java.nio.file.*;
import net.minecraft.client.Minecraft;

/** After a crash the next start runs once with our features off. */
final class Safe {
    private static boolean crashed = check();

    /** A crash report newer than the last start means that start ended in a crash; a killed or closed game leaves none. */
    private static boolean check() {
        try {
            Path mark = Overgrove.file("overgrove-started"), game = Minecraft.getInstance().gameDirectory.toPath();
            long last = Files.exists(mark) ? Long.parseLong(Files.readString(mark).trim()) : Long.MAX_VALUE;
            Files.createDirectories(mark.getParent());
            Files.writeString(mark, Long.toString(System.currentTimeMillis()));
            return newer(game.resolve("crash-reports").toFile(), "crash-", last) || newer(game.toFile(), "hs_err_pid", last);
        } catch (Exception e) {
            System.err.println("[overgrove] safe start: " + e);
            return false;
        }
    }

    private static boolean newer(File folder, String start, long since) {
        File[] files = folder.listFiles((d, name) -> name.startsWith(start));
        if (files != null) for (File f : files) if (f.lastModified() > since) return true;
        return false;
    }

    /** Whether this start runs with everything off; the player can have the feature itself switched off. */
    static boolean active() {
        return crashed && Features.flag(Features.get("safe-start"), "on", true);
    }

    /** Streamer mode and the nick hider stay as set: switching them off would show what the player hid. */
    static boolean holds(Features.F f) {
        return !f.id.equals("safe-start") && !f.id.equals("streamer") && !f.id.equals("nick-hider");
    }

    static void resume() {
        crashed = false;
        Features.refresh();
    }
}
