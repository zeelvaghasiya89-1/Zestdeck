package org.zestdeck.app;

import android.content.ContentResolver;
import android.content.Context;
import android.net.Uri;
import android.os.Environment;

import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.NetworkInterface;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.URLDecoder;
import java.nio.charset.StandardCharsets;
import java.util.Enumeration;
import java.util.HashMap;
import java.util.Map;
import java.util.UUID;

/**
 * Lightweight embedded HTTP drop server running on Android for true Mobile <-> Mobile
 * and Mobile -> PC direct streaming transfers (256 KiB buffers, flat memory usage).
 */
public class LocalDropServer {
    public interface UploadCallback {
        void onUploaded(String fileName, long bytes);
    }

    private final Context context;
    private final String token;
    private final UploadCallback uploadCallback;

    private ServerSocket serverSocket;
    private Thread acceptThread;
    private volatile boolean running;

    static final class Item {
        final Uri uri;
        final File file;
        final String name;
        final long size;
        Item(Uri uri, File file, String name, long size) {
            this.uri = uri;
            this.file = file;
            this.name = name == null || name.isEmpty() ? "file.bin" : name;
            this.size = size;
        }
    }
    private final java.util.List<Item> items = new java.util.ArrayList<>();

    public LocalDropServer(Context context, UploadCallback uploadCallback) {
        this.context = context.getApplicationContext();
        this.token = UUID.randomUUID().toString().replace("-", "");
        this.uploadCallback = uploadCallback;
    }

    public int startReceiving() throws IOException { return ensureStarted(); }

    public int startWithItems(java.util.List<Item> selection) throws IOException {
        items.addAll(selection);
        return ensureStarted();
    }

    public int startWithFile(File file, String displayName) throws IOException {
        items.add(new Item(null, file, displayName, file.length()));
        return ensureStarted();
    }

    private synchronized int ensureStarted() throws IOException {
        if (running && serverSocket != null && !serverSocket.isClosed()) {
            return serverSocket.getLocalPort();
        }
        serverSocket = new ServerSocket(0);
        running = true;
        acceptThread = new Thread(this::acceptLoop, "ZestDeck-MobileDrop");
        acceptThread.start();
        return serverSocket.getLocalPort();
    }

    public String getShareUrl() {
        if (serverSocket == null) {
            return "";
        }
        return "http://" + detectLocalIpv4() + ":" + serverSocket.getLocalPort() + "/?token=" + token;
    }

    public int getPort() {
        return serverSocket != null ? serverSocket.getLocalPort() : 0;
    }

    public String getToken() {
        return token;
    }

    public synchronized void stop() {
        running = false;
        if (serverSocket != null) {
            try {
                serverSocket.close();
            } catch (IOException ignored) { }
            serverSocket = null;
        }
    }

    private void acceptLoop() {
        while (running) {
            try {
                Socket client = serverSocket.accept();
                client.setTcpNoDelay(true);
                client.setSoTimeout(30000);
                new Thread(() -> handleClient(client), "ZestDeck-Client").start();
            } catch (IOException e) {
                if (running) {
                    continue;
                }
            }
        }
    }

    private void handleClient(Socket socket) {
        try (Socket s = socket;
             BufferedInputStream in = new BufferedInputStream(s.getInputStream(), 64 * 1024);
             BufferedOutputStream out = new BufferedOutputStream(s.getOutputStream(), 256 * 1024)) {

            String requestLine = readLine(in);
            if (requestLine == null || requestLine.isEmpty()) {
                return;
            }
            String[] parts = requestLine.split(" ");
            if (parts.length < 2) {
                return;
            }
            String method = parts[0];
            String fullTarget = parts[1];

            Map<String, String> headers = new HashMap<>();
            String headerLine;
            while ((headerLine = readLine(in)) != null && !headerLine.isEmpty()) {
                int colon = headerLine.indexOf(':');
                if (colon > 0) {
                    headers.put(
                            headerLine.substring(0, colon).trim().toLowerCase(),
                            headerLine.substring(colon + 1).trim());
                }
            }

            String path = fullTarget;
            String query = "";
            int qIdx = fullTarget.indexOf('?');
            if (qIdx >= 0) {
                path = fullTarget.substring(0, qIdx);
                query = fullTarget.substring(qIdx + 1);
            }
            Map<String, String> params = parseQuery(query);
            if (!token.equals(params.get("token"))) {
                sendText(out, 403, "Forbidden", "text/plain", "Invalid ZestDeck drop token");
                return;
            }

            if ("GET".equals(method) && "/".equals(path)) {
                sendIndexHtml(out);
            } else if ("GET".equals(method) && "/download".equals(path)) {
                int index;
                try { index = Integer.parseInt(params.getOrDefault("id", "0")); }
                catch (NumberFormatException ex) { index = -1; }
                if (index < 0 || index >= items.size()) sendText(out, 404, "Not Found", "text/plain", "No file");
                else sendFileDownload(out, items.get(index));
            } else if ("POST".equals(method) && "/upload".equals(path)) {
                receiveUpload(in, out, headers, params.get("name"));
            } else {
                sendText(out, 404, "Not Found", "text/plain", "Not found");
            }
            out.flush();
        } catch (IOException ignored) { }
    }

