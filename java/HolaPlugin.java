package holalimbo;

import java.util.Set;

/** One instance per loaded plugin, shared by all worlds in a managed engine. */
public interface HolaPlugin {
    enum Hook {
        LOGIN, CONFIG, JOIN, SPAWN, TICK, MOVE, ROTATE, GROUND, TELEPORT,
        COMMAND, CHAT, PACKET, DECODE, CLICK, PLUGIN_MESSAGE, LEAVE
    }

    default void register(HolaAPI api) {
        for (Hook hook : hooks()) api.on(hook, this::handle);
    }

    // Preserve previously compiled Hola plugins.
    default Set<Hook> hooks() { return Set.of(); }
    default void handle(Event event) {}
}
