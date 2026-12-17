// Copy to plugins/hello.rhai and enable limbo.plugins in config.toml.
fn on_join(player, protocol, uuid) {
    "chat:Welcome to Hola Limbo, " + player + "!"
}

fn on_command(player, protocol, command) {
    if command == "hello" {
        return "title:Hello, " + player + "!";
    }
    if command == "protocol" {
        return "action:Your protocol is " + protocol.to_string();
    }
    ""
}

fn on_leave(player, protocol, uuid) {
    print(player + " left the waiting room.");
    ""
}
