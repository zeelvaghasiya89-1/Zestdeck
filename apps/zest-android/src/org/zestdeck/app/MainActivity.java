package org.zestdeck.app;
import android.app.*;
import android.content.*;
import android.database.Cursor;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.net.nsd.*;
import android.os.*;
import android.provider.OpenableColumns;
import android.util.TypedValue;
import android.view.*;
import android.widget.*;
import java.util.*;
import java.io.File;
import org.json.*;

public class MainActivity extends Activity {
    private static final String SERVICE_TYPE="_zestpair2._tcp.";
    private final String discoveryId=(UUID.randomUUID().toString()+UUID.randomUUID()).replace("-","");
    private final ArrayList<PeerEntry> peers=new ArrayList<>();
    private NsdManager nsdManager;
    private NsdManager.RegistrationListener registrationListener;
    private NsdManager.DiscoveryListener discoveryListener;
    private final int colBg=0xfff5f7fb,colText=0xff12243e,colMuted=0xff545e76,colSurface=Color.WHITE,
        colBlue=0xff3157d5,colBorder=0xffdce3ef;
    private final boolean darkMode=false;
    private final ArrayList<Uri> staged=new ArrayList<>();
    private final ArrayList<String> history=new ArrayList<>();
    private byte[] note;
    private Nearby nearby;
    private DirectLink directLink;
    @Override public void onRequestPermissionsResult(int req,String[] permissions,int[] results){
        if(req==91)directLink.permission(results);
        else super.onRequestPermissionsResult(req,permissions,results);
    }
    private int directPort,tab=4;
    private String pin="",token="",partner="",status="";
    private LinearLayout root,bodyFrame;
    private TextView banner;
    private ProgressBar progress;
    private AlertDialog question;
    private boolean busy, sending, canCancel, cancelling;
    private ScrollView scroll;
    private JSONObject obj(Object... pairs){
        JSONObject o=new JSONObject();
        try{for(int i=0;i<pairs.length;i+=2)o.put((String)pairs[i],pairs[i+1]);}
        catch(JSONException e){throw new IllegalArgumentException(e);}
        return o;
    }
    @Override protected void onCreate(Bundle b){
        super.onCreate(b);
        getWindow().setStatusBarColor(colBg);getWindow().setNavigationBarColor(colBg);
        getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR|View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR);
        root=stack(false);root.setBackgroundColor(colBg);
        scroll=new ScrollView(this);bodyFrame=stack(false);bodyFrame.setPadding(dp(20),dp(14),dp(20),dp(28));scroll.addView(bodyFrame);
        root.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));setContentView(root);fitBars(root);
        directLink=new DirectLink(this,new DirectLink.Events(){
            public void changed(String message){if(!isDestroyed()){status=message;go(0);}}
            public void connect(String address,String key){join(address,key);}
            public void lost(){
                if(isDestroyed())return;
                if(!partner.isEmpty()&&!busy)nearby.command(obj("op","leave"));
                else if(busy)status="Wi-Fi Direct connection lost.";
                else{status="Wi-Fi Direct disconnected.";go(0);}
            }
        });
        startDiscovery();nearby=new Nearby(this,this::event);nearby.start();incoming(getIntent());if(!staged.isEmpty()||note!=null)tab=2;render();scroll.post(()->{if(tab==4||tab==2)render();});
    }
    static void fitBars(View view){
        if(Build.VERSION.SDK_INT<35)return;
        int left=view.getPaddingLeft(),top=view.getPaddingTop(),right=view.getPaddingRight(),bottom=view.getPaddingBottom();
        view.setOnApplyWindowInsetsListener((v,insets)->{
            Insets bars=insets.getInsets(WindowInsets.Type.systemBars()|WindowInsets.Type.displayCutout()|WindowInsets.Type.ime());
            v.setPadding(left+bars.left,top+bars.top,right+bars.right,bottom+bars.bottom);
            return insets;
        });
        view.requestApplyInsets();
    }
    private void incoming(Intent intent){
        if(intent==null||busy)return;
        try{readShare(intent);}catch(RuntimeException bad){toast("Cannot read this selection. Choose files in ZestDeck.");}
    }
    private void readShare(Intent intent){
        ArrayList<Uri> items=new ArrayList<>();
        if(Intent.ACTION_SEND.equals(intent.getAction())){
            Uri u=intent.getParcelableExtra(Intent.EXTRA_STREAM);
            if(u!=null)items.add(u);
            else if(intent.getCharSequenceExtra(Intent.EXTRA_TEXT)!=null&&!busy){
                staged.clear();note=intent.getCharSequenceExtra(Intent.EXTRA_TEXT).toString().getBytes(java.nio.charset.StandardCharsets.UTF_8);
            }
        }else if(Intent.ACTION_SEND_MULTIPLE.equals(intent.getAction())){
            ArrayList<Uri> uris=intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM);
            if(uris!=null&&uris.size()>512){toast("Choose up to 512 files");return;}
            if(uris!=null)items.addAll(uris);
        }
        items.removeIf(u->u==null||!"content".equals(u.getScheme()));
        if(!items.isEmpty()&&!busy){staged.clear();staged.addAll(items);note=null;}
    }
    @Override protected void onNewIntent(Intent i){super.onNewIntent(i);incoming(i);go(partner.isEmpty()&&!busy?2:0);}
    private void go(int n){tab=n;render();scroll.scrollTo(0,0);}
    private void refreshDevices(){if(tab==2)render();}
    private void scan(){startActivityForResult(new Intent(this,ScanActivity.class),80);}
    private void join(String address,String key){
        if(busy||!partner.isEmpty())return;
        busy=true;status="Connecting…";go(0);
        nearby.command(obj("op","join","address",address,"key",key));
    }
    private void askCode(PeerEntry peer){
        EditText input=new EditText(this);input.setHint("0000");input.setGravity(Gravity.CENTER);input.setTextSize(30);input.setLetterSpacing(.22f);
        input.setInputType(android.text.InputType.TYPE_CLASS_NUMBER);input.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(4)});
        AlertDialog d=new AlertDialog.Builder(this).setTitle("Code on "+peer.name).setView(input).setPositiveButton("Connect",null).setNegativeButton("Cancel",null).show();
        d.getButton(-1).setOnClickListener(v->{
            String code=input.getText().toString();
            if(!code.matches("[0-9]{4}")){input.setError("Enter four digits");return;}
            d.dismiss();join(peer.host+":"+peer.direct,code);
        });
        input.requestFocus();d.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE);
    }
    private void pick(String mime){
        if(!busy)startActivityForResult(new Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE).setType(mime).putExtra(Intent.EXTRA_ALLOW_MULTIPLE,true),81);
    }
    @Override protected void onActivityResult(int req,int code,Intent i){
        super.onActivityResult(req,code,i);if(code!=RESULT_OK||i==null||busy)return;
        if(req==82){
            Uri uri=i.getData();
            if(uri!=null&&"content".equals(uri.getScheme())){
                String type=getContentResolver().getType(uri);
                Intent share=new Intent(Intent.ACTION_SEND).setType(type==null?"*/*":type).putExtra(Intent.EXTRA_STREAM,uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                startActivity(Intent.createChooser(share,"Choose a cloud app"));
            }
            return;
        }
        if(req==80){
            String[] fields=i.getStringExtra("qr").split("\\|");
            if(fields.length==6)directLink.join(fields);else if(fields.length==4)join(fields[1]+":"+fields[2],fields[3]);
        }else if(req==81){
            staged.clear();note=null;
            if(i.getClipData()!=null){ClipData clip=i.getClipData();for(int k=0;k<clip.getItemCount();k++)staged.add(clip.getItemAt(k).getUri());}
            else if(i.getData()!=null)staged.add(i.getData());
            staged.removeIf(u->u==null||!"content".equals(u.getScheme()));
            status="";go(partner.isEmpty()?2:0);
        }
    }
    private void send(){
        if(busy||partner.isEmpty())return;
        if(staged.size()>512){toast("Choose up to 512 files");return;}
        JSONArray files=new JSONArray();
        if(note!=null){files.put(obj("name","Note.txt","size",note.length));}
        for(Uri u:staged){
            long n=queryFileSize(u);
            if(n<0){toast("Choose a local file with a known size");return;}
            files.put(obj("name",queryFileName(u),"size",n));
        }
        sending=true;busy=true;status="Waiting for approval…";render();nearby.send(obj("op","send","files",files),staged,note);
    }
    private void restartSession(String message){
        if(question!=null){question.dismiss();question=null;}
        transferPower(false);
        nearby.close();
        unregisterNsdService();
        directPort=0;partner="";busy=false;sending=false;status=message;
        nearby=new Nearby(this,this::event);
        nearby.start();
        go(0);
    }
    private void cancelTransfer(){
        if(!busy||partner.isEmpty()||cancelling)return;
        cancelling=true;status="Cancelling…";nearby.command(obj("op","cancel"));
        go(0);
    }
    private void toast(String s){Toast.makeText(this,s,Toast.LENGTH_LONG).show();}
    private void event(JSONObject v){
        if(isDestroyed())return;
        if(v==null||!"progress".equals(v.optString("event")))transferPower(false);
        if(v==null){directLink.stop();tab=0;status="Transfer stopped. Reopen ZestDeck to retry.";directPort=0;partner="";busy=false;render();return;}
        String e=v.optString("event");
        if(cancelling&&(e.equals("progress")||e.equals("status")))return;
        cancelling=false;
        if("restart".equals(e)){restartSession("Transfer stopped. Pair again to share.");return;}
        if("progress".equals(e)){
            if(!moving)transferPower(true);
            long ms=v.optLong("ms"),n=v.optLong("done"),total=Math.max(1,v.optLong("total"));
            int percent=(int)(100.0*n/total);double rate=(n-v.optLong("resumed"))/1000.0/Math.max(1,ms);
            status=v.optString("label")+(v.optString("route").isEmpty()?"":" · "+v.optString("route"))+"   "+percent+"%"+(ms>250?String.format(Locale.US,"   ·   %.1f MB/s",rate):"");
            banner.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_NONE);progress.setContentDescription(v.optString("label")+" "+percent+"%");
            banner.setText(status);banner.setVisibility(View.VISIBLE);progress.setVisibility(View.VISIBLE);progress.setProgress(percent);return;
        }
        if(e.equals("pair")||e.equals("offer")){
            if(question!=null)question.dismiss();
            String title=(e.equals("pair")?"Pair with ":"Receive from ")+v.optString("name")+"?";
            StringBuilder detail=new StringBuilder(v.optString("address",""));
            JSONArray files=v.optJSONArray("files");
            if(files!=null){
                File volume=Build.VERSION.SDK_INT>=29?Environment.getExternalStorageDirectory():getExternalFilesDir(null);
                long available=volume==null?0:volume.getUsableSpace();
                if(available>0 && available<v.optLong("bytes"))
                    detail.append("Low storage. Only ").append(android.text.format.Formatter.formatFileSize(this,available)).append(" free. A new transfer may not fit.\n\n");
                detail.append(android.text.format.Formatter.formatFileSize(this,v.optLong("bytes"))).append("\n");
                for(int i=0;i<files.length();i++)detail.append("\n").append(files.optJSONObject(i).optString("name"));
            }
            detail.append("\n\nOnly accept devices you recognize. Transfers are encrypted.");
            question=new AlertDialog.Builder(this).setTitle(title).setMessage(detail.toString())
                .setPositiveButton("Accept",(d,w)->answer(v,true)).setNegativeButton("Decline",(d,w)->answer(v,false))
                .setOnCancelListener(d->answer(v,false)).show();return;
        }
        if(question!=null){question.dismiss();question=null;}
        busy=false;
        if(!e.equals("status"))sending=false;
        switch(e){
        case "ready":
            if(directPort!=v.optInt("port")){directPort=v.optInt("port");registerNsdService(directPort);}
            pin=v.optString("pin");token=v.optString("token");break;
        case "cancelled":status=v.optString("message");tab=0;break;
        case "connected":canCancel=v.optBoolean("canCancel");partner=v.optString("name");status="";tab=0;break;
        case "disconnected":directLink.stop();partner="";tab=4;status=v.optString("message");break;
        case "status":case "failed":status=v.optString("message");cancelling=v.optBoolean("finishing");busy=cancelling||status.startsWith("Waiting");if(!busy&&partner.isEmpty())directLink.releaseClient();break;
        case "sent":case "saved":
            lastProfile=v.optString("profile");
            if(e.equals("sent"))sentBytes+=v.optLong("bytes");else receivedBytes+=v.optLong("bytes");
            boolean sent=e.equals("sent");JSONArray rows=v.optJSONArray(sent?"files":"paths");
            String name=rows.length()>1?rows.length()+" files":sent?rows.optJSONObject(0).optString("name"):new File(rows.optString(0)).getName();
            Uri cover=sent&&!staged.isEmpty()?staged.get(0):null;
            if(sent){staged.clear();note=null;}else{
                String[] paths=new String[rows.length()];for(int i=0;i<paths.length;i++)paths[i]=rows.optString(i);
                if(paths.length>1)android.media.MediaScannerConnection.scanFile(this,Arrays.copyOfRange(paths,1,paths.length),null,null);
            }
            status=(sent?"Sent ":"Received ")+name+" · Verified"+(v.optString("route").isEmpty()?"":" · "+v.optString("route"));
            long elapsed=v.optLong("ms");
            if(elapsed>=100)status+=String.format(Locale.US,"\n%.1f MB/s",(v.optLong("bytes")-v.optLong("resumed"))/1000.0/elapsed);
            String key=status+"\n"+partner+"   ·   "+android.text.format.Formatter.formatFileSize(this,v.optLong("bytes"));
            history.add(0,key);
            if(sent)thumbnail(key,cover);
            else android.media.MediaScannerConnection.scanFile(this,new String[]{rows.optString(0)},null,(path,uri)->thumbnail(key,uri));
            break;
        }
        render();
    }
    private void answer(JSONObject v,boolean yes){
        sending=false;tab=0;busy=yes;status=yes?(v.optString("event").equals("offer")?"Preparing to receive…":"Pairing…"):"Declined";
        nearby.answer(obj("op","answer","id",v.optLong("id"),"yes",yes,"batch",v.optString("batch")),v);render();
    }
    private static class PeerEntry {
        final String name, service;
        final String host;
        final int iconRes, direct;
        PeerEntry(String service, String name, String host, int iconRes, int direct) {
            this.service=service;
            this.direct=direct;
            this.name=name;
            this.host=host;
            this.iconRes=iconRes;
        }
    }

    private int dp(int v) {
        return (int) TypedValue.applyDimension(
                TypedValue.COMPLEX_UNIT_DIP, v, getResources().getDisplayMetrics());
    }

    private GradientDrawable box(int fill, int stroke, int radiusDp, int strokeDp) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(fill);
        d.setCornerRadius(dp(radiusDp));
        if (strokeDp > 0) d.setStroke(dp(strokeDp), stroke);
        return d;
    }

    private TextView txt(String s, float sp, int color, boolean bold) {
        TextView tv = new TextView(this);
        tv.setText(s);
        tv.setTextSize(sp);
        tv.setTextColor(color);
        tv.setTypeface(getResources().getFont(bold?R.font.pop_semibold:R.font.pop_regular));
        return tv;
    }

    private ImageView icon(int resId, int sizeDp, int tint) {
        ImageView iv = new ImageView(this);
        iv.setImageResource(resId);
        if (tint != 0) iv.setColorFilter(tint);
        iv.setLayoutParams(new LinearLayout.LayoutParams(dp(sizeDp), dp(sizeDp)));
        return iv;
    }

    private LinearLayout stack(boolean horizontal) {
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(horizontal ? LinearLayout.HORIZONTAL : LinearLayout.VERTICAL);
        layout.setGravity(horizontal ? Gravity.CENTER_VERTICAL : Gravity.CENTER_HORIZONTAL);
        return layout;
    }

    private void add(LinearLayout parent, View child, int margin) {
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-1, -2);
        params.topMargin = dp(margin);
        parent.addView(child, params);
    }

    private TextView button(String title, boolean primary, View.OnClickListener click) {
        TextView b = txt(title, 16, primary ? Color.WHITE : colText, true);
        b.setGravity(Gravity.CENTER);
        b.setMinHeight(dp(52));
        b.setBackground(box(primary ? colBlue : colSurface, colBorder, 16, primary ? 0 : 1));
        b.setOnClickListener(click);
        feedback(b);
        return b;
    }

    private void feedback(View v) {
        v.setForeground(new android.graphics.drawable.RippleDrawable(
                android.content.res.ColorStateList.valueOf(darkMode ? 0x25ffffff : 0x22000000),
                null, box(Color.WHITE, 0, 16, 0)));
    }

    private void tool(LinearLayout bar, int image, String label, View.OnClickListener click) {
        ImageView b = icon(image, 48, colText);
        b.setPadding(dp(12),dp(12),dp(12),dp(12));
        b.setContentDescription(label);
        b.setOnClickListener(click);
        feedback(b);
        bar.addView(b);
    }

    private LinearLayout row(int res, int accent, String title, String detail, View.OnClickListener click) {
        LinearLayout line = stack(true);
        line.setPadding(dp(14),dp(14),dp(14),dp(14));
        line.setBackground(box(colSurface, colBorder, 19, 1));
        ImageView image = icon(res, 46, accent);
        image.setBackground(box((accent & 0xffffff) | 0x22000000, 0, 14, 0));
        image.setPadding(dp(10),dp(10),dp(10),dp(10));
        line.addView(image);
        LinearLayout labels = stack(false);
        labels.setPadding(dp(13),0,dp(6),0);
        TextView name = txt(title, 16, colText, true);
        name.setMaxLines(2);
        name.setEllipsize(android.text.TextUtils.TruncateAt.END);
        add(labels,name,0);
        add(labels,txt(detail,13,colMuted,false),2);
        line.addView(labels,new LinearLayout.LayoutParams(0,-2,1));
        line.addView(txt("›",25,colMuted,false));
        line.setOnClickListener(click);
        feedback(line);
        return line;
    }

    private TextView center(String text,int size,int color,boolean bold){
        TextView x=txt(text,size,color,bold);x.setGravity(Gravity.CENTER);return x;
    }
    private LinearLayout card(int color){
        LinearLayout c=stack(false);c.setPadding(dp(18),dp(19),dp(18),dp(18));c.setBackground(box(color,colBorder,18,color==Color.WHITE?1:0));return c;
    }
    private boolean keepAwake, moving;
    private android.net.wifi.WifiManager.WifiLock wifiLock;
    private PowerManager.WakeLock cpuLock;
    @SuppressWarnings("deprecation")
    private void transferPower(boolean active){
        if(active&&!moving){
            try{
                cpuLock=getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK,"ZestDeck:transfer");
                cpuLock.acquire(4*60*60*1000L);
                android.net.wifi.WifiManager wifi=getApplicationContext().getSystemService(android.net.wifi.WifiManager.class);
                wifiLock=wifi.createWifiLock(Build.VERSION.SDK_INT>=29?android.net.wifi.WifiManager.WIFI_MODE_FULL_LOW_LATENCY:android.net.wifi.WifiManager.WIFI_MODE_FULL_HIGH_PERF,"ZestDeck:transfer");
                wifiLock.acquire();
            }catch(RuntimeException ignored){}
        }else if(!active){
            if(wifiLock!=null&&wifiLock.isHeld())wifiLock.release();
            if(cpuLock!=null&&cpuLock.isHeld())cpuLock.release();
            wifiLock=null;cpuLock=null;
        }
        moving=active;
        if(active && keepAwake)getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    }

    // Read only the station link. Android does not expose hotspot client rates here.
    @SuppressWarnings("deprecation")
    private String linkSummary(){
        try{
            android.net.wifi.WifiManager wifi=getApplicationContext().getSystemService(android.net.wifi.WifiManager.class);
            android.net.wifi.WifiInfo info=wifi==null?null:wifi.getConnectionInfo();
            if(info!=null && info.getSupplicantState()==android.net.wifi.SupplicantState.COMPLETED){
                int f=info.getFrequency();
                String band=f>=5925?"6 GHz":f>=4900?"5 GHz":f>=2400?"2.4 GHz":"Wi-Fi";
                int tx=Build.VERSION.SDK_INT>=29?info.getTxLinkSpeedMbps():info.getLinkSpeed();
                int rx=Build.VERSION.SDK_INT>=29?info.getRxLinkSpeedMbps():info.getLinkSpeed();
                String tip=f>=2400 && f<2500?"Try 5 GHz nearby.":"Keep both devices close to the access point.";
                String rate=tx>0 && rx>0?String.format(Locale.US,"\nSend up to %.1f MB/s\nReceive up to %.1f MB/s\nBefore Wi-Fi overhead.\n",tx/8.0,rx/8.0):"\n";
                return "Wi-Fi connection  ·  "+band+rate+tip;
            }
        }catch(RuntimeException ignored){}
        return "Wi-Fi link unavailable.\nUsing this phone as a hotspot? Check the link on the connected PC.";
    }
    private String lastProfile="";
    private void showSpeed(){
        add(bodyFrame,txt("Transfer speed",25,colText,true),16);
        add(bodyFrame,txt("ZestDeck 0.5.0 Beta 2 · Use trusted networks",13,colMuted,false),4);
        if(!lastProfile.isEmpty()){LinearLayout report=card(NAVY);add(report,txt("Last transfer",15,MINT,true),0);add(report,txt(lastProfile,14,Color.WHITE,false),8);add(bodyFrame,report,12);}
        if(directLink.active())add(bodyFrame,txt(directLink.details(),15,colText,false),12);
        if(!directLink.active()&&LocalDropServer.hotspotIp()!=null)
            add(bodyFrame,txt("Personal hotspot is on. It can prevent hosting or slow down Wi-Fi Direct. Turning it off disconnects hotspot clients.",15,colMuted,false),12);
        if(!busy&&partner.isEmpty()&&Build.VERSION.SDK_INT>=29){
            add(bodyFrame,button(directLink.active()?"Stop Wi-Fi Direct":"Host 5 GHz Wi-Fi Direct",true,v->{
                if(directLink.active()){directLink.stop();status="";go(0);}
                else directLink.host();
            }),12);
        }
        LinearLayout panel=card(Color.WHITE);
        TextView summary=txt(linkSummary(),16,colText,false);
        add(panel,summary,0);
        add(panel,button("Check again",false,v->summary.setText(linkSummary())),14);
        add(bodyFrame,panel,14);
        add(bodyFrame,txt("Use 5 GHz or 6 GHz nearby. For a phone hotspot, select 5 GHz in hotspot settings. Switching networks can disconnect a paired device.",15,colMuted,false),16);
        add(bodyFrame,button("Open Wi-Fi settings",true,v->{
            try{startActivity(new Intent(android.provider.Settings.ACTION_WIFI_SETTINGS));}
            catch(ActivityNotFoundException e){toast("Open Wi-Fi in Android Settings.");}
        }),12);
        add(bodyFrame,button("More network settings",false,v->{
            try{startActivity(new Intent(android.provider.Settings.ACTION_WIRELESS_SETTINGS));}
            catch(ActivityNotFoundException e){toast("Open hotspot settings on your phone.");}
        }),8);
        CheckBox awake=new CheckBox(this);
        awake.setText("Keep screen on during transfers");
        awake.setTextColor(colText);awake.setTextSize(16);awake.setMinHeight(dp(48));
        awake.setChecked(keepAwake);
        awake.setOnCheckedChangeListener((v,on)->{keepAwake=on;transferPower(moving);});
        add(bodyFrame,awake,12);
        add(bodyFrame,txt("Optional for this session. Uses more battery. Only applies while ZestDeck is visible and moving files.",14,colMuted,false),0);

    }
    private long sentBytes,receivedBytes;
    private final java.util.Map<String,Bitmap> previews=new java.util.IdentityHashMap<>();
    private void thumbnail(String key,Uri uri){
        if(Build.VERSION.SDK_INT<29||uri==null)return;
        new Thread(()->{
            try{
                String mime=getContentResolver().getType(uri);
                if(mime==null||!mime.startsWith("image/"))return;
                Bitmap preview=getContentResolver().loadThumbnail(uri,new android.util.Size(310,310),null);
                runOnUiThread(()->{if(!isDestroyed()&&history.contains(key)){
                    if(previews.size()>=12)previews.clear();
                    previews.put(key,preview);if(!busy&&(tab==4||tab==1))render();
                }});
            }catch(Exception ignored){}
        },"Activity-preview").start();
    }
    
    private String amount(long bytes){
        return bytes==0?"0 B":android.text.format.Formatter.formatFileSize(this,bytes);
    }
    private void cloud(){
        startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"),82);
    }
    private void files(){
        Intent open=new Intent(Intent.ACTION_VIEW).setDataAndType(android.provider.DocumentsContract.buildDocumentUri("com.android.externalstorage.documents","primary:Download/ZestDeck"),"vnd.android.document/directory").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        try{startActivity(open);}catch(RuntimeException e){try{startActivity(new Intent(android.app.DownloadManager.ACTION_VIEW_DOWNLOADS));}catch(ActivityNotFoundException missing){toast("Open Downloads in your file manager.");}}
    }
    private static final int NAVY=0xff12243e, MINT=0xff65ebce;
    private LinearLayout nav;
    private void navigation(){
        if(nav!=null)root.removeView(nav);
        nav=stack(true);
        nav.setBackgroundColor(Color.WHITE);
        nav.setElevation(dp(6));
        nav.setPadding(dp(12),dp(8),dp(12),dp(8));
        int[] pages={4,1,3};
        int[] images={R.drawable.ic_exchange,R.drawable.ic_history,R.drawable.ic_gauge};
        String[] labels={"Share","Transfers","Speed"};
        for(int i=0;i<3;i++){
            int page=pages[i];
            boolean active=page==4?tab!=1&&tab!=3:tab==page;
            int color=active?colBlue:colMuted;
            LinearLayout item=stack(false);
            item.setGravity(Gravity.CENTER);
            item.setPadding(0,dp(6),0,dp(6));
            item.setBackground(box(active?0xffebf0ff:Color.WHITE,0,12,0));
            item.addView(icon(images[i],22,color));
            item.addView(center(labels[i],12,color,active));
            item.setContentDescription(labels[i]);
            item.setSelected(active);
            item.setOnClickListener(v->go(page==4&&!partner.isEmpty()?0:page));
            feedback(item);
            nav.addView(item,new LinearLayout.LayoutParams(0,-2,1));
        }
        if(!busy)root.addView(nav,new LinearLayout.LayoutParams(-1,-2));
    }
    private void header(){
        LinearLayout bar=stack(true);
        ImageView logo=icon(R.drawable.ic_exchange,38,MINT);
        logo.setBackground(box(NAVY,0,12,0));
        logo.setPadding(dp(6),dp(6),dp(6),dp(6));
        bar.addView(logo);
        TextView title=txt("  ZestDeck",21,colText,true);
        bar.addView(title,new LinearLayout.LayoutParams(0,-2,1));
        if(!busy){
            tool(bar,R.drawable.ic_folder,"Open downloads",v->files());
            tool(bar,R.drawable.ic_more,"More options",v->{
                PopupMenu menu=new PopupMenu(this,v);
                menu.getMenu().add("Share with a cloud app").setOnMenuItemClickListener(i->{cloud();return true;});
                menu.getMenu().add("Wi-Fi Direct settings").setOnMenuItemClickListener(i->{go(3);return true;});
                menu.show();
            });
        }
        add(bodyFrame,bar,0);
    }
    private void recent(boolean all){
        LinearLayout section=stack(true);
        section.addView(txt(all?"Transfers":"Recent transfers",all?25:18,colText,true),new LinearLayout.LayoutParams(0,-2,1));
        if(!all&&!history.isEmpty()){
            TextView more=center("View all",14,colBlue,true);
            more.setOnClickListener(v->go(1));
            section.addView(more,new LinearLayout.LayoutParams(dp(78),dp(48)));
        }
        add(bodyFrame,section,22);
        if(all)add(bodyFrame,txt("This session   ·   Sent "+amount(sentBytes)+"   ·   Received "+amount(receivedBytes),13,colMuted,false),6);
        if(history.isEmpty()){
            add(bodyFrame,row(R.drawable.ic_history,colMuted,"No transfers yet","Open your downloads",v->files()),12);
        }
        for(int i=0;i<Math.min(history.size(),all?history.size():3);i++){
            String key=history.get(i);
            LinearLayout item=stack(true);
            item.setBackground(box(Color.WHITE,colBorder,16,1));
            item.setPadding(dp(14),dp(14),dp(14),dp(14));
            ImageView preview=icon(key.startsWith("Sent")?R.drawable.ic_send_tab:R.drawable.ic_receive_tab,42,colBlue);
            preview.setBackground(box(0xffeef3ff,0,11,0));
            if(previews.containsKey(key)){preview.clearColorFilter();preview.setImageBitmap(previews.get(key));}
            else preview.setPadding(dp(9),dp(9),dp(9),dp(9));
            item.addView(preview);
            TextView detail=txt(key,14,colText,false);
            detail.setPadding(dp(12),0,0,0);
            item.addView(detail,new LinearLayout.LayoutParams(0,-2,1));
            add(bodyFrame,item,10);
        }
    }
    private void home(){
        boolean ready=note!=null||!staged.isEmpty();
        LinearLayout hero=card(NAVY);
        LinearLayout top=stack(true),copy=stack(false);
        add(copy,txt(ready?"Ready to send":"Send files",24,Color.WHITE,true),0);
        add(copy,txt(ready?(note!=null?"Note.txt":staged.size()+" selected · Pair to send"):"Choose files to share with another device.",14,0xffcfdbef,false),4);
        top.addView(copy,new LinearLayout.LayoutParams(0,-2,1));
        top.addView(icon(R.drawable.share_art,105,0));
        add(hero,top,0);
        TextView choose=button(ready?"Review selection":"Choose files",true,v->{if(ready)go(2);else pick("*/*");});
        choose.setTextColor(NAVY);choose.setBackground(box(MINT,0,12,0));
        add(hero,choose,12);add(bodyFrame,hero,18);
        add(bodyFrame,txt("Pair a device",19,colText,true),22);
        add(bodyFrame,txt("Use the same Wi-Fi network or hotspot.",14,colMuted,false),2);
        LinearLayout actions=stack(true);
        for(int i=0;i<2;i++){
            boolean scan=i==0;
            LinearLayout tile=card(Color.WHITE);
            tile.addView(icon(scan?R.drawable.ic_scan:R.drawable.ic_qr,28,colBlue));
            add(tile,center(scan?"Scan QR":"Show my QR",14,colText,true),8);
            tile.setOnClickListener(v->{if(scan)scan();else go(0);});feedback(tile);
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,-1,1);
            if(!scan)lp.leftMargin=dp(12);
            actions.addView(tile,lp);
        }
        add(bodyFrame,actions,14);
        add(bodyFrame,button("Enter a four-digit code",false,v->go(2)),10);
        recent(false);
    }
    private void nearbyList(){
        add(bodyFrame,txt("Pair a device",24,colText,true),20);
        if(note!=null||!staged.isEmpty()){
            add(bodyFrame,txt(note!=null?"Note ready to send":staged.size()+" selected · Pair to send",15,colBlue,true),6);
            if(note==null){for(int i=0;i<Math.min(3,staged.size());i++){TextView file=txt(queryFileName(staged.get(i)),14,colText,false);file.setMaxLines(1);file.setEllipsize(android.text.TextUtils.TruncateAt.MIDDLE);add(bodyFrame,file,5);}}
            add(bodyFrame,button("Clear selection",false,v->{staged.clear();note=null;go(4);}),8);
        }
        add(bodyFrame,button("Scan QR code",true,v->scan()),16);
        add(bodyFrame,button("Show my QR and code",false,v->go(0)),10);
        add(bodyFrame,txt("Connect by code",18,colText,true),24);
        add(bodyFrame,txt("Select the device showing the four-digit code.",14,colMuted,false),4);
        if(peers.isEmpty())add(bodyFrame,row(R.drawable.ic_wifi,colBlue,"Looking for devices…","Check Wi-Fi settings",v->go(3)),16);
        for(PeerEntry peer:peers)add(bodyFrame,row(peer.iconRes,colBlue,peer.name,"Enter code",v->askCode(peer)),10);
    }
    private void render(){
        bodyFrame.removeAllViews();
        navigation();
        int side=Math.max(dp(20),(getResources().getDisplayMetrics().widthPixels-dp(580))/2);
        bodyFrame.setPadding(side,dp(14),side,dp(28));
        header();
        banner=txt(status,14,colText,true);
        banner.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        banner.setBackground(box(0xffe7efff,0,12,0));
        banner.setPadding(dp(14),dp(12),dp(14),dp(12));
        banner.setVisibility(status.isEmpty()?View.GONE:View.VISIBLE);add(bodyFrame,banner,12);
        progress=new ProgressBar(this,null,android.R.attr.progressBarStyleHorizontal);
        progress.setProgressTintList(android.content.res.ColorStateList.valueOf(colBlue));
        progress.setVisibility(View.GONE);add(bodyFrame,progress,8);
        if(tab==3){showSpeed();return;}
        if(tab==1){recent(true);return;}
        if(partner.isEmpty()&&!busy){
            if(tab==4){home();return;}
            if(tab==2){nearbyList();return;}
        }
        if(!partner.isEmpty()){
            if(busy&&!cancelling){
                if(!canCancel)add(bodyFrame,txt("Update both apps to cancel without disconnecting.",14,colMuted,false),12);
                TextView cancel=button(canCancel?"×  Cancel transfer":"Stop and disconnect",false,v->cancelTransfer());
                cancel.setTextColor(0xffa62031);
                cancel.setBackground(box(0xffffe9ec,0,14,0));
                add(bodyFrame,cancel,14);
            }
            LinearLayout box=card(0xffdef8ed);
            add(box,txt("Connected to",14,0xff24664b,false),0);add(box,txt(partner,22,colText,true),2);
            add(box,txt(directLink.active()?directLink.details():"You can both send and receive.",15,colMuted,false),5);add(bodyFrame,box,18);
            if(!busy)add(bodyFrame,txt("Send to this device",19,colText,true),22);
            if(!busy){
                for(int i=0;i<2;i++){
                    LinearLayout pair=stack(true);
                    for(int k=0;k<2;k++){
                        int index=i*2+k;
                        String[] names={"Photos","Videos","Files","Text or link"};
                        String[] types={"image/*","video/*","*/*",""};
                        int[] icons={R.drawable.ic_photos,R.drawable.ic_video,R.drawable.ic_folder,R.drawable.ic_text};

                        LinearLayout tile=card(Color.WHITE);tile.addView(icon(icons[index],26,colBlue));
                        add(tile,center(names[index],15,colText,true),5);
                        tile.setOnClickListener(v->{if(index==3)text();else pick(types[index]);});feedback(tile);
                        LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(0,-2,1);if(k==1)params.leftMargin=dp(12);pair.addView(tile,params);
                    }
                    add(bodyFrame,pair,12);
                }
                if(!staged.isEmpty()||note!=null){
                    String name=note!=null?"Note.txt":staged.size()==1?queryFileName(staged.get(0)):staged.size()+" files";
                    add(bodyFrame,center(name,15,colText,true),13);
                    add(bodyFrame,button("Send to "+partner,true,v->send()),9);
                    add(bodyFrame,button("Clear selection",false,v->{staged.clear();note=null;render();}),6);
                }
                add(bodyFrame,button("Disconnect",false,v->new AlertDialog.Builder(this).setTitle("Disconnect from "+partner+"?").setMessage("You’ll need to pair again to share.").setNegativeButton("Stay connected",null).setPositiveButton("Disconnect",(d,w)->nearby.command(obj("op","leave"))).show()),16);
            }
            return;
        }
        if(directPort==0||busy){if(status.isEmpty())add(bodyFrame,center("Starting…",16,colMuted,false),22);return;}
        add(bodyFrame,txt("My pairing code",25,colText,true),16);
        add(bodyFrame,txt(directLink.active()?"Wi-Fi Direct":"Use the same Wi-Fi or hotspot.",15,colMuted,false),3);
        LinearLayout panel=card(Color.WHITE);
        ImageView code=new ImageView(this);code.setContentDescription("Pairing QR code");
        panel.addView(code,new LinearLayout.LayoutParams(dp(177),dp(177)));
        nearby.qr(directLink.invitation(directPort,token),code);
        add(panel,center("Your code   ·   "+Build.MODEL,14,colMuted,false),10);
        TextView value=center(pin,32,colText,true);value.setLetterSpacing(.18f);add(panel,value,1);
        TextView refresh=center("Refresh code",14,colBlue,true);refresh.setMinHeight(dp(44));refresh.setOnClickListener(v->nearby.command(obj("op","refresh")));add(panel,refresh,0);
        add(bodyFrame,panel,16);
        if(directLink.readyToHost()){
            add(bodyFrame,button("Connect a PC",true,v->directLink.showPcSteps()),15);
        }
        add(bodyFrame,button("Scan QR code",!directLink.readyToHost(),v->scan()),15);
        add(bodyFrame,button("Enter a four-digit code",false,v->go(2)),9);
        if(!staged.isEmpty()||note!=null)add(bodyFrame,center("Selection ready. Pair to send.",14,colText,true),10);
        add(bodyFrame,center("Codes refresh every five minutes.",13,colMuted,false),12);
    }
    private void text(){
        EditText field=new EditText(this);field.setPadding(dp(22),dp(10),dp(22),dp(10));field.setHint("Type or paste text");field.setMinLines(2);
        new AlertDialog.Builder(this).setTitle("Text or link").setView(field).setNegativeButton("Cancel",null)
            .setPositiveButton("Add as note",(d,w)->{if(field.length()>0){staged.clear();note=field.getText().toString().getBytes(java.nio.charset.StandardCharsets.UTF_8);go(partner.isEmpty()?2:0);}}).show();
    }
    @Override public void onBackPressed(){if(busy)return;if(!partner.isEmpty()){if(tab!=0)go(0);else moveTaskToBack(true);}else if(tab!=4)go(4);else super.onBackPressed();}
    @Override protected void onDestroy(){
        transferPower(false);
        directLink.stop();nearby.close();unregisterNsdService();
        if(nsdManager!=null&&discoveryListener!=null)try{nsdManager.stopServiceDiscovery(discoveryListener);}catch(Exception ignored){}
        super.onDestroy();
    }
    private void startDiscovery() {
        try {
            nsdManager = (NsdManager) getSystemService(Context.NSD_SERVICE);
            if (nsdManager == null) return;
            discoveryListener = new NsdManager.DiscoveryListener() {
                @Override public void onStartDiscoveryFailed(String t, int e) { }
                @Override public void onStopDiscoveryFailed(String t, int e) { }
                @Override public void onDiscoveryStarted(String t) { }
                @Override public void onDiscoveryStopped(String t) { }
                @Override public void onServiceLost(NsdServiceInfo s) {
                    runOnUiThread(() -> {
                        discovered.remove(s.getServiceName());
                        queue.removeIf(i -> i.getServiceName().equals(s.getServiceName()));
                        peers.removeIf(p -> p.service.equals(s.getServiceName()));
                        refreshDevices();
                    });
                }
                @Override public void onServiceFound(NsdServiceInfo service) {
                    runOnUiThread(() -> {
                        discovered.put(service.getServiceName(),service);
                        queue.removeIf(s -> s.getServiceName().equals(service.getServiceName()));
                        queue.add(service);
                        resolveNext();
                    });
                }
            };
            nsdManager.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, discoveryListener);
        } catch (Exception ignored) { }
    }

    // Older Android releases permit only one outstanding NSD resolve.
    private final java.util.Map<String,NsdServiceInfo> discovered=new java.util.HashMap<>();
    private final java.util.ArrayDeque<NsdServiceInfo> queue=new java.util.ArrayDeque<>();
    private boolean resolving;
    private void resolveNext() {
        if (resolving || queue.isEmpty() || isDestroyed()) return;
        NsdServiceInfo service=queue.removeFirst();
        resolving=true;
        try {
            nsdManager.resolveService(service,new NsdManager.ResolveListener(){
                public void onResolveFailed(NsdServiceInfo i,int code) { finished(null); }
                public void onServiceResolved(NsdServiceInfo info) { finished(info); }
                private void finished(NsdServiceInfo info) {
                    runOnUiThread(() -> {
                        resolving=false;
                        if (isDestroyed()) return;
                        if (info!=null && discovered.get(service.getServiceName())==service) addDevice(info);
                        resolveNext();
                    });
                }
            });
        } catch(RuntimeException e) {
            resolving=false;
            root.post(this::resolveNext);
        }
    }

    private void addDevice(NsdServiceInfo info) {
        java.net.InetAddress resolved = info.getHost();
        if (Build.VERSION.SDK_INT >= 34) {
            int best=10;for (java.net.InetAddress addr : info.getHostAddresses()) {
                if (addr instanceof java.net.Inet4Address) { int rank=DirectLink.route(addr);if(rank<best){best=rank;resolved=addr;} }
            }
        }
        if (!(resolved instanceof java.net.Inet4Address)) return;
        String host = resolved.getHostAddress();
        int direct = 0;
        try { direct = Integer.parseInt(new String(info.getAttributes().get("direct"),java.nio.charset.StandardCharsets.UTF_8)); }
        catch (Exception ignored) { }
        final int port = direct;
        if(resolved.isLoopbackAddress()||host.equals(LocalDropServer.detectLocalIpv4()))return;
        try{if(java.net.NetworkInterface.getByInetAddress(resolved)!=null)return;}
        catch(java.net.SocketException | SecurityException ignored){}
        byte[] id = info.getAttributes().get("id");
        if (id != null && discoveryId.equals(new String(id, java.nio.charset.StandardCharsets.UTF_8))) return;
        if(port<1 || port>65535) return;
        String name = info.getServiceName();
        byte[] alias=info.getAttributes().get("alias");
        String label=alias==null?name:new String(alias,java.nio.charset.StandardCharsets.UTF_8);
        byte[] os=info.getAttributes().get("os");
        String platform=os==null?"":new String(os,java.nio.charset.StandardCharsets.UTF_8);
        int iconRes="android".equals(platform)||"ios".equals(platform)?R.drawable.ic_phone:R.drawable.ic_monitor;
        peers.removeIf(p -> p.service.equals(name) || (p.host.equals(host) && p.name.equals(label)));
        peers.add(new PeerEntry(name, label, host, iconRes, port));
        refreshDevices();
    }

    private void registerNsdService(int port) {
        try {
            if (nsdManager == null) return;
            unregisterNsdService();
            NsdServiceInfo info = new NsdServiceInfo();
            info.setServiceName("ZestDeck-" + Build.MODEL);
            info.setServiceType(SERVICE_TYPE);
            info.setPort(port);
            info.setAttribute("id", discoveryId);
            info.setAttribute("alias", Build.MODEL);
            info.setAttribute("os", "android");
            info.setAttribute("transport", "direct");
            info.setAttribute("direct", Integer.toString(port));
            registrationListener = new NsdManager.RegistrationListener() {
                @Override public void onServiceRegistered(NsdServiceInfo s) { }
                @Override public void onRegistrationFailed(NsdServiceInfo s, int e) { }
                @Override public void onServiceUnregistered(NsdServiceInfo s) { }
                @Override public void onUnregistrationFailed(NsdServiceInfo s, int e) { }
            };
            nsdManager.registerService(info, NsdManager.PROTOCOL_DNS_SD, registrationListener);
        } catch (Exception ignored) { }
    }

    private void unregisterNsdService() {
        if (nsdManager != null && registrationListener != null) {
            try { nsdManager.unregisterService(registrationListener); } catch (Exception ignored) { }
            registrationListener = null;
        }
    }

    private String queryFileName(Uri uri) {
        try (Cursor c = getContentResolver().query(uri, null, null, null, null)) {
            if (c != null && c.moveToFirst()) {
                int idx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                if (idx >= 0) return c.getString(idx);
            }
        } catch (Exception ignored) { }
        return "zest_item.bin";
    }

    private long queryFileSize(Uri uri) {
        try (Cursor c = getContentResolver().query(uri, null, null, null, null)) {
            if (c != null && c.moveToFirst()) {
                int idx = c.getColumnIndex(OpenableColumns.SIZE);
                if (idx >= 0 && !c.isNull(idx)) return c.getLong(idx);
            }
        } catch (Exception ignored) { }
        return -1;
    }

}
