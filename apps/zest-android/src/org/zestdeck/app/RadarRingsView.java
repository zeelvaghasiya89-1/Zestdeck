package org.zestdeck.app;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.view.View;

/**
 * Draws the subtle concentric radar rings behind the floating device cards.
 */
public class RadarRingsView extends View {
    private final Paint ringPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint centerPaint = new Paint(Paint.ANTI_ALIAS_FLAG);

    public RadarRingsView(Context context) {
        super(context);
        ringPaint.setStyle(Paint.Style.STROKE);
        ringPaint.setStrokeWidth(2.5f);
        ringPaint.setColor(Color.parseColor("#1D232E"));

        centerPaint.setStyle(Paint.Style.FILL);
        centerPaint.setColor(Color.parseColor("#151B24"));
    }

    public void setDarkMode(boolean dark) {
        ringPaint.setColor(Color.parseColor(dark ? "#1D232E" : "#E5E7EB"));
        centerPaint.setColor(Color.parseColor(dark ? "#151B24" : "#EDF0F5"));
        invalidate();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        float cx = getWidth() / 2f;
        float cy = getHeight() / 2f;
        float maxR = Math.min(cx, cy) * 0.92f;
        canvas.drawCircle(cx, cy, maxR * 0.22f, centerPaint);
        canvas.drawCircle(cx, cy, maxR * 0.42f, ringPaint);
        canvas.drawCircle(cx, cy, maxR * 0.64f, ringPaint);
        canvas.drawCircle(cx, cy, maxR * 0.85f, ringPaint);
        canvas.drawCircle(cx, cy, maxR, ringPaint);
    }
}
