package dev.rastcraft.base;

// Desktop harness for the primitive array delivered to Sora.
public final class SourceLanguage {
    private native int[] tokens(String extension, String source);
    public static void main(String[] args) {
        System.loadLibrary("base_core");
        var analyzer = new SourceLanguage();
        for (var ext : new String[]{"js","py","rs","css","json","html","rhai"}) {
            var spans = analyzer.tokens(ext, "42 + 7");
            if (spans == null || spans.length % 3 != 0) throw new AssertionError(ext);
        }
        var spans = analyzer.tokens("js", "'🌙'; // comment\r\nlet name = 'тест';");
        boolean comment = false;
        int line = -1, col = -1;
        for (int i = 0; i < spans.length; i += 3) {
            if (spans[i] < line || (spans[i] == line && spans[i+1] <= col))
                throw new AssertionError("invalid span order");
            line = spans[i];
            col = spans[i+1];
            if (line == 0 && col == 6 && spans[i+2] == 1) comment = true;
        }
        if (!comment) throw new AssertionError("UTF-16 column");
        System.out.println("Tree-sitter JNI OK");
    }
}
