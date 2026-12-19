import java.io.*;
import java.nio.file.*;
import java.util.*;
import java.util.stream.Stream;
import java.util.zip.GZIPOutputStream;

// Build-time only. Compile with JDK 21, then run on the matching vanilla data classpath.
public final class RegistryExport {
    static Class<?> mc(String type) throws Exception {
        return Class.forName("net.minecraft." + type);
    }
    static Object invoke(Class<?> type, Object target, String method, Object... args) throws Exception {
        for (var m : type.getMethods()) {
            if (!m.getName().equals(method) || m.getParameterCount() != args.length) continue;
            try { return m.invoke(target, args); }
            catch (IllegalArgumentException ignored) {}
        }
        throw new NoSuchMethodException(type.getName() + "." + method);
    }
    static Object call(Object obj, String method) throws Exception {
        return invoke(obj.getClass(), obj, method);
    }
    static String key(Object obj) throws Exception {
        return call(call(obj, "key"), "identifier").toString();
    }
    static void number(DataOutput out, int n) throws IOException {
        while (n >= 128) {
            out.writeByte(n | 128);
            n >>>= 7;
        }
        out.writeByte(n);
    }
    static void text(DataOutput out, String s) throws IOException {
        number(out, s.length());
        out.writeBytes(s);
    }
    public static void main(String[] args) throws Exception {
        invoke(mc("SharedConstants"), null, "tryDetectVersion");
        invoke(mc("server.Bootstrap"), null, "bootStrap");
        var factory = mc("data.registries.VanillaRegistries");
        Object lookup;
        try { lookup = invoke(factory, null, "createWorldLookup"); }
        catch (NoSuchMethodException e) { lookup = invoke(factory, null, "createLookup"); }
        var provider = mc("core.HolderLookup$Provider");
        var nbt = mc("nbt.NbtOps").getField("INSTANCE").get(null);
        var ops = invoke(provider, lookup, "createSerializationContext", nbt);
        var encoder = Class.forName("com.mojang.serialization.Encoder");
        var result = Class.forName("com.mojang.serialization.DataResult");
        var groups = (List<?>) mc("resources.RegistryDataLoader").getField("SYNCHRONIZED_REGISTRIES").get(null);
        try (var names = Files.newBufferedWriter(Path.of(args[0] + ".txt"));
             var out = new DataOutputStream(new GZIPOutputStream(Files.newOutputStream(Path.of(args[0]))))) {
            for (var group : groups) {
                String id = key(group);
                var codec = call(group, "elementCodec");
                var registry = invoke(provider, lookup, "lookupOrThrow", call(group, "key"));
                var entries = new TreeMap<String, Object>();
                var stream = (Stream<?>) invoke(mc("core.HolderLookup"), registry, "listElements");
                for (Object entry : stream.toList()) entries.put(key(entry), call(entry, "value"));
                var order = new ArrayList<>(entries.keySet());
                String preferred = switch (id) {
                    case "minecraft:dimension_type", "minecraft:world_clock" -> "minecraft:overworld";
                    case "minecraft:worldgen/biome" -> "minecraft:plains";
                    default -> "";
                };
                if (order.remove(preferred)) order.add(0, preferred);
                names.write((id + " " + String.join(" ", order)).replace("minecraft:", "") + "\n");
                var bytes = new ByteArrayOutputStream();
                var body = new DataOutputStream(bytes);
                text(body, id);
                number(body, entries.size());
                for (var name : order) {
                    text(body, name);
                    body.writeBoolean(true);
                    Object encoded = invoke(encoder, codec, "encodeStart", ops, entries.get(name));
                    Object tag = invoke(result, encoded, "getOrThrow");
                    invoke(mc("nbt.NbtIo"), null, "writeAnyTag", tag, body);
                }
                System.out.println(id + " " + entries.size());
                out.writeInt(bytes.size());
                bytes.writeTo(out);
            }
        }
    }
}
