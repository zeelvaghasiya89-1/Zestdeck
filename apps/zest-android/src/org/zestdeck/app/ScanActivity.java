package org.zestdeck.app;
import android.app.Activity;
import android.os.*;
import android.graphics.*;
import android.hardware.Camera;
import android.content.*;
import android.view.*;
import android.widget.*;
import java.io.InputStream;
import java.util.concurrent.atomic.AtomicBoolean;
import com.google.zxing.*;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.qrcode.QRCodeReader;

@SuppressWarnings("deprecation")
public final class ScanActivity extends Activity implements TextureView.SurfaceTextureListener {
    private TextureView preview;
    private Camera camera;
    private TextView hint;
    private final AtomicBoolean processing=new AtomicBoolean();
    private boolean active;
    private int dp(int n){return Math.round(n*getResources().getDisplayMetrics().density);}
    @Override protected void onCreate(Bundle b){
        super.onCreate(b);
        LinearLayout body=new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        getWindow().setStatusBarColor(0xff12243e);getWindow().setNavigationBarColor(0xff12243e);body.setBackgroundColor(0xff12243e);
        body.setPadding(dp(20),dp(18),dp(20),dp(18));
        TextView top=new TextView(this);top.setText("‹   Scan QR code");top.setTextSize(22);top.setTextColor(Color.WHITE);
        top.setTypeface(getResources().getFont(R.font.pop_semibold));top.setContentDescription("Back from QR scanner");top.setOnClickListener(v->finish());top.setMinHeight(dp(54));body.addView(top);
        FrameLayout box=new FrameLayout(this);
        preview=new TextureView(this);preview.setSurfaceTextureListener(this);box.addView(preview);
        box.addView(new View(this){
            @Override protected void onDraw(Canvas c){
                Paint p=new Paint(Paint.ANTI_ALIAS_FLAG);p.setColor(0xff65ebce);p.setStrokeWidth(dp(4));p.setStrokeCap(Paint.Cap.ROUND);
                float half=Math.min(getWidth(),getHeight())*.39f;
                for(int x:new int[]{-1,1})for(int y:new int[]{-1,1}){
                    float a=getWidth()/2f+x*half,b=getHeight()/2f+y*half;
                    c.drawLine(a,b,a-x*dp(33),b,p);c.drawLine(a,b,a,b-y*dp(33),p);
                }
            }
        });
        body.addView(box,new LinearLayout.LayoutParams(-1,0,1));
        hint=new TextView(this);hint.setGravity(Gravity.CENTER);hint.setPadding(0,dp(22),0,dp(22));hint.setTextColor(Color.WHITE);hint.setTextSize(16);
        hint.setTypeface(getResources().getFont(R.font.pop_regular));hint.setText("Center the other device’s ZestDeck QR code in the frame.");body.addView(hint);
        Button image=new Button(this);image.setText("Scan from image");image.setOnClickListener(v->startActivityForResult(new Intent(Intent.ACTION_GET_CONTENT).setType("image/*"),31));
        image.setAllCaps(false);image.setTextColor(0xff12243e);image.setTextSize(16);image.setMinHeight(dp(52));image.setTypeface(getResources().getFont(R.font.pop_semibold));android.graphics.drawable.GradientDrawable bg=new android.graphics.drawable.GradientDrawable();bg.setColor(0xff65ebce);bg.setCornerRadius(dp(12));image.setBackground(bg);body.addView(image);setContentView(body);MainActivity.fitBars(body);
        if(!allowed())requestPermissions(new String[]{android.Manifest.permission.CAMERA},41);
    }
    private boolean allowed(){return checkSelfPermission(android.Manifest.permission.CAMERA)==0;}
    @Override public void onRequestPermissionsResult(int r,String[] p,int[] grants){
        if(allowed())open();else hint.setText("Allow camera access or choose a QR image. You can also go back and use a code.");
    }
    private void open(){
        if(!active||!allowed()||!preview.isAvailable()||camera!=null)return;
        try{
            camera=Camera.open();
            Camera.Parameters p=camera.getParameters();
            if(p.getSupportedFocusModes().contains(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE))p.setFocusMode(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE);
            camera.setParameters(p);
            Camera.Size size=p.getPreviewSize();
            camera.setDisplayOrientation((90-90*getWindowManager().getDefaultDisplay().getRotation()+360)%360);
            camera.setPreviewTexture(preview.getSurfaceTexture());
            camera.setPreviewCallback((data,cam)->{
                if(data==null||!processing.compareAndSet(false,true))return;
                new Thread(()->{
                    try{decode(new PlanarYUVLuminanceSource(data,size.width,size.height,0,0,size.width,size.height,false),false);}
                    finally{SystemClock.sleep(120);processing.set(false);}
                },"QR-frame").start();
            });
            camera.startPreview();
        }catch(Exception e){release();hint.setText("Camera unavailable. Choose a QR image or go back to enter a code.");}
    }
    private void decode(LuminanceSource pixels,boolean image){
        try{
            String value=new QRCodeReader().decode(new BinaryBitmap(new HybridBinarizer(pixels))).getText();
            if(!value.matches("(?:ZD2|ZD3\\|DIRECT-[a-zA-Z0-9-]{2,25}\\|[a-f0-9]{32})\\|[0-9.]{7,15}\\|[0-9]{4,5}\\|[0-9a-f]{32}"))throw new IllegalArgumentException();
            runOnUiThread(()->{if(!isFinishing()){setResult(RESULT_OK,new Intent().putExtra("qr",value));finish();}});
        }catch(Exception e){if(image)runOnUiThread(()->hint.setText("No ZestDeck QR found. Try a clearer image."));}
    }
    @Override protected void onActivityResult(int r,int code,Intent data){
        if(code!=RESULT_OK||data==null)return;
        new Thread(()->{
            try{
                BitmapFactory.Options options=new BitmapFactory.Options();options.inJustDecodeBounds=true;
                try(InputStream in=getContentResolver().openInputStream(data.getData())){BitmapFactory.decodeStream(in,null,options);}
                options.inJustDecodeBounds=false;options.inSampleSize=1;
                while(Math.max(options.outWidth,options.outHeight)/options.inSampleSize>2048)options.inSampleSize*=2;
                try(InputStream in=getContentResolver().openInputStream(data.getData())){
                    Bitmap b=BitmapFactory.decodeStream(in,null,options);int w=b.getWidth(),h=b.getHeight();int[] px=new int[w*h];b.getPixels(px,0,w,0,0,w,h);decode(new RGBLuminanceSource(w,h,px),true);
                }
            }catch(Exception e){runOnUiThread(()->hint.setText("Could not read this image."));}
        },"QR-image").start();
    }
    @Override protected void onResume(){super.onResume();active=true;open();}
    @Override protected void onPause(){active=false;release();super.onPause();}
    private void release(){if(camera!=null){camera.setPreviewCallback(null);camera.release();camera=null;}}
    public void onSurfaceTextureAvailable(SurfaceTexture t,int w,int h){open();}
    public void onSurfaceTextureSizeChanged(SurfaceTexture t,int w,int h){}
    public void onSurfaceTextureUpdated(SurfaceTexture t){}
    public boolean onSurfaceTextureDestroyed(SurfaceTexture t){release();return true;}
}
