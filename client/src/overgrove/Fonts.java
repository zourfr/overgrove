package overgrove;

import com.mojang.blaze3d.font.GlyphProvider;
import com.mojang.blaze3d.font.TrueTypeGlyphProvider;
import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import net.minecraft.client.gui.font.FontOption;
import net.minecraft.client.gui.font.FontSet;
import net.minecraft.client.gui.font.GlyphStitcher;
import net.minecraft.client.gui.font.glyphs.BakedGlyph;
import net.minecraft.client.gui.font.providers.FreeTypeUtil;
import net.minecraft.util.RandomSource;
import org.lwjgl.PointerBuffer;
import org.lwjgl.system.MemoryStack;
import org.lwjgl.system.MemoryUtil;
import org.lwjgl.util.freetype.FT_Face;
import org.lwjgl.util.freetype.FreeType;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GlyphSource;
import net.minecraft.client.gui.font.glyphs.EffectGlyph;
import net.minecraft.network.chat.FontDescription;
import net.minecraft.resources.Identifier;
import com.mojang.blaze3d.font.GlyphInfo;
import com.mojang.blaze3d.font.UnbakedGlyph;
import it.unimi.dsi.fastutil.ints.IntSet;
import it.unimi.dsi.fastutil.ints.Int2ObjectOpenHashMap;
import net.minecraft.client.gui.font.TextRenderable;
import net.minecraft.network.chat.Style;
import org.lwjgl.CLongBuffer;
import overgrove.mixin.FontAccessor;

/** Inter for our own screens and screen pieces. Minecraft's menus and chat keep their font. */
public final class Fonts {
    private static boolean failed;

    private static void fail(Throwable why) {
        if (!failed) System.err.println("[overgrove] our font was switched off: " + why);
        failed = true;
    }

    static final int REGULAR = 0, MEDIUM = 1, SEMIBOLD = 2;
    /** Added to a weight: always Inter, for the logo's word and Mojang's line. */
    static final int FIXED = 4;

    private static final Map<Integer, Font> sized = new HashMap<>();
    /** Each file is read once and stays; the faces made from it point into it. */
    private static final Map<String, ByteBuffer> files = new HashMap<>();
    private static Boolean apple;
    /** A preview in our menu is drawn at this many pixels per unit of the piece; 0 when not. */
    static float preview;

    /** For our own screens: exactly this many pixels, drawn one dot for one pixel; units: the size in the layout. */
    static Font sized(int weight, float units, float pixels) {
        // SF Pro's Text cut is spaced openly for small print and looks gappy at menu sizes; Display has the tight spacing
        boolean large = units >= 13;
        float em = units >= 20 ? -0.02f : 0;
        Minecraft mc = Minecraft.getInstance();
        if (failed || (weight & FIXED) == 0 && choice().equals("minecraft")) return mc.font;
        int size = Math.clamp(Math.round(pixels), 7, 160), tight = (weight & FIXED) == 0 && apple() ? Math.round(-em * 100) : 0,
            key = (((size * 8 + weight) * 2 + (large ? 1 : 0)) * 2 + ((weight & FIXED) == 0 && apple() ? 1 : 0)) * 3 + tight;
        Font font = sized.get(key);
        if (font != null) return font;
        try {
            sized.put(key, font = load(file(weight, large), size, 1, Integer.toString(key), tight * -0.01f * size));
            return font;
        } catch (Exception | LinkageError e) {
            if (apple != Boolean.TRUE) {
                fail(e);
                return mc.font;
            }
            System.err.println("[overgrove] SF Pro is installed but could not be read, Inter is used instead: " + e);
            apple = false;
            sized.clear();
            return sized(weight, units, pixels);
        }
    }

    /** "auto" (as the launcher: SF Pro when it is installed, else Inter), "inter" or "minecraft". */
    private static String choice() {
        return Features.text("font", "auto");
    }

    private static Path installed(String name) {
        for (String[] at : new String[][] {{System.getenv("LOCALAPPDATA"), "Microsoft/Windows/Fonts"}, {System.getenv("WINDIR"), "Fonts"}}) {
            if (at[0] == null) continue;
            Path file = Path.of(at[0], at[1], name + ".otf");
            if (Files.isRegularFile(file)) return file;
        }
        return null;
    }

    /** Apple's font where the player has it. It is read where it lies, never copied and never shipped. */
    static boolean apple() {
        if (apple == null) {
            apple = !Boolean.getBoolean("og.inter");
            for (String name : new String[] {"Text-Regular", "Text-Medium", "Text-Semibold", "Display-Regular", "Display-Medium", "Display-Semibold"}) {
                if (apple && installed("SF-Pro-" + name) == null) apple = false;
            }
        }
        return apple && choice().equals("auto");
    }

    private static ByteBuffer file(int weight, boolean large) throws IOException {
        int w = weight & ~FIXED;
        boolean sf = (weight & FIXED) == 0 && apple();
        // Inter is shipped in two weights: medium is drawn with the heavier one, regular is too thin for a row
        String name = sf ? "SF-Pro-" + (large ? "Display-" : "Text-") + (w == REGULAR ? "Regular" : w == MEDIUM ? "Medium" : "Semibold")
            : "/assets/overgrove/font/inter-" + (w == REGULAR ? "regular" : "semibold") + ".ttf";
        ByteBuffer known = files.get(name);
        if (known != null) return known;
        byte[] bytes;
        if (sf) {
            Path path = installed(name);
            if (path == null) throw new IOException(name + " is gone");
            bytes = Files.readAllBytes(path);
        } else {
            try (InputStream in = Fonts.class.getResourceAsStream(name)) {
                if (in == null) throw new IOException(name + " is missing");
                bytes = in.readAllBytes();
            }
        }
        files.put(name, known = MemoryUtil.memAlloc(bytes.length).put(bytes).flip());
        return known;
    }

