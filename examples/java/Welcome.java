package example;

import holalimbo.HolaAPI;
import holalimbo.HolaPlugin;

public final class Welcome implements HolaPlugin {
    @Override public void register(HolaAPI api) {
        api.on(Hook.JOIN, e -> e.message("Welcome, " + e.player + "! World " + e.world));
        api.command("hello", e -> {
            e.message("Hello from Java on protocol " + e.protocol);
            e.experience(0.5f, 4, 20);
        });
    }
}
