package org.zestdeck.app;

import android.app.Activity;
import android.content.pm.PackageManager;
import android.net.*;
import android.net.wifi.WifiNetworkSpecifier;
import android.net.wifi.p2p.*;
import android.os.*;
import java.net.*;
import java.util.*;

final class DirectLink {
    interface Events {
        void changed(String status);
        void connect(String address,String token);
        void lost();
    }
    private final Activity owner;
    private final Events events;
    private final Handler main=new Handler(Looper.getMainLooper());
    private final ConnectivityManager cm;
    private WifiP2pManager manager;
    private WifiP2pManager.Channel channel;
    private ConnectivityManager.NetworkCallback callback;
    private Runnable afterPermission;
    private String prefix;
    private int frequency;
    String details(){
        if(!bound&&!hosting)return "";
        String band=frequency>=5925?"6 GHz":frequency>=4900?"5 GHz":frequency>=2400?"2.4 GHz":"";
        String link=band.isEmpty()?"Wi-Fi Direct":"Wi-Fi Direct · "+band;
        if(LocalDropServer.hotspotIp()!=null)return link+"\nYour hotspot is also on. For a faster link, turn it off before pairing if the PC has another internet connection.";
        return link;
    }
    private boolean hosting,bound;
    private int generation;
    DirectLink(Activity a,Events e){
        owner=a;events=e;cm=a.getSystemService(ConnectivityManager.class);
    }
    boolean active(){return hosting||callback!=null;}
    boolean readyToHost(){return hosting&&prefix!=null;}
    void showPcSteps(){
        if(!readyToHost())return;
        String[] parts=prefix.split("[|]");
        String message="1. On your PC, open Wi-Fi and join this temporary network. Leave Connect automatically off.\n\n"
            +parts[1]+"\nPassword\n"+parts[2]
            +"\n\n2. Stay connected even if Windows reports no internet. Wait a few seconds, then open ZestDeck on the PC. If it’s already open, click its QR and refresh the code."
            +"\n\n3. On this phone, tap Scan QR code and scan the PC screen. Approve the request on the PC. Both devices can now send files."
            +"\n\nDisconnect in ZestDeck to stop sharing this network.";
        android.app.AlertDialog dialog=new android.app.AlertDialog.Builder(owner)
            .setTitle("Connect a PC").setMessage(message).setPositiveButton("Done",null).create();
        dialog.getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE);
        dialog.show();
    }
    String invitation(int port,String token){
        return prefix==null?"ZD2|"+LocalDropServer.detectLocalIpv4()+"|"+port+"|"+token:prefix+port+"|"+token;
    }
    private void permit(Runnable task){
        if(Build.VERSION.SDK_INT<29){events.changed("Wi-Fi Direct requires Android 10 or later. Use shared Wi-Fi.");return;}
        String p=Build.VERSION.SDK_INT>=33?"android.permission.NEARBY_WIFI_DEVICES":"android.permission.ACCESS_FINE_LOCATION";
        if(owner.checkSelfPermission(p)==PackageManager.PERMISSION_GRANTED)task.run();
        else{afterPermission=task;owner.requestPermissions(Build.VERSION.SDK_INT>=33?new String[]{p}:new String[]{p,"android.permission.ACCESS_COARSE_LOCATION"},91);}
    }
    void permission(int[] grants){
        Runnable r=afterPermission;afterPermission=null;
        if(r!=null&&grants.length>0&&grants[0]==PackageManager.PERMISSION_GRANTED)r.run();
        else events.changed("Nearby permission was denied. Use shared Wi-Fi.");
    }
    void releaseClient(){if(callback!=null)stop();}
    void stop(){
        generation++;afterPermission=null;prefix=null;frequency=0;
        if(bound){cm.bindProcessToNetwork(null);bound=false;}
        if(callback!=null)try{cm.unregisterNetworkCallback(callback);}catch(RuntimeException ignored){}
        callback=null;
        if(hosting&&channel!=null){
            WifiP2pManager.Channel old=channel;
            try{manager.removeGroup(old,new WifiP2pManager.ActionListener(){
                public void onSuccess(){old.close();}
                public void onFailure(int reason){old.close();}
            });}catch(RuntimeException e){old.close();}
        }
        hosting=false;channel=null;
    }
    private void fail(String message){stop();events.changed(message);}
    void host(){permit(()->{
        if(active())return;
        final int g=++generation;
        try{
            if(!owner.getApplicationContext().getSystemService(android.net.wifi.WifiManager.class).isWifiEnabled()){
                fail("Turn on Wi-Fi before starting Wi-Fi Direct.");return;
            }
            manager=owner.getSystemService(WifiP2pManager.class);
            channel=manager.initialize(owner,owner.getMainLooper(),()->{if(g==generation)fail("Wi-Fi Direct stopped.");});
            if(channel==null)throw new IllegalStateException();
            String password=UUID.randomUUID().toString().replace("-","");
            String ssid="DIRECT-"+UUID.randomUUID().toString().substring(0,2)+"-ZestDeck";
            WifiP2pConfig config=new WifiP2pConfig.Builder().setNetworkName(ssid).setPassphrase(password)
                .setGroupOperatingBand(WifiP2pConfig.GROUP_OWNER_BAND_5GHZ).build();
            hosting=true;
            events.changed("Starting 5 GHz Wi-Fi Direct…");
            manager.createGroup(channel,config,new WifiP2pManager.ActionListener(){
                public void onFailure(int reason){
                    if(g!=generation)return;
                    hosting=false;channel.close();
                    if(LocalDropServer.hotspotIp()!=null)fail("Turn off Personal hotspot before hosting. This may disconnect devices using it. Then try Speed again.");
                    else if(reason==WifiP2pManager.P2P_UNSUPPORTED)fail("Wi-Fi Direct hosting is unavailable on this device. Use shared Wi-Fi.");
                    else fail("5 GHz group unavailable. Turn on Wi-Fi and location, then try again.");
                }
                public void onSuccess(){if(g==generation)waitForOwner(g,ssid,password,30);}
            });
        }catch(RuntimeException e){fail("Wi-Fi Direct unavailable. Use shared Wi-Fi.");}
    });}
    private void waitForOwner(int g,String ssid,String pass,int attempts){
        if(g!=generation)return;
        if(attempts==0){fail("No Direct address. Use shared Wi-Fi.");return;}
        try{manager.requestConnectionInfo(channel,info->{
            if(g!=generation)return;
            if(info!=null&&info.isGroupOwner&&info.groupOwnerAddress instanceof Inet4Address){
                prefix="ZD3|"+ssid+"|"+pass+"|"+info.groupOwnerAddress.getHostAddress()+"|";
                manager.requestGroupInfo(channel,group->{
                    if(g!=generation)return;
                    if(group!=null)frequency=group.getFrequency();
                    events.changed(details()+" · Scan this QR with another phone.");
                });
            }else main.postDelayed(()->waitForOwner(g,ssid,pass,attempts-1),500);
        });}catch(RuntimeException e){fail("Cannot get group address.");}
    }
    void join(String[] fields){permit(()->{
        stop();
        final int g=generation;
        try{
            WifiNetworkSpecifier spec=new WifiNetworkSpecifier.Builder().setSsid(fields[1]).setWpa2Passphrase(fields[2]).build();
            NetworkRequest request=new NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
                .removeCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET).setNetworkSpecifier(spec).build();
            callback=new ConnectivityManager.NetworkCallback(){
                @Override public void onAvailable(Network network){
                    if(g!=generation||bound)return;
                    if(!cm.bindProcessToNetwork(network)){fail("Could not select Direct network.");return;}
                    bound=true;updateBand(cm.getNetworkCapabilities(network));events.connect(fields[3]+":"+fields[4],fields[5]);
                }
                @Override public void onUnavailable(){if(g==generation)fail("Direct connection cancelled or unavailable.");}
                private void updateBand(NetworkCapabilities caps){
                    if(caps!=null&&caps.getTransportInfo() instanceof android.net.wifi.WifiInfo)
                        frequency=((android.net.wifi.WifiInfo)caps.getTransportInfo()).getFrequency();
                }
                @Override public void onCapabilitiesChanged(Network network,NetworkCapabilities caps){
                    if(g==generation)updateBand(caps);
                }
                @Override public void onLost(Network network){
                    if(g!=generation)return;
                    stop();events.lost();
                }
            };
            cm.requestNetwork(request,callback,main,45000);
            events.changed("Approve the Wi-Fi connection in Android.");
        }catch(RuntimeException e){fail("Cannot join. Check Wi-Fi and permissions.");}
    });}
    static int priority(String name){
        String n=name.toLowerCase(Locale.ROOT);
        if(n.startsWith("rndis")||n.startsWith("usb")||n.startsWith("ncm")||n.startsWith("eth"))return 0;
        if(n.contains("p2p"))return 1;
        if(n.startsWith("wlan")||n.startsWith("ap")||n.startsWith("swlan"))return 2;
        return 8;
    }
    static int route(InetAddress peer){
        int best=9;
        try{
            for(NetworkInterface ni:Collections.list(NetworkInterface.getNetworkInterfaces())){
                if(!ni.isUp()||ni.isLoopback())continue;
                for(InterfaceAddress ia:ni.getInterfaceAddresses()){
                    if(!(ia.getAddress() instanceof Inet4Address))continue;
                    int prefix=ia.getNetworkPrefixLength();
                    if(prefix<1||prefix>32)continue;
                    int mask=-1<<(32-prefix);
                    if(((java.nio.ByteBuffer.wrap(ia.getAddress().getAddress()).getInt()^java.nio.ByteBuffer.wrap(peer.getAddress()).getInt())&mask)==0)
                        best=Math.min(best,priority(ni.getName()));
                }
            }
        }catch(Exception ignored){}
        return best;
    }
}