    private void sendIndexHtml(OutputStream out) throws IOException {
        StringBuilder links = new StringBuilder();
        if (items.isEmpty()) links.append("<p>Ready to receive files</p>");
        for (int i = 0; i < items.size(); i++) {
            Item item = items.get(i);
            String name = item.name.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;");
            links.append("<p>").append(name).append(" (").append(formatBytes(item.size))
                    .append(")</p><a class='btn' href='/download?id=").append(i)
                    .append("&amp;token=").append(token).append("'>Download file</a>");
        }
        String html = "<!doctype html><html><head><meta charset='utf-8'/>"
                + "<meta name='viewport' content='width=device-width,initial-scale=1'/>"
                + "<title>ZestDeck Mobile Drop</title>"
                + "<style>body{margin:0;font-family:system-ui,sans-serif;background:#0F1115;color:#F8F9FA;display:grid;place-items:center;min-height:100vh;padding:16px}"
                + ".card{background:#181B22;border:1px solid #2A2F3A;border-radius:18px;padding:28px;max-width:440px;width:100%;text-align:center}"
                + "h1{margin:0 0 6px;color:#FF6B00;font-size:22px}"
                + "p{color:#8B92A5;font-size:13px;word-break:break-all;margin:0 0 20px}"
                + "a.btn{display:block;background:#FF6B00;color:#0F1115;font-weight:700;text-decoration:none;padding:13px;border-radius:12px;margin-bottom:18px}"
                + ".drop{border:2px dashed #2A2F3A;border-radius:12px;padding:18px;color:#8B92A5;cursor:pointer;font-size:13px}"
                + "</style></head><body><div class='card'>"
                + "<h1>ZestDeck Drop</h1>"
                + links
                + "<div class='drop' onclick='document.getElementById(\"f\").click()'>Choose files to send"
                + "<input type='file' id='f' hidden multiple onchange='sendAll(Array.from(this.files));this.value=String()'/></div>"
                + "<p id='st' style='margin-top:12px;color:#10B981'></p></div>"
                + "<script>async function sendAll(files){for(const f of files)await send(f)} async function send(f){if(!f)return;const s=document.getElementById('st');s.textContent='Sending '+f.name+'...';"
                + "const r=await fetch('/upload?token=" + token + "&name='+encodeURIComponent(f.name),{method:'POST',body:f});"
                + "s.textContent=r.ok?'Sent '+f.name+'!':'Failed ('+r.status+')';}</script></body></html>";
        sendText(out, 200, "OK", "text/html; charset=utf-8", html);
    }

    private void sendFileDownload(OutputStream out, Item item) throws IOException {
        InputStream in;
        long length = item.size;
        if (item.file != null) {
            in = new FileInputStream(item.file);
            length = item.file.length();
        } else if (item.uri != null) {
            ContentResolver cr = context.getContentResolver();
            in = cr.openInputStream(item.uri);
            if (in == null) {
                sendText(out, 404, "Not Found", "text/plain", "Cannot open file");
                return;
            }
        } else {
            sendText(out, 404, "Not Found", "text/plain", "No file shared");
            return;
        }

        String safeFile = item.name.replace('\r', '_').replace('\n', '_').replace("\"", "_").replace("/", "_");
        StringBuilder hdr = new StringBuilder();
        hdr.append("HTTP/1.1 200 OK\r\n");
        hdr.append("Content-Type: application/octet-stream\r\n");
        hdr.append("Content-Disposition: attachment; filename=\"").append(safeFile).append("\"\r\n");
        if (length > 0) {
            hdr.append("Content-Length: ").append(length).append("\r\n");
        }
        hdr.append("Connection: close\r\n\r\n");
        out.write(hdr.toString().getBytes(StandardCharsets.UTF_8));

        try (InputStream stream = in) {
            byte[] buf = new byte[256 * 1024];
            int n;
            while ((n = stream.read(buf)) != -1) {
                out.write(buf, 0, n);
            }
        }
    }

