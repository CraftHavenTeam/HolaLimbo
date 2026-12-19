// Copy to the configured plugin directory. All actions affect the caller only.
fn on_spawn(name, protocol, uuid) {
    ["time:6000", "weather:clear", "xp:0.5 5 25", "abilities:7 0.05 0.1"]
}

fn on_command(name, protocol, command) {
    if command == "home" {
        return ["teleport:8 64 8 0 0", "action:Welcome back, {player}!"];
    }
    if command == "status" {
        return "chat:Online {online} | Ping {ping} ms | Protocol {protocol}";
    }
    if command == "floor" {
        return "chat:Floor block " + block_at(8, 63, 8);
    }
    if command == "logo" {
        return "map:logo 36";
    }
    ""
}
