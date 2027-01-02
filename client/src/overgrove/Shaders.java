package overgrove;

import java.nio.file.*;
import java.util.*;

/** Switches the shader mod Iris from our menu, through its classes by name: the client works without it. */
final class Shaders {
    private static List<String> packs = List.of();
    private static long listed;
    static String problem;

    static boolean installed() {
        try {
            Class.forName("net.irisshaders.iris.api.v0.IrisApi");
            return true;
        } catch (ClassNotFoundException | LinkageError e) {
            return false;
        }
    }

    private static Object config() throws ReflectiveOperationException {
        Class<?> api = Class.forName("net.irisshaders.iris.api.v0.IrisApi");
        return api.getMethod("getConfig").invoke(api.getMethod("getInstance").invoke(null));
    }

    private static Class<?> apiConfig() throws ClassNotFoundException {
        return Class.forName("net.irisshaders.iris.api.v0.IrisApiConfig");
    }

    private static Object iris(String method) throws ReflectiveOperationException {
        return Class.forName("net.irisshaders.iris.Iris").getMethod(method).invoke(null);
    }

    static boolean enabled() {
        try {
            return (Boolean) apiConfig().getMethod("areShadersEnabled").invoke(config());
        } catch (Exception | LinkageError e) {
            return failed(e);
        }
    }

    static String current() {
        try {
            return (String) iris("getCurrentPackName");
        } catch (Exception | LinkageError e) {
            failed(e);
            return "";
        }
    }

    static void enable(boolean on) {
        try {
            apiConfig().getMethod("setShadersEnabledAndApply", boolean.class).invoke(config(), on);
        } catch (Exception | LinkageError e) {
            failed(e);
        }
    }

    static void use(String pack) {
        try {
            Object c = iris("getIrisConfig");
            c.getClass().getMethod("setShaderPackName", String.class).invoke(c, pack);
            // this saves the name too, and loads it
            enable(true);
        } catch (Exception | LinkageError e) {
            failed(e);
        }
    }

    static List<String> packs() {
        if (System.currentTimeMillis() - listed < 2000) return packs;
        listed = System.currentTimeMillis();
        List<String> found = new ArrayList<>();
        try (var files = Files.list((Path) iris("getShaderpacksDirectory"))) {
            files.filter(p -> p.toString().endsWith(".zip") || Files.isDirectory(p.resolve("shaders"))).forEach(p -> found.add(p.getFileName().toString()));
        } catch (Exception | LinkageError e) {
            failed(e);
        }
        Collections.sort(found);
        return packs = found;
    }

    private static boolean failed(Throwable e) {
        problem = T.t("Iris did not answer. It may be a version we do not know.");
        System.err.println("[overgrove] shaders: " + e);
        return false;
    }
}
