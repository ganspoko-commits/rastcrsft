package dev.rastcraft.base;

import java.io.BufferedReader;
import java.io.InputStreamReader;

// Desktop test harness for the exact JNI entry point used on Android.
public class MainActivity {
    private native String request(String input);

    public static void main(String[] args) throws Exception {
        System.loadLibrary("base_core");
        var app = new MainActivity();
        var input = new BufferedReader(new InputStreamReader(System.in));
        for (String line; (line = input.readLine()) != null;) {
            System.out.println(app.request(line));
        }
    }
}
