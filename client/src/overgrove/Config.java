package overgrove;

import com.google.gson.*;
import java.util.*;

/*
 * config/overgrove-client.json, shared with the launcher. Unknown keys are kept.
 * {"version":2, "theme":"grove", "menu":{"w":0.94,"h":0.92},
 *  "features":{"fps":{"on":true,"x":0.01,"y":0.01,"size":1,"back":true,"opacity":0.56,"color":"#F2F0F4","shadow":true}},
 *  "profiles":{"Name":{"servers":["hypixel.net"],"features":{...}}},
 *  "servers":{"mc.example.net":{"allow":["minimap"]}}}
 * features.<id> is the default profile; x and y are shares of the free room; no "color" means the theme's.
 * A profile falls back to the default one for anything it does not say. Which ids exist: features.json.
 */
final class Config {
    private static final String[][] OLD = {{"FPS", "fps"}, {"Keys", "keys"}, {"Coordinates", "coords"}, {"Zoom", "zoom"}, {"Waypoints", "waypoints"}, {"Friends", "friends"}};
    JsonObject root;

    /** What was saved under a feature's earlier name carries over to its new one. */
    private static void renamed(JsonObject root, String old, String now) {
        List<JsonElement> places = new java.util.ArrayList<>();
        places.add(root.get("features"));
        if (root.get("profiles") instanceof JsonObject all) for (var p : all.entrySet()) if (p.getValue() instanceof JsonObject o) places.add(o.get("features"));
        for (JsonElement at : places) {
            if (at instanceof JsonObject o && o.has(old) && !o.has(now)) o.add(now, o.remove(old));
        }
    }

    Config(JsonObject o) {
        root = migrate(o);
    }

    /** The object under this key, made (or replaced, if it is something else) when missing. */
    static JsonObject object(JsonObject o, String key) {
        if (o.get(key) instanceof JsonObject found) return found;
        JsonObject made = new JsonObject();
        o.add(key, made);
        return made;
    }

    static JsonObject migrate(JsonObject o) {
        if (o == null) o = new JsonObject();
        renamed(o, "time-weather", "time");
        JsonObject features = object(o, "features");
        for (String[] old : OLD) {
            if (!(o.get(old[0]) instanceof JsonObject from)) continue;
            JsonObject to = object(features, old[1]);
            for (var e : from.entrySet()) if (!to.has(e.getKey())) to.add(e.getKey(), e.getValue());
            o.remove(old[0]);
        }
        o.addProperty("version", 2);
        return o;
    }

    private static JsonElement look(JsonElement from, String... path) {
        for (String key : path) {
            if (!(from instanceof JsonObject o)) return null;
            from = o.get(key);
        }
        return from;
    }

    /** What a profile says about a feature; profile null is the default one. */
    JsonElement get(String profile, String id, String key) {
        JsonElement v = profile == null ? null : look(root, "profiles", profile, "features", id, key);
        return v != null ? v : look(root, "features", id, key);
    }

    void set(String profile, String id, String key, JsonElement value) {
        JsonObject base = profile == null ? root : object(object(root, "profiles"), profile);
        object(object(base, "features"), id).add(key, value);
    }

    /** Whether this profile itself says something here. */
    boolean has(String profile, String id, String key) {
        return (profile == null ? look(root, "features", id, key) : look(root, "profiles", profile, "features", id, key)) != null;
    }

    void remove(String profile, String id, String key) {
        JsonElement f = profile == null ? look(root, "features", id) : look(root, "profiles", profile, "features", id);
        if (f instanceof JsonObject o) o.remove(key);
    }

    void reset(String profile, String id) {
        JsonElement f = profile == null ? look(root, "features") : look(root, "profiles", profile, "features");
        if (!(f instanceof JsonObject o) || !(o.get(id) instanceof JsonObject mine)) return;
        // on or off stays as it is; only place and style go back
        for (String key : new String[] {"x", "y", "size", "back", "opacity", "color", "shadow"}) mine.remove(key);
    }

    List<String> profiles() {
        return root.get("profiles") instanceof JsonObject o ? new ArrayList<>(o.keySet()) : List.of();
    }

    static List<String> strings(JsonElement e) {
        List<String> list = new ArrayList<>();
        if (e instanceof JsonArray a) for (JsonElement s : a) if (s.isJsonPrimitive()) list.add(s.getAsString());
        return list;
    }

    List<String> servers(String profile) {
        return strings(look(root, "profiles", profile, "servers"));
    }

    /** The profile for a server: the one with the longest matching address, else null (the default). */
    String profileFor(String host) {
        String best = null;
        int length = 0;
        if (host != null) for (String name : profiles()) {
            for (String s : servers(name)) {
                String suffix = Rules.host(s);
                if (suffix.length() > length && Rules.matches(host, suffix)) {
                    best = name;
                    length = suffix.length();
                }
            }
        }
        return best;
    }

    void addProfile(String name, String from) {
        JsonObject source = from == null ? object(root, "features") : object(object(object(root, "profiles"), from), "features");
        object(object(root, "profiles"), name).add("features", source.deepCopy());
    }

    void removeProfile(String name) {
        object(root, "profiles").remove(name);
    }

    /** Gives a server to one profile and takes it from the others; null leaves it to the default. */
    void assign(String host, String profile) {
        for (String name : profiles()) {
            JsonArray keep = new JsonArray();
            for (String s : servers(name)) if (!Rules.host(s).equals(host)) keep.add(s);
            if (name.equals(profile)) keep.add(host);
            object(object(root, "profiles"), name).add("servers", keep);
        }
    }

    boolean allowed(String host, String id) {
        return host != null && strings(look(root, "servers", host, "allow")).contains(id);
    }

    void allow(String host, String id, boolean yes) {
        JsonObject server = object(object(root, "servers"), host);
        JsonArray keep = new JsonArray();
        for (String s : strings(server.get("allow"))) if (!s.equals(id)) keep.add(s);
        if (yes) keep.add(id);
        server.add("allow", keep);
    }
}