    private void receiveUpload(InputStream in, OutputStream out, Map<String, String> headers,
                               String rawName) throws IOException {
        String safeName = (rawName == null || rawName.isEmpty()) ? "received.bin"
                : new File(rawName).getName().replaceAll("[\\\\/:*?\"<>|]", "_");
        File dir = new File(
                Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS),
                "ZestDeck");
        if (!dir.exists()) {
            dir.mkdirs();
        }
        long size;
        try { size = Long.parseLong(headers.get("content-length")); }
        catch (NumberFormatException e) { size = -1; }
        if (size < 0) {
            sendText(out, 411, "Length Required", "text/plain", "Expected a file length");
            return;
        }
        File target = DropDownload.store(in, dir, safeName, size);
        long written = target.length();
        sendText(out, 201, "Created", "text/plain", "Saved " + target.getName());
        if (uploadCallback != null) {
            uploadCallback.onUploaded(target.getName(), written);
        }
    }

    private void sendText(OutputStream out, int code, String reason, String contentType, String body)
            throws IOException {
        byte[] bytes = body.getBytes(StandardCharsets.UTF_8);
        String header = "HTTP/1.1 " + code + " " + reason + "\r\n"
                + "Content-Type: " + contentType + "\r\n"
                + "Content-Length: " + bytes.length + "\r\n"
                + "Connection: close\r\n\r\n";
        out.write(header.getBytes(StandardCharsets.UTF_8));
        out.write(bytes);
    }

    private String readLine(InputStream in) throws IOException {
        ByteArrayOutputStream baos = new ByteArrayOutputStream();
        int b;
        while ((b = in.read()) != -1) {
            if (b == '\n') {
                break;
            }
            if (b != '\r') {
                baos.write(b);
            }
        }
        if (b == -1 && baos.size() == 0) {
            return null;
        }
        return baos.toString(StandardCharsets.UTF_8.name());
    }

    private Map<String, String> parseQuery(String query) {
        Map<String, String> map = new HashMap<>();
        if (query == null || query.isEmpty()) {
            return map;
        }
        for (String pair : query.split("&")) {
            int eq = pair.indexOf('=');
            if (eq > 0) {
                try {
                    String k = URLDecoder.decode(pair.substring(0, eq), "UTF-8");
                    String v = URLDecoder.decode(pair.substring(eq + 1), "UTF-8");
                    map.put(k, v);
                } catch (Exception ignored) { }
            }
        }
        return map;
    }

    static String hotspotIp() {
        try {
            for (NetworkInterface ni : java.util.Collections.list(NetworkInterface.getNetworkInterfaces())) {
                if (!ni.isUp() || !ni.getName().matches("(ap|swlan|softap|wlan_ap)\\d+")) continue;
                for (InetAddress addr : java.util.Collections.list(ni.getInetAddresses()))
                    if (addr instanceof Inet4Address && addr.isSiteLocalAddress()) return addr.getHostAddress();
            }
        } catch (IOException ignored) { }
        return null;
    }

    public static String detectLocalIpv4() {
        String chosen="127.0.0.1"; int best=9;
        try {
            Enumeration<NetworkInterface> ifaces = NetworkInterface.getNetworkInterfaces();
            while (ifaces.hasMoreElements()) {
                NetworkInterface ni = ifaces.nextElement();
                if (!ni.isUp() || ni.isLoopback()) {
                    continue;
                }
                Enumeration<InetAddress> addrs = ni.getInetAddresses();
                while (addrs.hasMoreElements()) {
                    InetAddress addr = addrs.nextElement();
                    if (addr instanceof Inet4Address && (addr.isSiteLocalAddress() || addr.isLinkLocalAddress())) {
                        int rank=DirectLink.priority(ni.getName());
                        if(rank<best){best=rank;chosen=addr.getHostAddress();}
                    }
                }
            }
        } catch (Exception ignored) { }
        return chosen;
    }

    private static String formatBytes(long bytes) {
        if (bytes >= 1024L * 1024L * 1024L) {
            return String.format("%.2f GB", bytes / (1024.0 * 1024.0 * 1024.0));
        } else if (bytes >= 1024L * 1024L) {
            return String.format("%.1f MB", bytes / (1024.0 * 1024.0));
        } else if (bytes >= 1024L) {
            return String.format("%.1f KB", bytes / 1024.0);
        }
        return bytes + " B";
    }
}
