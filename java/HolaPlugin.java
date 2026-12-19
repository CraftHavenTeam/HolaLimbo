package holalimbo;

import java.util.Set;

public interface HolaPlugin {
    enum Hook {
        LOGIN, CONFIG, JOIN, SPAWN, TICK, MOVE, ROTATE, GROUND, TELEPORT,
        COMMAND, CHAT, PACKET, DECODE, CLICK, PLUGIN_MESSAGE, LEAVE
    }

    Set<Hook> hooks();
    void handle(Event event);
}
