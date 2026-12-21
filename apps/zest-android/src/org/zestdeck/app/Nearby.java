package org.zestdeck.app;
import android.app.Activity;
import android.content.*;
import android.os.ParcelFileDescriptor;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.os.Environment;
import android.os.Build;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

final class Nearby {
    interface Events { void event(JSONObject message); }
    private final Activity owner;
    private final Events events;
    static { System.loadLibrary("zest_direct"); }
    private static native long nativeStart(String name,String directory);
    private static native String nativeNext(long id);
    private static native boolean nativeCommand(long id,String json,int[] fds);
    private static native void nativeClose(long id);
    private static native String nativeQr(String text);
    private volatile long handle;
    private volatile boolean closed;
    private final Handler ui=new Handler(Looper.getMainLooper());
    private final ExecutorService writer=Executors.newSingleThreadExecutor();
    private final ArrayList<Uri> pending=new ArrayList<>();
    private final ContentResolver resolver;
    private final File dir;
    private File metadata;
    Nearby(Activity owner,Events events){
        this.owner=owner;this.events=events;resolver=owner.getContentResolver();
        dir=new File(owner.getFilesDir(),"resume");
        dir.mkdirs();
    }
    void send(JSONObject cmd,List<Uri> files,byte[] text){
        submit(cmd,new ArrayList<>(files),text,null);
    }
    void answer(JSONObject cmd,JSONObject question){
        submit(cmd,new ArrayList<>(),null,cmd.optBoolean("yes")?question.optJSONArray("files"):null);
    }
    void command(JSONObject cmd){submit(cmd,new ArrayList<>(),null,null);}
    // Only app-created pending downloads are writable. Keep URI mappings private.
    private synchronized void prepare(JSONArray items,List<Uri> files,String id)throws Exception{
        if(!id.matches("[0-9a-f]{64}"))throw new IOException();
        metadata=new File(dir,id+".json");
        if(metadata.exists()){
            JSONArray saved=new JSONArray(new String(java.nio.file.Files.readAllBytes(metadata.toPath()),"UTF-8"));
            for(int i=0;i<saved.length();i++)pending.add(Uri.parse(saved.getString(i)));
            if(!new File(dir,"."+id+".zestpart").exists()){cleanup();metadata=new File(dir,id+".json");}
        }
        if(pending.isEmpty()){
            for(int i=0;i<items.length();i++){
                String name=items.getJSONObject(i).getString("name");
                if(Build.VERSION.SDK_INT>=29){
                    ContentValues v=new ContentValues();
                    v.put("_display_name",name);
                    v.put("relative_path","Download/ZestDeck/");
                    v.put("is_pending",1);
                    Uri u=resolver.insert(android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI,v);
                    if(u==null)throw new IOException();
                    pending.add(u);
                }else{
                    File root=new File(owner.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS),"ZestDeck");
                    root.mkdirs();
                    File f=new File(root,name);
                    if(!f.createNewFile())throw new IOException();
                    pending.add(Uri.fromFile(f));
                }
            }
            java.nio.file.Files.write(metadata.toPath(),new JSONArray(pending).toString().getBytes("UTF-8"));
        }
        files.addAll(pending);
    }
    private synchronized void cleanup(){
        for(Uri u:pending)try{
            if("file".equals(u.getScheme()))new File(u.getPath()).delete();
            else resolver.delete(u,null,null);
        }catch(Exception ignored){}
        forget();
    }
    private void forget(){
        pending.clear();
        if(metadata!=null)metadata.delete();
        metadata=null;
    }
    private synchronized JSONArray publish()throws Exception{
        JSONArray paths=new JSONArray();
        for(Uri u:pending){
            String path=u.getPath();
            if(Build.VERSION.SDK_INT>=29){
                ContentValues v=new ContentValues();v.put("is_pending",0);
                if(resolver.update(u,v,null,null)!=1)throw new IOException();
                try(android.database.Cursor c=resolver.query(u,new String[]{"_data"},null,null,null)){
                    if(c!=null&&c.moveToFirst())path=c.getString(0);
                }
            }
            paths.put(path);
        }
        forget();return paths;
    }
    private void submit(JSONObject cmd,List<Uri> files,byte[] text,JSONArray incoming){
        if(closed)return;
        writer.execute(()->{
            File tmp=null;
            int[] fds=null;
            int count=0;
            try{
                if(incoming!=null)prepare(incoming,files,cmd.getString("batch"));
                if(text!=null){
                    tmp=File.createTempFile("note",".txt",owner.getCacheDir());
                    java.nio.file.Files.write(tmp.toPath(),text);
                    files.add(0,Uri.fromFile(tmp));
                }
                fds=new int[files.size()];
                for(Uri u:files){
                    try(ParcelFileDescriptor p=resolver.openFileDescriptor(u,incoming==null?"r":"rw")){
                        if(p==null)throw new IOException();
                        fds[count]=p.detachFd();count++;
                    }
                }
                if(!nativeCommand(handle,cmd.toString(),fds))throw new IOException();
                count=0;
            }catch(Exception e){
                if(incoming!=null)cleanup();
                nativeCommand(handle,"{\"op\":\"cancel\"}",new int[0]);
                if(incoming!=null)try{nativeCommand(handle,cmd.put("yes",false).toString(),new int[0]);}catch(Exception ignored){}
                ui.post(()->{if(!closed)try{events.event(new JSONObject().put("event","failed").put("message","Cannot open these files. Check storage and try again."));}catch(Exception ignored){}});
            }finally{
                for(int i=0;i<count;i++)try{ParcelFileDescriptor.adoptFd(fds[i]).close();}catch(Exception ignored){}
                if(tmp!=null)tmp.delete();
            }
        });
    }
    void start(){
        new Thread(()->{
            try{
                handle=nativeStart(Build.MODEL,dir.getAbsolutePath());
                while(!closed&&handle!=0){
                    String line=nativeNext(handle);
                    if(line==null)break;
                    if(line.isEmpty()){Thread.sleep(2);continue;}
                    JSONObject v=new JSONObject(line);
                    String event=v.optString("event");
                    if(event.equals("commit")){
                        try{
                            JSONArray paths=publish();
                            nativeCommand(handle,new JSONObject().put("op","published").put("paths",paths).toString(),new int[0]);
                        }catch(Exception e){cleanup();nativeCommand(handle,"{\"op\":\"cancel\"}",new int[0]);throw e;}
                        continue;
                    }
                    if(event.equals("cancelled")){
                        // Serialize cleanup after any in-flight descriptor preparation.
                        writer.submit(this::cleanup).get();
                    }
                    if(event.equals("disconnected")){
                        if(v.optBoolean("resumable")){pending.clear();metadata=null;}
                        else cleanup();
                    }
                    ui.post(()->{if(!closed)events.event(v);});
                }
            }catch(Exception e){android.util.Log.w("ZestDeck","Session stopped",e);}
            finally{
                nativeClose(handle);
                cleanup();
                ui.post(()->{if(!closed)events.event(null);});
            }
        },"ZestDeck-session").start();
    }
    void close(){closed=true;nativeClose(handle);writer.shutdownNow();}
    void qr(String url, android.widget.ImageView view) {
        new Thread(() -> {
            try {
                String bits=nativeQr(url);
                int width=(int)Math.sqrt(bits.length());
                if (width<21 || width*width!=bits.length()) return;
                int size=width+8;
                int[] pixels=new int[size*size];
                Arrays.fill(pixels,0xffffffff);
                for(int i=0;i<bits.length();i++) if(bits.charAt(i)=='1')
                    pixels[(4+i/width)*size+4+i%width]=0xff101217;
                android.graphics.Bitmap code=android.graphics.Bitmap.createBitmap(pixels,size,size,android.graphics.Bitmap.Config.ARGB_8888);
                android.graphics.Bitmap big=android.graphics.Bitmap.createScaledBitmap(code,size*16,size*16,false);
                ui.post(() -> { if(!closed) view.setImageBitmap(big); });
            } catch(Exception ignored) { ui.post(() -> view.setVisibility(android.view.View.GONE)); }
        },"Link-QR").start();
    }

}
