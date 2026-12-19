package holalimbo;

import java.util.ArrayList;
import java.util.List;

public final class Event {
    public final HolaPlugin.Hook hook;
    public final String player, uuid, input, world;
    public final int protocol;
    final List<String> actions = new ArrayList<>();

    Event(HolaPlugin.Hook hook, String player, String uuid, int protocol, String input, String world) {
        this.world = world;
        this.hook = hook;
        this.player = player;
        this.uuid = uuid;
        this.protocol = protocol;
        this.input = input;
    }

    public void action(String value) {
        if (actions.size() >= 64) throw new IllegalArgumentException("Too many actions");
        if (value.length() > 65535 || (value.length() > 21845 && value.getBytes(java.nio.charset.StandardCharsets.UTF_8).length > 65535))
            throw new IllegalArgumentException("Action exceeds wire limit");
        actions.add(value);
    }
    public void message(String text) { action("chat:" + text); }
    public void title(String text) { action("title:" + text); }
    public void actionBar(String text) { action("action:" + text); }
    public void kick(String reason) { action("kick:" + reason); }
    public void connect(String server) { action("connect:" + server); }
    public void experience(float progress, int level, int total) {
        action("xp:" + progress + " " + level + " " + total);
    }
    public void teleport(double x, double y, double z, float yaw, float pitch) {
        action("teleport:" + x + " " + y + " " + z + " " + yaw + " " + pitch);
    }
    public void setBlock(int x, int y, int z, String state) {
        action("set_block:" + x + " " + y + " " + z + " " + state);
    }
}
