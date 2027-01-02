package overgrove;

import com.google.gson.*;
import java.util.*;

/** What servers do not allow. The list: {"servers":[{"address":"hypixel.net","off":["minimap"],"why":"..."}]} */
final class Rules {
    record Entry(String address, String brand, Set<String> off, String why) {}

    /** "Mc.Example.net.:25565" becomes "mc.example.net". */
    static String host(String ip) {
        if (ip == null) return "";
        String s = ip.trim().toLowerCase(Locale.ROOT);
        if (s.startsWith("[")) return s.substring(1, Math.max(1, s.indexOf(']')));
        int colon = s.indexOf(':');
        // more than one colon is a bare IPv6 address, which has no port
        if (colon >= 0 && colon == s.lastIndexOf(':')) s = s.substring(0, colon);
        while (s.endsWith(".")) s = s.substring(0, s.length() - 1);
        return s;
    }

    static boolean matches(String host, String suffix) {
        return !suffix.isEmpty() && (host.equals(suffix) || host.endsWith("." + suffix));
    }

    static List<Entry> parse(JsonObject o) {
        List<Entry> list = new ArrayList<>();
        for (JsonElement e : o.getAsJsonArray("servers")) {
            try {
                JsonObject s = e.getAsJsonObject();
                JsonElement why = s.get("why");
                JsonElement address = s.get("address"), brand = s.get("brand");
                if (address == null && brand == null) continue;
                list.add(new Entry(address == null ? "" : host(address.getAsString()), brand == null ? "" : brand.getAsString().toLowerCase(Locale.ROOT), new HashSet<>(Config.strings(s.get("off"))), why == null ? "" : why.getAsString()));
            } catch (Exception broken) {
                // one broken server does not lose the others
            }
        }
        return list;
    }

    /** The entries that cover this server, joined into one, or null when it is not listed. */
    static Entry find(List<Entry> list, String host, String brand) {
        String named = brand == null ? "" : brand.toLowerCase(Locale.ROOT);
        Entry found = null;
        for (Entry e : list) {
            if (!matches(host, e.address()) && (e.brand().isEmpty() || !named.contains(e.brand()))) continue;
            if (found == null) found = new Entry(e.address(), e.brand(), new HashSet<>(e.off()), e.why());
            else found.off().addAll(e.off());
        }
        return found;
    }

    /** Whether the view may be moved behind or in front of the player: not where looking around is forbidden. */
    static boolean view(Entry listed) {
        return listed == null || !listed.off().contains("freelook");
    }

    /** Whether something careful has to stay off: only on servers the list says nothing about. */
    static boolean careful(boolean careful, String host, Entry listed, boolean allowedHere) {
        return careful && host != null && listed == null && !allowedHere;
    }
}
