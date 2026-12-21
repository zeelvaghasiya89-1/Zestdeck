package org.zestdeck.app;

import java.io.*;
import java.net.*;
import java.util.regex.*;

/** Stream on the app's network, including when this device is the hotspot. */
final class DropDownload {
    static boolean local(String address) {
        try {
            URI u = new URI(address);
            if (!"http".equals(u.getScheme()) || u.getHost() == null ||
                    !u.getHost().matches("[0-9]+(\\.[0-9]+){3}") || u.getUserInfo() != null ||
                    u.getPort() < 1024 || u.getPort() > 65535 || u.getFragment() != null) return false;
            InetAddress ip = InetAddress.getByName(u.getHost());
            return ip.isSiteLocalAddress() || ip.isLinkLocalAddress();
        } catch (Exception e) { return false; }
    }

    static String filename(String disposition) {
        Matcher m = Pattern.compile("filename=\"([^\"]+)\"").matcher(disposition == null ? "" : disposition);
        String name = m.find() ? m.group(1).replaceAll("[\\\\/:*?\"<>|\\p{Cntrl}]", "_") : "received.bin";
        return name.startsWith(".") ? "_" + name : name;
    }

    static File save(String address, String name, File directory) throws IOException {
        if (!local(address)) throw new IOException("Expected a local Drop Link");
        HttpURLConnection c = (HttpURLConnection) new URL(address).openConnection(Proxy.NO_PROXY);
        c.setInstanceFollowRedirects(false);
        c.setConnectTimeout(10000);
        c.setReadTimeout(30000);
        c.setRequestProperty("Accept-Encoding", "identity");
        try {
            if (c.getResponseCode() != 200) throw new IOException("HTTP " + c.getResponseCode());
            try (InputStream in = c.getInputStream()) {
                return store(in, directory, name, c.getContentLengthLong());
            }
        } finally { c.disconnect(); }
    }

    static File store(InputStream in, File dir, String name, long length) throws IOException {
        if (!dir.isDirectory() && !dir.mkdirs()) throw new IOException("Cannot create Downloads/ZestDeck");
        if (name.isEmpty() || name.startsWith(".") || !new File(name).getName().equals(name))
            throw new IOException("Invalid filename");
        File part = File.createTempFile("zd-", ".part", dir);
        try {
            long count = 0;
            try (OutputStream out = new FileOutputStream(part)) {
                byte[] buffer = new byte[256 * 1024];
                while (length < 0 || count < length) {
                    int n = in.read(buffer, 0, length < 0 ? buffer.length : (int)Math.min(buffer.length, length - count));
                    if (n < 0) break;
                    out.write(buffer, 0, n);
                    count += n;
                }
            }
            if (length >= 0 && count != length) throw new EOFException("Transfer interrupted");
            synchronized (DropDownload.class) {
                int dot = name.lastIndexOf('.');
                if (dot <= 0) dot = name.length();
                File dst = new File(dir, name);
                for (int i = 1; dst.exists(); i++)
                    dst = new File(dir, name.substring(0, dot) + " (" + i + ")" + name.substring(dot));
                return java.nio.file.Files.move(part.toPath(), dst.toPath()).toFile();
            }
        } finally { part.delete(); }
    }
}
