// Self-check of the pure logic. From client/ (PowerShell; GSON is any gson jar under %APPDATA%\Overgrove\libraries):
//   javac -d $env:TEMP\ogcheck -cp $env:GSON src\overgrove\Config.java src\overgrove\Rules.java src\overgrove\Snap.java src\overgrove\Palette.java src\overgrove\Places.java test\Check.java
//   java -ea -cp "$env:TEMP\ogcheck;$env:GSON" overgrove.Check
package overgrove;

import com.google.gson.*;
import java.util.*;

public final class Check {
    private static void readable(int panel) {
        assert Palette.ratio(Palette.INK, panel) >= 4.5 && Palette.ratio(Palette.SOFT, Palette.over(Palette.CARD, panel)) >= 4.5
            && Palette.ratio(Palette.INK, Palette.over(Palette.CHOSEN, panel)) >= 4.5 : Integer.toHexString(panel);
    }

    public static void main(String[] args) {
        boolean on = false;
        assert on = true;
        if (!on) throw new AssertionError("run with -ea");

        // on every background choice words can be read, over a white world and a black one, and on a white or black picture
        int veiledWhite = Palette.over(Palette.VEIL, 0xFFFFFFFF);
        for (int base : new int[] {0xFFFFFFFF, 0xFF000000, 0xFFFFFF00, 0xFF00FFFF, 0xFFFF00FF, 0xFF7A7A7A, 0xFF3A2440, 0xFFFFC0F5}) {
            for (float strength : new float[] {0.75f, 0.92f, 1}) {
                int color = Palette.dim(base, strength);
                for (int world : new int[] {veiledWhite, 0xFF000000}) readable(Palette.over(Math.round(strength * 255) << 24 | color & 0xFFFFFF, world));
            }
        }
        for (int world : new int[] {veiledWhite, 0xFF000000}) readable(Palette.over(0x99000000 | Palette.NEUTRAL & 0xFFFFFF, world));
        for (int dot : new int[] {0xFFFFFFFF, 0xFF000000}) readable(Palette.over(0xC7000000 | Palette.NEUTRAL & 0xFFFFFF, dot));

        // every text colour can be read on every surface it is put on
        for (int[] t : Palette.COLORS) {
            for (int under : new int[] {t[2], t[3], t[4], t[5]}) assert Palette.ratio(t[7], under) >= 4.5 && Palette.ratio(t[8], under) >= 4.5 : Integer.toHexString(under);
            assert Palette.ratio(t[1], t[0]) >= 4.5 : "on accent";
            assert Palette.ratio(t[0], t[3]) >= 4.5 : "accent on panel";
        }

        for (int accent : new int[] {0xFFFFC0F5, 0xFF8FD3FF, 0xFF9BE28F, 0xFFFFC27A, 0xFFC7B2FF, 0xFFFF9A9A, 0xFF7FE0CE, 0xFFF5E27A, 0xFF1B0F40, 0xFFF4FFF0}) {
            assert Palette.ratio(Palette.on(accent), accent) >= 4.5 : Integer.toHexString(accent);
            int seen = Palette.readable(accent, 0xFF1B2236);
            assert Palette.ratio(seen, 0xFF1B2236) >= 3 && Palette.ratio(Palette.on(seen), seen) >= 4.5 : Integer.toHexString(accent);
        }

        // no screen piece lies on another or on what Minecraft draws, with all of them on and with every preset
        String[] all = {"fps", "coords", "keys", "direction", "cps", "ping", "armor", "potions", "item-counter", "saturation", "clock", "memory", "packs", "friends"};
        float[][] corners = {{0, 0}, {0, 0.09f}, {1, 1}, {0.5f, 0.1f}, {0, 0.17f}, {0, 0.25f}, {1, 0.6f}, {1, 0.22f}, {0, 1}, {0.13f, 1}, {0, 0.36f}, {0, 0.5f}, {0, 0.6f}, {1, 0}};
        var sets = new java.util.ArrayList<Places.Preset>(java.util.List.of(Places.PRESETS));
        sets.add(new Places.Preset("all", all, corners));
        for (int[] screen : new int[][] {{427, 240}, {640, 360}, {854, 480}, {960, 540}, {1280, 720}, {1920, 1080}}) {
            for (Places.Preset p : sets) {
                var taken = Places.blocked(screen[0], screen[1]);
                for (int i = 0; i < p.ids().length; i++) {
                    int[] size = Places.usual(p.ids()[i]), at = Places.find(screen[0], screen[1], 4, taken, size[0], size[1], p.at()[i][0], p.at()[i][1]);
                    assert !Places.over(taken, at[0], at[1], size[0], size[1]) : p.name() + " " + p.ids()[i] + " " + screen[0] + "x" + screen[1];
                    assert at[0] >= 4 && at[1] >= 4 && at[0] + size[0] <= screen[0] - 4 && at[1] + size[1] <= screen[1] - 4 : p.name() + " " + p.ids()[i];
                    taken.add(new int[] {at[0], at[1], size[0], size[1]});
                }
            }
        }

        var old = com.google.gson.JsonParser.parseString("{\"features\":{\"time-weather\":{\"on\":true}},\"profiles\":{\"a\":{\"features\":{\"time-weather\":{\"on\":false}}}}}").getAsJsonObject();
        new Config(old);
        assert old.getAsJsonObject("features").has("time") && old.getAsJsonObject("profiles").getAsJsonObject("a").getAsJsonObject("features").has("time");

        Config c = new Config(JsonParser.parseString("{\"FPS\":{\"on\":false,\"x\":0.5,\"y\":0.25},\"mine\":7}").getAsJsonObject());
        assert c.root.get("version").getAsInt() == 2 && c.root.get("mine").getAsInt() == 7 && !c.root.has("FPS");
        assert !c.get(null, "fps", "on").getAsBoolean() && c.get(null, "fps", "x").getAsFloat() == 0.5f;
        assert Config.migrate(c.root.deepCopy()).equals(c.root) : "moving over twice changes nothing";
        assert Config.migrate(null).has("features");

        c.addProfile("pvp", null);
        c.set("pvp", "fps", "on", new JsonPrimitive(true));
        c.assign("example.net", "pvp");
        assert "pvp".equals(c.profileFor("play.example.net")) && c.profileFor("notexample.net") == null && c.profileFor(null) == null;
        assert c.get("pvp", "fps", "on").getAsBoolean() && !c.get(null, "fps", "on").getAsBoolean();
        c.assign("example.net", null);
        assert c.profileFor("example.net") == null;
        c.allow("a.net", "minimap", true);
        assert c.allowed("a.net", "minimap") && !c.allowed("b.net", "minimap");
        c.allow("a.net", "minimap", false);
        assert !c.allowed("a.net", "minimap");

        List<Rules.Entry> rules = Rules.parse(JsonParser.parseString("{\"servers\":[{\"address\":\"hypixel.net\",\"off\":[\"minimap\"]},{\"bad\":1}]}").getAsJsonObject());
        assert rules.size() == 1;
        assert Rules.host("MC.Hypixel.net.:25565").equals("mc.hypixel.net") && Rules.host("::1").equals("::1") && Rules.host("[::1]:25565").equals("::1");
        assert Rules.find(rules, "mc.hypixel.net", null).off().contains("minimap") && Rules.find(rules, "myhypixel.net", null) == null;
        assert Rules.careful(true, "a.net", null, false) && !Rules.careful(true, "a.net", null, true);
        assert !Rules.careful(true, null, null, false) && !Rules.careful(false, "a.net", null, false);

        int[][] none = {};
        assert Snap.snap(3, 20, 200, none)[0] == 0 && Snap.snap(178, 20, 200, none)[0] == 180 && Snap.snap(88, 20, 200, none)[0] == 90;
        assert Snap.snap(40, 20, 200, none)[1] == -1;
        assert Snap.snap(63, 20, 200, new int[][] {{40, 20}})[0] == 62 : "sits beside another piece";
        assert Snap.snap(-9, 20, 200, none)[0] == 0;
        System.out.println("all checks passed");
    }
}
