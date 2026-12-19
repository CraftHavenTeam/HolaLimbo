package holalimbo;

import holalimbo.HolaPlugin.Hook;
import java.util.*;
import java.util.function.Consumer;

public final class HolaAPI {
    private final EnumMap<Hook, List<Consumer<Event>>> handlers = new EnumMap<>(Hook.class);
    private final Map<String, Consumer<Event>> commands = new HashMap<>();
    private boolean started;

    HolaAPI() {}

    public void on(Hook hook, Consumer<Event> callback) {
        if (started) throw new IllegalStateException("Registration is closed");
        handlers.computeIfAbsent(hook, key -> new ArrayList<>()).add(Objects.requireNonNull(callback));
    }

    public void command(String name, Consumer<Event> callback) {
        if (started) throw new IllegalStateException("Registration is closed");
        if (!name.matches("[a-z0-9_-]{1,64}") || commands.putIfAbsent(name, Objects.requireNonNull(callback)) != null)
            throw new IllegalArgumentException("Duplicate or invalid command " + name);
    }

    List<String> start() {
        if (!commands.isEmpty()) on(Hook.COMMAND, e -> {
            int end = e.input.indexOf(' ');
            String label = end < 0 ? e.input : e.input.substring(0, end);
            var command = commands.get(label.toLowerCase(Locale.ROOT));
            if (command != null) command.accept(e);
        });
        if (handlers.isEmpty()) throw new IllegalStateException("No Hola handlers registered");
        started = true;
        return handlers.keySet().stream().map(h -> "on_" + h.name().toLowerCase(Locale.ROOT)).toList();
    }

    void dispatch(Event event) {
        for (var callback : handlers.get(event.hook)) {
            int checkpoint = event.actions.size();
            try { callback.accept(event); }
            catch (RuntimeException error) {
                error.printStackTrace();
                event.actions.subList(checkpoint, event.actions.size()).clear();
                if (event.hook == Hook.LOGIN) {
                    event.actions.clear();
                    event.kick("Login plugin failed");
                    return;
                }
            }
        }
    }
}
