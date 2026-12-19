package example;

import holalimbo.Event;
import holalimbo.HolaPlugin;
import java.util.Set;

public final class Welcome implements HolaPlugin {
    public Set<Hook> hooks() { return Set.of(Hook.JOIN, Hook.COMMAND); }

    public void handle(Event e) {
        if (e.hook == Hook.JOIN) e.message("Welcome, " + e.player + "!");
        if (e.hook == Hook.COMMAND && e.input.equalsIgnoreCase("hello")) {
            e.message("Hello from Java on protocol " + e.protocol);
            e.experience(0.5f, 4, 20);
        }
    }
}