    /** size in the units the text is laid out in, over: how many pixels drawn for each of them. */
    private static Font load(ByteBuffer buffer, int size, float over, String key, float track) {
        Minecraft mc = Minecraft.getInstance();
        FT_Face face;
        synchronized (FreeTypeUtil.LIBRARY_LOCK) {
            try (MemoryStack stack = MemoryStack.stackPush()) {
                PointerBuffer at = stack.mallocPointer(1);
                FreeTypeUtil.assertError(FreeType.FT_New_Memory_Face(FreeTypeUtil.getLibrary(), buffer, 0, at), "our font");
                face = FT_Face.create(at.get());
            }
            FreeType.FT_Select_Charmap(face, FreeType.FT_ENCODING_UNICODE);
        }
        // the provider owns the buffer and the face from here on
        var letters = new TrueTypeGlyphProvider(buffer, face, size, over, 0, 0, "");
        var has = letters.getSupportedGlyphs();
        // Minecraft loads every glyph a provider names while the set is made, thousands of them and long enough to see;
        // naming only the space leaves each letter to be loaded when it is first drawn
        GlyphSource ours = set(key, new GlyphProvider() {
            public UnbakedGlyph getGlyph(int c) {
                return letters.getGlyph(c);
            }

            public IntSet getSupportedGlyphs() {
                return IntSet.of(' ');
            }
        });
        Font.Provider base = ((FontAccessor) mc.font).overgrove$provider();
        GlyphSource other = base.glyphs(FontDescription.DEFAULT);
        var known = new Int2ObjectOpenHashMap<BakedGlyph>();
        GlyphSource both = new GlyphSource() {
            private GlyphSource all;

            public BakedGlyph getGlyph(int c) {
                if (!has.contains(c)) return other.getGlyph(c);
                BakedGlyph made = known.get(c);
                if (made == null) known.put(c, made = exact(ours.getGlyph(c), face, c, over, track));
                return made;
            }

            public BakedGlyph getRandomGlyph(RandomSource random, int width) {
                // scrambled text picks from all letters of one width, so for it they are all loaded, once
                if (all == null) all = set(key + "/all", letters);
                return all.getRandomGlyph(random, width);
            }
        };
        return new Font(new Font.Provider() {
            public GlyphSource glyphs(FontDescription asked) {
                return FontDescription.DEFAULT.equals(asked) ? both : base.glyphs(asked);
            }

            public EffectGlyph effect() {
                return base.effect();
            }
        });
    }

    private static GlyphSource set(String key, GlyphProvider letters) {
        FontSet set = new FontSet(new GlyphStitcher(Minecraft.getInstance().getTextureManager(), Identifier.fromNamespaceAndPath("overgrove", "letters/" + key)));
        set.reload(List.of(new GlyphProvider.Conditional(letters, FontOption.Filter.ALWAYS_PASS)), Set.of());
        return set.source(false);
    }

    /** A screen piece's font at so many real pixels per unit of the piece: its letters are 9 units high. */
    private static Font piece(float over) {
        Minecraft mc = Minecraft.getInstance();
        if (failed || choice().equals("minecraft")) return mc.font;
        int pixels = Math.clamp(Math.round(9 * over), 7, 120), key = -(pixels * 2 + (apple() ? 1 : 0));
        try {
            Font font = sized.get(key);
            if (font == null) sized.put(key, font = load(file(MEDIUM, pixels >= 13), 9, pixels / 9f, "hud" + (-key), 0));
            return font;
        } catch (Exception | LinkageError e) {
            fail(e);
            return mc.font;
        }
    }

    /**
     * The same letter with the font's own width. The loader rounds every width to a whole pixel, which spreads the
     * letters apart; the drawing itself is left as it is.
     */
    private static BakedGlyph exact(BakedGlyph glyph, FT_Face face, int c, float over, float track) {
        float advance;
        synchronized (FreeTypeUtil.LIBRARY_LOCK) {
            try (MemoryStack stack = MemoryStack.stackPush()) {
                CLongBuffer to = stack.mallocCLong(1);
                if (FreeType.FT_Get_Advance(face, FreeType.FT_Get_Char_Index(face, c), FreeType.FT_LOAD_NO_HINTING, to) != 0) return glyph;
                advance = to.get(0) / 65536f / over + track;
            }
        }
        GlyphInfo info = GlyphInfo.simple(advance);
        return new BakedGlyph() {
            public GlyphInfo info() {
                return info;
            }

            public TextRenderable.Styled createGlyph(float x, float y, int color, int shadow, Style style, float bold, float shadowOffset) {
                return glyph.createGlyph(x, y, color, shadow, style, bold, shadowOffset);
            }
        };
    }

    /** For a screen piece drawn this much larger than normal. Each theme can keep Minecraft's letters. */
    static Font hud(float scale) {
        Minecraft mc = Minecraft.getInstance();
        if (!modern()) return mc.font;
        return piece(preview > 0 ? preview : Math.max(1, Math.round((float) mc.getWindow().getGuiScale() * scale)));
    }

    static Font menu() {
        return hud(1);
    }

    static boolean modern() {
        return !Features.text("font-" + Ui.theme.id(), "modern").equals("pixel");
    }
}
