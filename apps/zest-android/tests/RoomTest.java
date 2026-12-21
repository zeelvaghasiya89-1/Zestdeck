package org.zestdeck.app;

import java.io.*;
import java.nio.file.*;
import java.util.Arrays;
import java.util.concurrent.TimeUnit;

/** Run against a built zest CLI, passing its path and this computer's LAN IPv4. */
public final class RoomTest {
    public static void main(String[] args) throws Exception {
        Path root = Files.createTempDirectory("zd-interoperability");
        Path source = root.resolve("sample.txt");
        byte[] data = new byte[4 * 1024 * 1024];
        new java.util.Random(42).nextBytes(data);
        Files.write(source, data);
        Process server = new ProcessBuilder(args[0], "drop", source.toString(), "--host", args[1]).start();
        try {
            BufferedReader stdout = new BufferedReader(new InputStreamReader(server.getInputStream()));
            String line;
            while ((line = stdout.readLine()) != null && !line.startsWith("URL: ")) {}
            if (line == null) throw new IOException("Rust server failed to start");
            String link = line.substring(5).trim();
            String download = link.replace("/?", "/download/0?");
            String name = DropDownload.filename("attachment; filename=\"sample.txt\"");
            File folder = root.resolve("android").toFile();
            for (String expected : new String[]{"sample.txt", "sample (1).txt"}) {
                File saved = DropDownload.save(download, name, folder);
                if (!expected.equals(saved.getName()) || !Arrays.equals(data, Files.readAllBytes(saved.toPath())))
                    throw new AssertionError("Download mismatch");
            }
            try {
                DropDownload.store(new ByteArrayInputStream(data), folder, "partial", data.length + 1);
                throw new AssertionError("Accepted short stream");
            } catch (EOFException expected) {
                if (folder.list().length != 2) throw new AssertionError("Left partial file");
            }
            Process sender = new ProcessBuilder(args[0], "send-link", source.toString()).start();
            try (PrintWriter stdin = new PrintWriter(sender.getOutputStream())) { stdin.println(link); }
            if (!sender.waitFor(20, TimeUnit.SECONDS) || sender.exitValue() != 0
                    || !Arrays.equals(data, Files.readAllBytes(root.resolve("received/sample.txt"))))
                throw new AssertionError("Rust send-link failed");
            System.out.println("PASS 4 MiB download, duplicate, interrupted transfer, CLI return upload");
        } finally {
            server.destroyForcibly().waitFor();
            try (var paths = Files.walk(root)) {
                for (Path path : paths.sorted(java.util.Comparator.reverseOrder()).toArray(Path[]::new))
                    Files.deleteIfExists(path);
            }
        }
    }
}
