package overgrove;

/** Every text the player reads goes through here, so that it can be translated later. */
final class T {
    static String t(String english) {
        return english;
    }

    static String t(String english, Object... with) {
        return String.format(english, with);
    }
}
